# app

The program: the backend, the agents and the search together.

```sh
cargo run -p app   # only the backend
cargo start        # the backend and the website in web/
```

It needs `GEMINI_API_KEY` and `GROQ_API_KEY` in `.env`. Without them everything else still works, and a run stops with a message that says which key is missing.

## Runs

A run is work the agents do for a user. All of these need a session (see `crates/server/README.md`), and someone else's run answers 404.

| Method and path | Body |
|---|---|
| `POST /api/runs`: ask a question | `question` |
| `GET /api/runs`: the user's runs, newest first | |
| `GET /api/runs/{run}`: where it is, and what the agents have so far | |
| `PUT /api/runs/{run}/plan`: accept the plan, or an edited one | `plan`: 1 to 5 search tasks |
| `POST /api/runs/{run}/resume`: carry on, or try the failed step again | |
| `POST /api/runs/{run}/search-again`: new sources instead of the failed step | |
| `DELETE /api/runs/{run}`: stops it and deletes it. A report it wrote stays | |
| `POST /api/reports/{report}/repairs`: find new proof for the fallen lines | |

1. `POST /api/runs`. The Planner makes a plan, and the run waits with `state: needs_user`.
2. The user approves it with `PUT .../plan`. Ask for the run every few seconds to show progress. `run.state` has the step.
3. At `state: done`, `report` is the id of the report, which works like any other.
4. After a source is crossed out, `POST .../repairs`. The Writer first tries the claims already saved. If they aren't enough, the agents search for new papers. The new wording is saved as a suggestion, and the line itself never changes. `message` names the lines nothing was found for.

| `state` | Means |
|---|---|
| `queued`, `working` | Ask again soon |
| `needs_user` | A plan to approve, or `message` says what went wrong and the user picks `resume` or `search-again` |
| `paused` | A limit or a missing key. `message` says which. `resume` carries on |
| `failed` | `message` says why. `resume` tries again |
| `done` | `report` is ready |

A paper that was found but not used stays in the report, with no claims. The reason is in the log.

## Queue, limits and alerts

- Three jobs run at once, and the rest wait in order. A user has one at a time.
- A run is saved after every step. After a restart it carries on by itself.
- One report can use 1,000,000 AI tokens and one day 5,000,000, for all users together. `TEKMERION_REPORT_TOKENS` and `TEKMERION_DAY_TOKENS` change that. The day is in UTC. A request that is already on its way when a limit is reached still finishes.
- `TEKMERION_ALERT_URL` is a Slack or Discord webhook that hears about failures. The log and the alerts hold fixed words and a job's id, never a user's text or a key.
- `TEKMERION_WRITER=flash` writes with the better model, which has 20 free requests a day.

## Checking again after a report is done

Once a day every paper with a DOI, in every saved report, is looked up in Crossref again. What it finds goes into the report, so the lines change as they do after any retraction. If Crossref can't be reached at all, it tries again every hour.

When a paper was retracted, its user gets one email. It names the lines that no longer stand. The same retraction is never mailed twice. For a private draft the email has only the line numbers, because an email passes through other companies.

| Method and path | Body |
|---|---|
| `GET /api/news`: retractions found after the user's reports were made | |
| `GET /api/mail`, `PUT /api/mail`: whether the user gets these emails | `on` |
| `GET /api/mail/off?key=`: the link in the email, a page with one button | |
| `POST /api/mail/off?key=`: turns them off without signing in | |

Emails need three settings. Without them the check still runs, and the news is only on the website.

| Setting | Example |
|---|---|
| `TEKMERION_SMTP` | `smtps://user:password@smtp.example.com`. It is a secret, so it goes in `.env` |
| `TEKMERION_MAIL_FROM` | `Tekmerion <hello@example.com>` |
| `TEKMERION_URL` | The website's address, for the links |

A saved run is a copy of the past, so it is not checked again.

## Backups

- Once a day the whole database is copied to `backups/tekmerion-<day>.db`, and checked. Seven are kept. A failure goes to the alerts.
- They hold everyone's drafts, so only the user who runs the program can read them. Git ignores them.
- **They are on the same disk.** Point `TEKMERION_BACKUPS` to another disk before real users come.
- A deleted report stays in the backups for up to 7 days. The website must say so where a user deletes one.

To put one back, stop the program and run this. What was there is kept under a new name.

```sh
cargo run -p app -- --restore backups/tekmerion-2026-12-26.db
```

A report that was deleted after that day comes back too, so delete it again.

## Private drafts

The agents don't touch a report with `kind: draft` unless `TEKMERION_PRIVATE_AI=1`. Set that only when the Gemini key belongs to a project with billing turned on. `crates/server/README.md` says why. Even then, the words of a fallen line go to OpenAlex and arXiv as a search.

## Known gaps

- If the program stops in the second in which a finished run becomes a report, the user can find a half-saved copy next to the whole one.
- Search keeps nothing from a step that was cut off, so that step costs its tokens again.
