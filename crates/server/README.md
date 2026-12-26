# Backend

Keeps the claim record in SQLite and serves it as JSON. The types and rules are in `crates/core/src/lib.rs`, and `crates/core/example-report.json` is a full report.

```sh
cargo run -p server
```

It runs on `http://127.0.0.1:4000` and saves to `tekmerion.db` in the folder you start it from. Set `TEKMERION_ADDR` and `TEKMERION_DB` to change that. **There are no accounts yet (#37), so don't put it online.**

## Routes

Every path below starts with `/api/reports`.

| Method and path | Body |
|---|---|
| `GET /` | |
| `POST /` | `kind` (`draft` or `question`), `title` |
| `GET /{report}` | |
| `GET /{report}/log` | |
| `GET /{report}/standing`: what stands, falls or needs a check now | |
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

An error looks like `{ "error": "there is no claim c9" }`.

## Rules

- A line rests only on earlier lines, so links never go in a circle.
- A claim with no quote can't be marked `supported`.
- An agent can't change a link the user set.
- `standing` is worked out each time from what is saved, so it is never out of date. The rule is in `crates/core/src/judge.rs`.
- A line's text never changes. A new wording is saved next to it as a suggestion.
- Every change adds a row to the log. The database refuses to edit or delete those rows.

## For the agents

Agents run in the same program, so they call `Store` directly and give their name: `store.add_claim(&report, claim, Who::Agent("Extractor"))`. Anything that comes in over HTTP is logged as the user.
