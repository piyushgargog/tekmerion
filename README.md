# Tekmerion

Cross out a source. See what falls.

Tekmerion (Greek for "proof") is a research assistant for people writing literature reviews. It writes a report and remembers which source every key line rests on. Cross out a source, for example because it was retracted, and:

- lines with another independent source stay
- lines that lost their only source fall
- lines that rest on a fallen line are marked "check again"
- agents look for new proof, then repair the line or ask you

Built by Team Outliers for GENISYS '27, problem statement 05 (AgentForge).

## What works today

| Part | Status |
|---|---|
| Cross-out page (`prototype/`) | Works. The report in it was written by hand from real papers. No AI runs in it. |
| Draft check (`prototype/`) | Works. Paste text with numbered citations, and it looks up each DOI in Crossref for a retraction. No AI runs in it. |
| Agents, search, live reports | Planned, not built yet |

To try it, open `prototype/index.html` in a browser. There is nothing to install.

The rule that decides what falls is the `judge` function in `prototype/report.js`.

## Planned design

Six agents share one record of claims, and an orchestrator hands out the work.

| Agent | Job |
|---|---|
| Planner | Splits the question, and re-plans when a source falls |
| Discovery | Finds papers, and new proof for fallen lines |
| Extractor | Pulls claims with the exact quote |
| Skeptic | Asks who said it first, and who disagrees |
| Analyst | Maps which line rests on which source |
| Writer | Writes from saved claims only |

## Planned stack

| Part | Built with |
|---|---|
| Claim record, backend, agents, search | Rust: Axum, Tokio, reqwest, serde |
| Agent loop | Our own. It saves its state after every step, so a run can pause for the user and carry on later |
| Database and step log | SQLite |
| Writing | Gemini 3.8 Flash |
| Checking | GPT-OSS 120B on Groq |
| Papers and retraction notices | OpenAlex, arXiv, Crossref |
| Website | Next.js, TypeScript, Tailwind |
| Prototype page | HTML, CSS, JavaScript |

## Limits

- "Backed by a source" does not mean "true".
- A retraction that Crossref does not list will be missed.
- A model can link a line to the wrong source, so the user can correct the links.

## Earlier work we build on

DeepRewind, ARIS, LaunderBench and Citogenesis.
