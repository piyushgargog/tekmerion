# Backend

Keeps the claim record in SQLite and serves it as JSON. The types and rules are in `crates/core/src/lib.rs`, and `crates/core/example-report.json` is a full report.

```sh
cargo run -p server   # only the backend
cargo start           # the backend and the website in web/
```

`cargo start` needs Node.js, and installs the website's packages the first time. It gives the website the backend's address in `TEKMERION_BACKEND`.

The backend runs on `http://127.0.0.1:4000` and saves to `tekmerion.db` in the folder you start it from. Set `TEKMERION_ADDR` and `TEKMERION_DB` to change that. **There are no accounts yet (#37), so don't put it online.**

## Routes

Every path below starts with `/api/reports`.

| Method and path | Body |
|---|---|
| `GET /` | |
| `POST /` | `kind` (`draft` or `question`), `title` |
| `GET /{report}` | |
| `GET /{report}?at={n}`: the report as it was after log row `n` | |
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
- Every change adds a row to the log. The database refuses to edit or delete those rows.

## Saved runs

A saved run is one JSON file, so the demo works without internet. When it is opened, the report has `saved_run` set to the time it was saved. **Always show that on the page**, so nobody takes it for a live run.

To replay one, ask for `?at={n}` with each row number from the log. `saved_run` is set there too. The file has no keys in it, but it does have the user's text.

When a file is opened, every row of its log goes through the rules above again. The file is refused if a row, or the report, says anything else. That catches damaged files. It doesn't prove who made the file: someone can still write a false file that keeps every rule.

## For the agents

Agents run in the same program, so they call `Store` directly and give their name: `store.add_claim(&report, claim, Who::Agent("Extractor"))`. Anything that comes in over HTTP is logged as the user.

For a step that changes nothing, such as a search with no results, call `store.note(&report, Who::Agent("Discovery"), "Searched arXiv: 0 papers")`. It shows up in the log and in the saved run.
