//! Runs the agents for signed-in users, a few jobs at a time.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use agents::{
    Error, Models, Run, State, Team, Tier, Transport, advance, find_proof, plan, publish_for,
};
use search::{Discovery, Fetch, Researcher};
use server::{Job, JobKind, JobState, Store, User, run as blocking};
use tekmerion_core::{Kind, Notice, Problem};
use tokio::sync::Semaphore;
use tokio::task::AbortHandle;

use crate::alerts::Alerts;
use crate::limits::{JOB, Limits, Metered};

/// The rest wait in the order they came. A user has one job at a time, so one
/// long report never holds up everyone.
const AT_ONCE: usize = 3;
const MAX_PARTS: usize = 5;
const MAX_PART: usize = 500;

pub struct Setup<T, H> {
    pub ai: T,
    pub keys: agents::Keys,
    pub web: H,
    pub openalex_key: Option<String>,
    /// Which model writes. Flash is better, and has only 20 free requests a day.
    pub writer: Tier,
    pub limits: Limits,
    /// The AI providers don't train on what we send. Only then may a draft go
    /// to them.
    pub private_ai: bool,
    pub alerts: Arc<Alerts>,
}

pub struct Jobs<T: Transport, H> {
    store: Store,
    runs: agents::Store,
    team: Team<Metered<T>, Researcher<H, Metered<T>>>,
    limits: Limits,
    private_ai: bool,
    alerts: Arc<Alerts>,
    slots: Semaphore,
    going: Mutex<HashMap<String, AbortHandle>>,
}

