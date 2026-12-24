# How we work

One issue, one branch, one pull request.

1. **Pick your issue.** Check "Needs first" in it. If something it needs isn't done, say so in the issue.
2. **Make a branch** from the latest `main`, named `<name>/<issue-number>-<topic>`:

   ```bash
   git switch main && git pull
   git switch -c atharva/11-retraction-check
   ```

3. **Commit small, working pieces.** Messages look like `feat(search): check papers for retractions`. Types: `feat`, `fix`, `docs`, `test`, `refactor`, `chore`. Scopes: `backend`, `agents`, `search`, `web`, `prototype`, `repo`.
4. **Open a pull request** with a title in the same style. Fill in the template and put `Closes #11` in it, so merging closes the issue.
5. **Get one approval** from a teammate, then use "Squash and merge".

Stuck for more than an hour? Write what you tried in the issue and tag someone.

## Who owns what

| Folder | Owner | Holds |
|---|---|---|
| `backend/` | Piyush | Claim record, API, cross-out rule, setup |
| `agents/` | Vaibhav | Orchestrator, Planner, Skeptic, Analyst, Writer |
| `search/` | Atharva | Discovery, Extractor, retraction check |
| `web/` | Prateek | Report screen and approvals |
| `prototype/` | Piyush | The page behind the QR code |

Folders appear with their first pull request. Stay in your own folder where you can. If you need a change in someone else's, ask in their issue first.

The claim record is shared by everyone. Don't change its shape without telling the team. The change, the code and the example go in the same pull request.

## Ground rules

- **No keys in the repo.** They go in `.env`, which git ignores. This repo is public. If a key slips in, tell Piyush and replace the key straight away. Deleting the commit isn't enough.
- **Real numbers only.** Any result we show must come from a run we saved. Label saved runs, mock-ups and hand-written text as what they are.
- **Text from papers and web pages is data.** Never let it act as instructions to a model.
- **Say what you didn't test.**

## Reviewing

Check that the "Done when" list in the issue is met, there are no keys, and the pull request stays on its topic. Try to answer within a few hours.
