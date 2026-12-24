# agents

## Model helper (`llm.py`)

| Call | Model | Use it for |
|---|---|---|
| `llm.plan(prompt, system=None, schema=None)` | Gemini Flash | Planning and writing |
| `llm.check(prompt, as_json=False)` | GPT-OSS-120B on Groq | One check |
| `llm.check_many(instruction, items)` | GPT-OSS-120B on Groq | Many checks, up to 10 in a request |

Make one `LLM()` and share it, so the limit counting covers every agent.

Setup: copy `agents/.env.example` to `.env` in the repo root and add your keys. Then run these from the repo root:

```bash
python -m agents.llm                # one real call to each model
python -m unittest discover agents  # tests, no keys or network needed
```

## Limits

- Groq: the helper stays under 10 requests and 8,000 tokens a minute. It stops at 100 requests or 200,000 tokens in one run.
- The daily counts are not saved, so a second run starts from zero. Groq still enforces the real limit.
- Gemini: no free-tier numbers are published for Flash, so the helper only waits and retries. Your limits are shown in Google AI Studio.
- A busy or rate-limited model is retried up to 5 times. A wait longer than 90 seconds raises `LimitReached`.
