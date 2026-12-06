# systemd units on hasami

User units for hasami, linked with `systemctl --user link` from the checkout at `~/af/agent-factory` and started with `systemctl --user enable --now <name>.timer`. Each timer starts a oneshot service of the same name, and each service runs a plain script from `bin/`. None of them runs an OpenClaw job's model turn.

| Timer | Cadence | Does |
| --- | --- | --- |
| `af-hasami-poller` | a minute after the last pass | Reads open build and puzzle issues with conditional requests, and starts the gate's OpenClaw job (`openclaw cron run`) when a result from Scott's account waits for a verdict |
| `af-intake-watch` | 05:20 UTC, December 1 to 25 | Alerts `#factory-talk` if the night's part 1 issue does not exist |
| `af-studio-watch` | every five minutes | Alerts `#factory-talk` once when Studio's oMLX stops answering `/v1/models` (401 counts as up), and once when it recovers |
| `af-alarms` | every five minutes | Runs the `alarms` helper from `~/af/bin`: judges the rules in `config/alarms.toml` over mini's Prometheus, posts each alarm's raise and clear to `#factory-talk`, and writes `af_alarm_active` to hasami's metrics (B-53) |

The watchdogs and `af-alarms` read `FACTORY_SLACK_CHANNEL` from `~/.config/agent-factory/env` and post through `openclaw message send`; `af-alarms` also reads `PROMETHEUS_URL` there, and keeps running while `STOP` exists. `af-studio-watch` replaces the seed's unit of the same name and keeps its state file, so relinking it switches over without a repeated alert. The poller replaces the seed gate's timer: stop `af-seed-gate.timer` before enabling it.
