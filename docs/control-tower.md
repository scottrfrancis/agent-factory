---
id: SPEC-control-tower
type: spec
status: draft
owner: author
updated: 2026-12-04
visibility: public
tags: [agent-factory, control-tower, andon, grafana, prometheus, data-diode]
---

# Control Tower (draft spec)

One Grafana dashboard on mini that shows how the factory is running, a single pane of glass for Scott: the line, the queue, the run in progress, the checks and verdicts, spend against the caps, and the hosts. It is an andon board, the display that goes with the `STOP` file the plan already uses as its andon cord. It only shows; it runs nothing.

The research behind this draft is blogs note 07 (`research/07-control-tower.md`, 2026-12-04). None of the frameworks studied in notes 03 to 06 can watch this factory, since each shows only work its own runtime started. Scott chose Grafana over a page served from dev (2026-12-04), because mini already runs it beside a Prometheus that scrapes node-exporter on every host, dev.local and hasami included.

## Who uses it, and where

Scott, on the home LAN, in a browser on a desk screen or a phone. It works with the internet down, and it is safe to screenshot for the blog series, so it never shows puzzle text, answers, prompts, model output or credentials.

## The dashboard

One dashboard, `Factory`, read from top to bottom:

| Row | Panels | Source |
| --- | --- | --- |
| Line | a stat per host: running, or stopped with the reason and when | factory metrics |
| Now | the issue or day and part in progress, its rig, harness and model, elapsed time, turns, tool calls, tokens, and the age of the last event | factory metrics and the status file |
| Queue | a table of every build issue or puzzle part: state, dependencies, attempt, last verdict word | the status file |
| Checks and gate | red and green per attempt, the gate's last verdicts, and each hasami job's last run as ran, skipped or failed | factory metrics and the status file |
| Events | the last 50 factory events, such as "B-07 attempt 1: green", as allowlisted text | the status file |
| Spend | each proxy key against its budget, the month against the $200 cap, cost per issue, and tokens over time | LiteLLM's metrics or the factory's, and the record |
| Hosts | dev.local's free memory and CPU while rigs run, hasami's, Studio's oMLX up or down | node-exporter, already collected |
| Freshness | the age of each data source; a panel shows "stale" when its data is older than two minutes | the metrics' timestamps |

## How the data gets there

Grafana draws; it stores nothing. Three sources feed the dashboard:

1. **Prometheus on mini**, which already pulls host metrics from node-exporter on all five hosts and keeps 30 days. The factory adds its own numbers in Prometheus's text format:
   - The controller on dev and the gate on hasami write them to a `.prom` file in node-exporter's text-file directory after every change of state, written atomically. node-exporter serves the file with its host metrics, so no new service runs and Prometheus needs no new target.
   - The metrics include one gauge per issue state, the run in progress with its rig and model as labels, counters for turns, tool calls and tokens, spend per proxy key and its budget, `STOP` per host, and the time of the last state change.
   - LiteLLM's own Prometheus metrics, if the pinned v1.112.1 has them, add per-model spend and latency as a second scrape target.
2. **A status file on each host**, `status.json`, for what is not a number: the queue table and the recent events. The controller and the gate write it next to the `.prom` file. A static server on each host publishes only that directory, read-only, on a LAN port. Grafana reads it with the Infinity data source plugin.
3. **The run record** on dev, for cost per issue. It is summed into the factory metrics rather than read raw.

The rigs emit nothing themselves; they are one-shot containers. For live progress, the controller runs Claude Code with `--output-format stream-json --verbose` and pi with `--mode json`, writes each stream to the run directory, and keeps typed counters from it: turns, tool calls, test runs, failed builds and the last event. Today's `--output-format json` prints nothing until a run ends. The same change fills the record's tool-call and test-run fields.

## What may reach the dashboard

The writers emit allowlisted fields only, validated with `factory-core`'s types and patterns. This is the plan's data-diode white list applied to one more destination.

- Allowed: issue numbers and build ids; day and part; rig names; harness and model ids; verdict words; check results; counts, durations, times and money; the `STOP` reason as a fixed code; event lines built from those fields alone.
- Never: puzzle text or titles; answers or bounds; comment bodies; prompts or model output; raw log lines; branch contents; credentials or key aliases beyond the rig name.

No panel reads a log stream, because one log panel would let puzzle text or model output onto the screen. Tests, written first as for any build issue, check that a `.prom` file or status file never holds a field outside the list, an `answer` value, or any line of a `puzzle.md` in the test fixtures.

mini's Grafana lets anyone on the LAN view without signing in, and it is embedded in the Home Assistant network dashboard. The `Factory` dashboard goes in its own folder that the anonymous Viewer role cannot open, so the household does not see it, and Scott signs in to view it.

## Alerts

`#factory-talk` stays the one place alerts arrive, through hasami's Beaufort bot. Grafana alerting is not used for the factory, so the dashboard and Slack never disagree about what was announced.

## Build

The factory side is one build issue after B-05 (controller), B-06 (gate) and B-08 (record): the metric and status writers, the static servers, and the dashboard as provisioned JSON in this repo (`grafana/factory.json`). The mini side is configuration Scott approves first, since it changes a household service: the Infinity plugin, a provisioned data source for each status server, the dashboard file, and the folder permission. node-exporter on dev.local and hasami needs its text-file directory switched on if it is not already.

When Scott approves this draft, its content moves into `docs/plan.md` as a Control Tower section, which the build issue names in its `spec:` line. The streaming change to how the controller runs rigs goes into the Controller section before B-05 builds, so the controller is built with it.

## Open questions

To check before the build:

- whether node-exporter on dev.local and hasami runs with a text-file directory;
- whether LiteLLM v1.112.1 has a Prometheus metrics endpoint, and whether it needs a licence;
- which version of the Infinity plugin to pin, and whether it installs offline;
- whether `--bare` changes Claude Code's event stream.

## Until it exists

- The queue and verdicts: the `build` label's issue list in the public repo.
- Every accept and reject: `#factory-talk`.
- Runs and line stops: `~/af/logs/factory.log` on dev.local.
- Live calls and spend: LiteLLM's UI through a tunnel.
- dev.local's memory while rigs run: Grafana's Node Exporter Full dashboard.
