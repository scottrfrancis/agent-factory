---
id: SPEC-control-tower
type: spec
status: draft
owner: author
updated: 2026-12-04
visibility: public
tags: [agent-factory, control-tower, andon, observability, data-diode]
---

# Control Tower (draft spec)

A live page on the LAN that shows what the factory is doing: the queue, the run in progress, the checks and verdicts, spend against the caps, and whether the line is stopped. It is an andon board, the display that goes with the `STOP` file the plan already uses as its andon cord. It only shows; it has no buttons and runs nothing.

The research behind this draft is blogs note 07 (`research/07-control-tower.md`, 2026-12-04). None of the frameworks studied in notes 03 to 06 can watch this factory, since each shows only work its own runtime started. General tools cover spend and host health, not the queue, the verdicts or the line stops.

## Who uses it, and where

Scott, on the home LAN, in a browser, on a desk screen or a phone. It must work with the internet down, and it must be safe to screenshot for the blog series, so it never shows puzzle text, answers or anything else private.

## What it shows

| Panel | Contents | Source |
| --- | --- | --- |
| Line | `STOP` on dev and on hasami, with the reason and when it was set | each host's status file |
| Queue | every build issue or puzzle part: state, dependencies, attempt, last verdict word | dev's status file |
| Now running | issue or day and part, rig, harness, model, start time, elapsed time, turns, tool calls, tokens so far, the last event and its age | dev's status file, from the rig's event stream |
| Checks | red and green results for the current attempt | dev's status file |
| Gate | the last verdicts, and each hasami job's last run as ran, skipped or failed, with its duration | hasami's status file |
| Spend | each proxy key against its budget, the month against the $200 cap, and the date of the last reconciliation with the Console | dev's status file, from LiteLLM's spend API |
| Hosts | dev's free memory, the Studio watchdog's state, each poller's last poll time | both status files |
| Freshness | the age of each status file; a panel greys out when its file is older than two minutes | the page itself |

## How it works

1. dev's controller and hasami's gate each write a `status.json` after every change of state. They write atomically, to a temporary file and then a rename, into a directory that holds nothing else.
2. A static file server on each host serves only that directory, read-only, on a LAN port, with a CORS header for the page. It holds no credentials and mounts nothing else, so a bug in it cannot reach the gh login, the bot token or the Docker socket.
3. The page is one HTML file with no external scripts or fonts. It polls both status files every ten seconds and renders the panels above. Either host can serve it.
4. For live progress, the controller runs Claude Code with `--output-format stream-json --verbose` and pi with `--mode json`. It writes each stream to the run directory and keeps typed counters from it: turns, tool calls, test runs, failed builds and the last event. Today's `--output-format json` prints nothing until a run ends. The same change fills the record's tool-call and test-run fields.
5. Optionally, LiteLLM's Prometheus metrics go into the Prometheus behind mini's Grafana, for spend history and a budget alert. Those panels stay out of any dashboard the household can see.

## What the status files may hold

The writers emit allowlisted fields only, validated with `factory-core`'s types and patterns. This is the plan's data-diode white list applied to one more destination.

- Allowed: issue numbers and build ids; day and part; rig names; harness and model ids; verdict words; check results; counts, durations, times and money; the `STOP` reason as a fixed code.
- Never: puzzle text or titles; answers or bounds; comment bodies; prompts or model output; log lines; branch contents; any credential or key alias beyond the rig name.

Tests, written first as for any build issue, check that a status file never holds a field outside the list, an `answer` value, or a line of any `puzzle.md` in the test fixtures. The page renders only the fields it knows and ignores the rest.

## Build

One build issue, after B-05 (controller), B-06 (gate) and B-08 (record), since the writers live in those components. When Scott approves this draft, its content moves into `docs/plan.md` as a Control Tower section, which the build issue names in its `spec:` line.

## Open questions

For Scott:

- Which host serves the page, and on which port: dev, hasami, or mini beside the knowledge site.
- Whether Grafana should be the whole page instead (note 07's option B). That saves only the HTML page, and Grafana on mini allows anonymous viewing across the LAN.

To check before the build, unverified in note 07:

- whether LiteLLM's UI loads with the internet down;
- whether `--prometheus_metrics_port` exists in the pinned LiteLLM v1.112.1;
- whether the read-only `proxy_admin_viewer` role needs an Enterprise licence;
- whether `--bare` changes Claude Code's event stream.

## Until it exists

- The queue and verdicts: the `build` label's issue list in the public repo.
- Every accept and reject: `#factory-talk`.
- Runs and line stops: `~/af/logs/factory.log` on dev.local.
- Live calls and spend: LiteLLM's UI through a tunnel.
- dev.local's memory while rigs run: Grafana's Node Exporter Full dashboard.
