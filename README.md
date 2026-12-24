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

Planned stack: Gemini Flash to plan and write, GPT-OSS on Groq to check, LangGraph, FastAPI, Next.js, PostgreSQL with pgvector. Papers and retraction notices come from arXiv, OpenAlex and Crossref.

## Limits

- "Backed by a source" does not mean "true".
- A retraction that Crossref does not list will be missed.
- A model can link a line to the wrong source, so the user can correct the links.

## Earlier work we build on

DeepRewind, ARIS, LaunderBench and Citogenesis.
