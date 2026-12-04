---
id: SPEC-control-tower
type: spec
status: accepted
owner: author
updated: 2026-12-04
visibility: public
tags: [agent-factory, control-tower, andon, grafana, prometheus, data-diode]
---

# Control Tower: design notes

The buildable spec is the [Control Tower](plan.md#control-tower) section of the plan, built as B-14 after B-05, B-06 and B-08 (Scott, 2026-12-04). These notes keep the reasoning and the steps on mini. One Grafana dashboard on mini, `AoC Factory`, shows how the factory is running, a single pane of glass for Scott: the line, the queue, the run in progress, the checks and verdicts, spend against the caps, and the hosts. It is an andon board, the display that goes with the `STOP` file the plan already uses as its andon cord. It only shows; it runs nothing.

The research behind this draft is blogs note 07 (`research/07-control-tower.md`, 2026-12-04). None of the frameworks studied in notes 03 to 06 can watch this factory, since each shows only work its own runtime started. Scott chose Grafana over a page served from dev (2026-12-04), because mini already runs it beside a Prometheus that scrapes node-exporter on every host, dev.local and hasami included.

## Who uses it, and where

Scott, on the home LAN, in a browser on a desk screen or a phone. It works with the internet down, and it is safe to screenshot for the blog series, so it never shows puzzle text, answers, prompts, model output or credentials.

## The dashboard and the data path

The plan's section lists the metrics, the status file, the rows and the tests. In short: the controller and the gate write a Prometheus-format `metrics` file and a `status.json` into `~/af/status/` on each host; a static server publishes that directory on port 9466; mini's Prometheus scrapes it and Grafana's Infinity plugin reads the JSON. The rows follow the pipeline: the line and the run in progress, the advent calendar of days by part, time in each stage, the rig scoreboard, spend, the bootstrap, and capacity.

node-exporter on dev.local and hasami runs as the stock `prom/node-exporter` container with no text-file directory (checked 2026-12-04). Scraping the status servers leaves it untouched, and mini's configuration changes anyway for the plugin.

The rigs emit nothing themselves; they are one-shot containers. The controller runs them with streaming output and counts turns, tool calls and tokens from the stream, which the plan's Controller section now requires.

## What may reach the dashboard

The writers emit allowlisted fields only, validated with `factory-core`'s types and patterns. This is the plan's data-diode white list applied to one more destination.

- Allowed: issue numbers and build ids; day and part; rig names; harness and model ids; verdict words; check results; counts, durations, times and money; the `STOP` reason as a fixed code; event lines built from those fields alone.
- Never: puzzle text or titles; answers or bounds; comment bodies; prompts or model output; raw log lines; branch contents; credentials or key aliases beyond the rig name.

No panel reads a log stream, because one log panel would let puzzle text or model output onto the screen. Tests, written first as for any build issue, check that a `.prom` file or status file never holds a field outside the list, an `answer` value, or any line of a `puzzle.md` in the test fixtures.

mini's Grafana lets anyone on the LAN view without signing in, and it is embedded in the Home Assistant network dashboard. The `AoC Factory` dashboard goes in its own folder that the anonymous Viewer role cannot open, so the household does not see it, and Scott signs in to view it.

## Alerts

`#factory-talk` stays the one place alerts arrive, through hasami's Beaufort bot. Grafana alerting is not used for the factory, so the dashboard and Slack never disagree about what was announced.

## Steps on mini, done on 2026-12-04 with Scott's approval

Backups of the two edited files on mini end in `.bak-aoc-20261204-1419`.

1. Install the Infinity plugin, at a pinned version: 4.1.8, through `GF_PLUGINS_PREINSTALL_SYNC`.
2. Add two scrape targets to `prometheus.yml`: dev.local and hasami on port 9466, path `/metrics`.
3. Provision the Infinity data source and `grafana/aoc-factory.json` from this repo.
4. Put the dashboard in its own folder and remove the anonymous Viewer role's access to it.

## Open questions

To check before the build:

- whether LiteLLM v1.112.1 has a Prometheus metrics endpoint, and whether it needs a licence;
- which version of the Infinity plugin to pin, and whether it installs offline;
- whether `--bare` changes Claude Code's event stream.

## Until it exists

- The queue and verdicts: the `build` label's issue list in the public repo.
- Every accept and reject: `#factory-talk`.
- Runs and line stops: `~/af/logs/factory.log` on dev.local.
- Live calls and spend: LiteLLM's UI through a tunnel.
- dev.local's memory while rigs run: Grafana's Node Exporter Full dashboard.