impl<T: Transport + 'static, H: Fetch + 'static> Jobs<T, H> {
    /// `runs` is the same file as `store`.
    pub fn new(store: Store, runs: agents::Store, setup: Setup<T, H>) -> Arc<Self> {
        let ai = Metered {
            inner: setup.ai,
            store: store.clone(),
            limits: setup.limits,
        };
        let models = Arc::new(Models::new(ai, setup.keys));
        let discovery = Discovery::new(setup.openalex_key);
        Arc::new(Self {
            store,
            runs,
            team: Team {
                models: models.clone(),
                search: Researcher::new(setup.web, models, discovery),
                writer: setup.writer,
            },
            limits: setup.limits,
            private_ai: setup.private_ai,
            alerts: setup.alerts,
            slots: Semaphore::new(AT_ONCE),
            going: Mutex::default(),
        })
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Asks Crossref about one paper again.
    pub async fn check(&self, doi: &str) -> Notice {
        self.team.search.check(doi).await
    }

    /// Carries on with what was going when the program stopped.
    pub fn recover(self: &Arc<Self>) -> server::Result<usize> {
        let jobs = self.store.unfinished_jobs()?;
        for job in &jobs {
            self.start(&job.id);
        }
        Ok(jobs.len())
    }

    pub async fn ask(self: &Arc<Self>, user: User, question: String) -> server::Result<Job> {
        let work = move |s: Store| s.start_job(&user, JobKind::Report, &question, None);
        let job = blocking(self.store.clone(), work).await?;
        self.start(&job.id);
        Ok(job)
    }

    pub async fn repair(self: &Arc<Self>, user: User, report: String) -> server::Result<Job> {
        let private_ai = self.private_ai;
        let work = move |s: Store| {
            let found = s.get(&report)?;
            if found.kind == Kind::Draft && !private_ai {
                let why = "a private draft can't go to the free AI we use now, \
                    so the agents can't look for new proof for it";
                return Err(Problem::Invalid(why.to_string()).into());
            }
            s.start_job(&user, JobKind::Repair, &found.title, Some(&report))
        };
        let job = blocking(self.store.clone(), work).await?;
        self.start(&job.id);
        Ok(job)
    }

    pub async fn list(&self, user: User) -> server::Result<Vec<Job>> {
        blocking(self.store.clone(), move |s| s.jobs_for(&user)).await
    }

    /// The job, and what the agents have so far.
    pub async fn show(&self, user: User, id: String) -> server::Result<(Job, Option<Run>)> {
        let job = {
            let id = id.clone();
            blocking(self.store.clone(), move |s| s.job_for(&user, &id)).await?
        };
        Ok((job, self.load(&id)?))
    }

    /// The user accepts the plan, or their own version of it.
    pub async fn approve(
        self: &Arc<Self>,
        user: User,
        id: String,
        plan: Vec<String>,
    ) -> server::Result<Job> {
        let plan: Vec<String> = plan.iter().map(|p| p.trim().to_string()).collect();
        let whole = |p: &String| !p.is_empty() && p.chars().count() <= MAX_PART;
        if !(1..=MAX_PARTS).contains(&plan.len()) || !plan.iter().all(whole) {
            let why =
                format!("a plan has 1 to {MAX_PARTS} parts, each up to {MAX_PART} characters");
            return Err(Problem::Invalid(why).into());
        }
        self.change(user, id, "there is no plan waiting for you", |run| {
            !run.plan.is_empty() && run.approve(plan)
        })
        .await
    }

    /// Searches again instead of repeating the step that failed.
    pub async fn search_again(self: &Arc<Self>, user: User, id: String) -> server::Result<Job> {
        self.change(
            user,
            id,
            "this run is not waiting for you",
            Run::search_again,
        )
        .await
    }

    /// Carries on after a limit, a failure or a question to the user.
    pub async fn resume(self: &Arc<Self>, user: User, id: String) -> server::Result<Job> {
        let (job, _) = self.show(user.clone(), id.clone()).await?;
        if job.state == JobState::NeedsUser {
            let why = "approve the plan first";
            return self.change(user, id, why, Run::retry).await;
        }
        if job.state == JobState::Done {
            return Err(Problem::Invalid("this run is done".to_string()).into());
        }
        self.queue(user, id).await
    }

    pub async fn delete(&self, user: User, id: String) -> server::Result<()> {
        let store = self.store.clone();
        {
            let (user, id) = (user.clone(), id.clone());
            blocking(store.clone(), move |s| s.job_for(&user, &id)).await?;
        }
        let task = self.going().remove(&id);
        if let Some(task) = task {
            task.abort();
        }
        blocking(store, move |s| s.delete_job(&user, &id)).await
    }

    /// Changes a run that waits for the user, and puts it back in the queue.
    async fn change(
        self: &Arc<Self>,
        user: User,
        id: String,
        or: &str,
        change: impl FnOnce(&mut Run) -> bool,
    ) -> server::Result<Job> {
        let (job, run) = self.show(user.clone(), id.clone()).await?;
        let mut run = run.filter(|_| job.state == JobState::NeedsUser);
        if !run.as_mut().is_some_and(change) {
            return Err(Problem::Invalid(or.to_string()).into());
        }
        // Queued first. It fails if the user has something else going, and then
        // the run must stay as it was.
        let queued = {
            let id = id.clone();
            let user = user.clone();
            blocking(self.store.clone(), move |s| s.queue_job(&user, &id)).await?
        };
        if queued {
            if let Some(run) = &run {
                self.runs.save(run).map_err(saving)?;
            }
            self.start(&id);
        }
        blocking(self.store.clone(), move |s| s.job_for(&user, &id)).await
    }

    async fn queue(self: &Arc<Self>, user: User, id: String) -> server::Result<Job> {
        let (job, started) = blocking(self.store.clone(), move |s| {
            let started = s.queue_job(&user, &id)?;
            Ok((s.job_for(&user, &id)?, started))
        })
        .await?;
        if started {
            self.start(&job.id);
        }
        Ok(job)
    }

    fn start(self: &Arc<Self>, id: &str) {
        let (jobs, id) = (self.clone(), id.to_string());
        // Held until the task is on the list, so it can't end before that.
        let mut going = self.going();
        let task = tokio::spawn({
            let id = id.clone();
            async move {
                let Ok(_slot) = jobs.slots.acquire().await else {
                    return;
                };
                let mut watch = Watch {
                    jobs: &jobs,
                    id: &id,
                    ended: false,
                };
                JOB.scope(id.clone(), jobs.work(&id)).await;
                watch.ended = true;
            }
        });
        going.insert(id, task.abort_handle());
    }

    async fn work(&self, id: &str) {
        let done = match self.store.set_job(id, JobState::Working, None) {
            Ok(()) => self.steps(id).await,
            Err(e) => Err(Error::Store(e.to_string())),
        };
        let (state, message) = match done {
            Ok(end) => end,
            Err(e) => {
                // It may have been deleted while it was going.
                if self.store.job(id).is_err() {
                    return;
                }
                let stopped = matches!(e, Error::LimitReached(_) | Error::MissingKey(_));
                let reached = self.limits.reached(&self.store, id).ok().flatten();
                self.alerts.send(kind(&e), id);
                match stopped {
                    true => (JobState::Paused, Some(reached.unwrap_or(e.to_string()))),
                    false => (JobState::Failed, Some(told(id, &e))),
                }
            }
        };
        if state != JobState::Done
            && let Err(e) = self.store.set_job(id, state, message.as_deref())
        {
            eprintln!("{e}");
            self.alerts.send("could not save the state of a job", id);
        }
    }

    async fn steps(&self, id: &str) -> Result<(JobState, Option<String>), Error> {
        let store = |e: server::Error| Error::Store(e.to_string());
        let job = self.store.job(id).map_err(store)?;
        if let (JobKind::Repair, Some(report)) = (job.kind, &job.report) {
            let proof = find_proof(
                &self.team.models,
                self.team.writer,
                &self.team.search,
                &self.store,
                report,
            )
            .await?;
            let message = (!proof.left.is_empty()).then(|| {
                let lines = proof.left.join(", ");
                format!("Found no new proof for {lines}. You decide what to do with it.")
            });
            let message = message.as_deref();
            self.store.finish_job(id, report, message).map_err(store)?;
            return Ok((JobState::Done, None));
        }

        let mut run = match self.runs.load(id)? {
            Some(run) => run,
            None => Run::new(id, &job.title, Vec::new()),
        };
        if run.state == State::AwaitingApproval {
            if run.plan.is_empty() {
                run.plan = plan(&self.team.models, &run.question).await?;
                self.runs.save(&run)?;
            }
            return Ok((JobState::NeedsUser, None));
        }
        advance(&mut run, &self.team, &self.runs).await?;
        if let State::AskUser { problem, .. } = run.state {
            return Ok((JobState::NeedsUser, Some(problem)));
        }
        let owner = self.store.job_owner(id).map_err(store)?;
        let report = publish_for(&run, &self.store, &owner)?;
        self.store.finish_job(id, &report, None).map_err(store)?;
        Ok((JobState::Done, None))
    }

    fn load(&self, id: &str) -> server::Result<Option<Run>> {
        self.runs.load(id).map_err(saving)
    }
}

impl<T: Transport, H> Jobs<T, H> {
    fn going(&self) -> std::sync::MutexGuard<'_, HashMap<String, AbortHandle>> {
        self.going.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Takes a job off the list when its task ends, and marks it as failed if the
/// code under it panicked. Else it would say "working" until the next restart.
struct Watch<'a, T: Transport, H> {
    jobs: &'a Jobs<T, H>,
    id: &'a str,
    ended: bool,
}

impl<T: Transport, H> Drop for Watch<'_, T, H> {
    fn drop(&mut self) {
        self.jobs.going().remove(self.id);
        // Not ended and no panic means the user deleted it.
        if self.ended || !std::thread::panicking() {
            return;
        }
        let why = Some("Something went wrong on our side. Try again.");
        let _ = self.jobs.store.set_job(self.id, JobState::Failed, why);
        self.jobs.alerts.send("a job crashed", self.id);
    }
}

fn saving(e: Error) -> server::Error {
    server::Error::Database(e.to_string())
}

/// What the user is told. The details of a database error are for us.
fn told(id: &str, error: &Error) -> String {
    if let Error::Store(details) = error {
        eprintln!("job {id}: {details}");
        return "Something went wrong on our side. Try again.".to_string();
    }
    error.to_string()
}

/// For our own log, which must not hold what the user or a model wrote.
fn kind(error: &Error) -> &'static str {
    match error {
        Error::MissingKey(_) => "a job stopped: an API key is missing",
        Error::LimitReached(_) => "a job stopped: an AI limit was reached",
        Error::Api(_) => "a job failed: a service did not answer",
        Error::BadReply(_) => "a job failed: an AI answer could not be used",
        Error::Store(_) => "a job failed: the database",
    }
}
