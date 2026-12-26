# agents

## Model helper

Make one `Models` and share it, so limits are counted in one place.

| Call | Model | Use it for |
|---|---|---|
| `generate(Tier::Lite, system, prompt)` | Gemini 3.5 Flash Lite | Small steps |
| `generate(Tier::Flash, system, prompt)` | Gemini 3.8 Flash | Final writing. 20 free requests a day |
| `generate_json(tier, system, prompt, schema)` | Either | JSON that follows a schema |
| `check(prompt)` | GPT-OSS 120B on Groq | One check |
| `check_many(instruction, items, answers)` | GPT-OSS 120B on Groq | Many checks, up to 10 in a request |

Put `GEMINI_API_KEY` and `GROQ_API_KEY` in `.env` in the repo root. Then, from the root:

```bash
cargo run -p agents --example ping   # one real call to each provider
cargo test -p agents                 # no keys or network needed
```

The limit counts are kept in memory, so a restart starts from zero.

## Known limit

The Skeptic compares claims for disagreements against the first 4,500 characters of the claim list only. In a long run, later claims are not compared.

- A claim too long for one Groq request is left unchecked, so the Writer does not use it.
- Daily counts reset 24 hours after the first request. The providers reset at a fixed hour.
