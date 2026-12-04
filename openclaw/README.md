# OpenClaw jobs on hasami

These are the declarations of hasami's OpenClaw jobs, applied with `openclaw-cron-apply` like hasami's other jobs (docs/plan.md, "OpenClaw runs the hasami side"). Each job's trigger message runs one helper through `bin/af-helper`, which loads `~/.config/agent-factory/env` and refuses any command outside its fixed list, so the model passes no free argument.

| Job | Helper | Starts |
| --- | --- | --- |
| `af-intake` | intake | 05:02 UTC (00:02 EST) every day |
| `af-gate-build` | the gate, build path | the poller, on a new build result |
| `af-gate-puzzle` | the gate, puzzle path | the poller, on a new puzzle result |
| `af-publish` | publish | 05:40 UTC every day |

Every job sets `lightContext: true`, so workspace files stay out of the model's prompt and the message carries the whole instruction. The model sees only the one word the helper prints. It replies `NO_REPLY` on a quiet outcome and writes a short alert otherwise. `delivery.to: env:FACTORY_SLACK_CHANNEL` names the variable in hasami's env file that holds `#factory-talk`'s channel ID; the applier fills it in, and the value never enters this repo.

The gate's jobs have `trigger: poller` and no schedule. `systemd/af-hasami-poller.timer` starts them with `openclaw cron run` only when a result comment from Scott's account waits for a verdict.
