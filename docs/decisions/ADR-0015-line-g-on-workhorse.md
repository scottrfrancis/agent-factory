# ADR-0015: Line G uses dev-ai's workhorse through a relay on BladeRunner14

- **Status:** Superseded by ADR-0017 (line G) and ADR-0018 (line C)
- **Date:** 2026-12-06
- **Deciders:** Scott
- **Related ADRs:** ADR-0014 (amends)

## Context

ADR-0014 put line G's whole rig on BladeRunner14: oh-my-pi with the laptop's own Qwen3.6-35B-A3B on llama.cpp, on an internal Docker network whose only other host is the model container. Through day 7 the line solved days 1 to 5, after a prompt fix for its workspace layout, and ran out of its 45-minute wall limit on day 6 part 1 twice and day 7 part 2 once. The laptop decodes about 43 tokens a second, so a hard part's 100,000 output tokens do not fit in the wall limit. Line C (pi on Studio's `coder`) shares Studio's model server with line D, and the two were the slowest lines on day 7.

dev-ai's vLLM serves `workhorse` (Qwen3.8-27B NVFP4) at 84 to 110 tokens a second with a 131,072-token window and tool calling, and BladeRunner14 already holds a key for it.

## Decision

We will run line G's rig on BladeRunner14 as before, with `workhorse` as its model, and take line C out of the run (Scott, 2026-12-06). On the laptop, the `af-llama` container on the internal network `af-g` becomes a relay that forwards each request to dev-ai's vLLM with the laptop's vLLM key, in place of the llama.cpp container. The rig's container still reaches one host, `af-llama`, and never holds the key. Rig G's line in `config/rigs.toml` names `workhorse`, so its rows name the model that ran. Line C is held by leaving its proxy key out of dev's env file.

## Consequences

- **Positive:** omp on G gets a model about twice as fast and stronger at code, without a build or a change to the rig's containment. Studio's `coder` serves only line D.
- **Negative:** G now shares dev-ai's GPU with hasami's agents, Hazel and mail triage, and vLLM there serves two requests at a time, so a busy factory night slows them and they slow G. The relay is laptop-side configuration (a `docker` stand-in on the forced command's `PATH`), not code in this repo, until B-65 moves model settings into config. G's rows keep the `llama_image` field, which now names the llama.cpp image that no longer runs; `model_sha256` hashes a file on the laptop that names `workhorse`.
- **Neutral:** G's results from days 1 to 7 stay as Qwen3.6-35B-A3B's. Equivalent pricing (B-58) needs a `workhorse` entry.

## Alternatives considered

- **Run G's rig on dev through the LiteLLM proxy.** Lost: Scott kept G on BladeRunner14, and dev runs every rig on one image without omp.
- **Keep the laptop's model with a thinking budget.** Tried 2026-12-06: it ended the truncated thinking turns, but day 6 part 1 still timed out.
