# OpenClaw jobs on hasami

These are the declarations of hasami's OpenClaw jobs (docs/plan.md, "OpenClaw runs the hasami side"). `openclaw-cron-apply` cannot apply them: it reads a `crons:` manifest and carries no `lightContext`, `sessionTarget` or `wakeMode`. A job is armed with `openclaw cron add`, passing each declared field, with `delivery.to` read from hasami's env file and `--model vllm/workhorse`, the local default, so no paid model runs. `af-publish` was armed this way on 2026-12-06 (Scott's go); the intake and gate jobs are not armed. Each job's trigger message runs one helper through `bin/af-helper`, which loads `~/.config/agent-factory/env` and refuses any command outside its fixed list, so the model passes no free argument.

| Job | Helper | Starts |
| --- | --- | --- |
| `af-intake` | intake | 05:02 UTC (00:02 EST) every day |
| `af-gate-build` | the gate, build path | the poller, on a new build result |
| `af-gate-puzzle` | the gate, puzzle path | the poller, on a new puzzle result |
| `af-publish` | publish | 05:40 UTC every day |

Every job sets `lightContext: true`, so workspace files stay out of the model's prompt and the message carries the whole instruction. The model sees only the one word the helper prints. It replies `NO_REPLY` on a quiet outcome and writes a short alert otherwise. `delivery.to: env:FACTORY_SLACK_CHANNEL` names the variable in hasami's env file that holds `#factory-talk`'s channel ID; it is read from there when the job is armed, and the value never enters this repo.

The gate's jobs have `trigger: poller` and no schedule. `systemd/af-hasami-poller.timer` starts them with `openclaw cron run` only when a result comment from Scott's account waits for a verdict.
