# Backend

Keeps the claim record in SQLite and serves it as JSON. The types and rules are in `crates/core/src/lib.rs`, and `crates/core/example-report.json` is a full report.

```sh
cargo run -p app   # only the backend
cargo start        # the backend and the website in web/
```

The program itself is in `crates/app`, which adds the routes for the agents. `cargo start` needs Node.js, and installs the website's packages the first time. It gives the website the backend's address in `TEKMERION_BACKEND`.

The backend runs on `http://127.0.0.1:4000` and saves to `tekmerion.db` in the folder you start it from. Set `TEKMERION_ADDR` and `TEKMERION_DB` to change that. Behind https, also set `TEKMERION_HTTPS=1`, so the sign-in cookie is never sent without it.

## Accounts

| Method and path | Body |
|---|---|
| `POST /api/account`: make an account, and sign in | `email`, `password` (10 to 200 characters) |
| `POST /api/session`: sign in | `email`, `password` |
| `GET /api/session`: who is signed in | |
| `DELETE /api/session`: sign out | |

Signing in sets a cookie that lasts 30 days. The browser sends it by itself, as long as the website passes `/api` on to the backend. Without it every other route answers 401.

- A report belongs to the user who made it. To anyone else it answers 404, the same as a report that doesn't exist.
- One check in `accounts.rs` covers every route with `{report}` in it, so a new route there is covered too.
- `store.create(...)` makes a report with no owner, which nobody can open over HTTP. For a user, call `store.create_for(&user, ...)`. Reports from before accounts have no owner either.
- After 10 wrong passwords an email has to wait 15 minutes.

**Before this goes online:** there is no way to reset a forgotten password, nobody checks that an email is really yours, and there is no limit on how many accounts one person makes.

## Routes

Every path below starts with `/api/reports`.

| Method and path | Body |
|---|---|
| `GET /` | |
| `POST /` | `kind` (`draft` or `question`), `title` |
| `GET /{report}` | |
| `GET /{report}?at={n}`: the report as it was after log row `n` | |
| `DELETE /{report}`: deletes the report for good | |
| `GET /{report}/log` | |
| `GET /{report}/saved-run`: the report and its log as one file | |
| `GET /{report}/standing`: what stands, falls, needs a check or was never checked | |
| `POST /{report}/sources` | `title`, and if known `authors`, `year`, `doi`, `url` |
| `PUT /{report}/sources/{id}/notice` | `notice`, `date` |
| `PUT /{report}/sources/{id}/includes` | `includes`: sources this one already counts |
| `PUT /{report}/sources/{id}/crossed-out` | `crossed_out` |
| `POST /{report}/claims` | `source_id`, `text`, `quote` |
| `PUT /{report}/claims/{id}/review` | `verdict`, `origin`, `disputed_by` |
| `POST /{report}/lines` | `text`, `claims`, `rests_on` |
| `PUT /{report}/lines/{id}/links` | `claims`, `rests_on` |
| `PUT /{report}/lines/{id}/suggestion` | `suggestion`, or `null` to remove it |
| `PUT /{report}/lines/{id}/dropped` | `dropped` |

`POST /api/saved-runs` takes such a file and opens it as a new report. `GET /health` answers `ok`.

An error looks like `{ "error": "there is no claim c9" }`.

## Rules

- A line rests only on earlier lines, so links never go in a circle.
- A line stands only if a source that is left was reviewed as `supported`. Until then it is `not_checked`.
- A source that repeats or counts a crossed-out or retracted one doesn't hold a line up by itself.
- A claim with no quote can't be marked `supported`.
- An agent can't change a link the user set.
- `standing` is worked out each time from what is saved, so it is never out of date. The rule is in `crates/core/src/judge.rs`.
- A line's text never changes. A new wording is saved next to it as a suggestion.
- Every change adds a row to the log. The database refuses to edit those rows, and deletes them only together with the whole report.
- Deleting a report deletes the draft, the quotes, the log and what the agents saved while they worked on it, and overwrites the space they took in the file. A saved run that someone downloaded is theirs to delete. Backups keep it for up to 7 days.

## Saved runs

A saved run is one JSON file, so the demo works without internet. When it is opened, the report has `saved_run` set to the time it was saved. **Always show that on the page**, so nobody takes it for a live run.

To replay one, ask for `?at={n}` with each row number from the log. `saved_run` is set there too. The file has no keys in it, but it does have the user's text.

When a file is opened, every row of its log goes through the rules above again. The file is refused if a row, or the report, says anything else. That catches damaged files. It doesn't prove who made the file: someone can still write a false file that keeps every rule.

## For the agents

Agents run in the same program, so they call `Store` directly and give their name: `store.add_claim(&report, claim, Who::Agent("Extractor"))`. Anything that comes in over HTTP is logged as the user.

For a step that changes nothing, such as a search with no results, call `store.note(&report, Who::Agent("Discovery"), "Searched arXiv: 0 papers")`. It shows up in the log and in the saved run.

## Private drafts and AI

Nothing in this crate sends text to an AI. `crates/app` does, and it refuses a report with `kind: draft` unless `TEKMERION_PRIVATE_AI=1`. The draft check (#32) must ask the same. A draft may only go to a provider that doesn't train on it. Checked on 26 December 2026:

- **Gemini:** on the free tier, Google uses the text to improve its products and people may read it. On the paid tier it doesn't. Paid means that the key's Cloud project has an active billing account ([terms](https://ai.google.dev/gemini-api/terms)).
- **Groq:** may not train on what we send, on any tier. It can keep logs for up to 30 days, unless Zero Data Retention is turned on in its settings ([your data](https://console.groq.com/docs/your-data), [agreement](https://console.groq.com/docs/legal/services-agreement)).

## Why SQLite and not PostgreSQL

We stay on SQLite for the pilot.

- One program on one computer writes to it, and 10 students make far fewer changes than it can take.
- There is nothing else to install or run, so `cargo start` stays one command, and the finale works without internet.
- A backup is one file. `crates/app` makes one every day.

We move to PostgreSQL when we need more than one server, or when changes have to wait for each other. The tables are plain SQL, but the triggers, the times and the overwriting of deleted text would have to be done again.
