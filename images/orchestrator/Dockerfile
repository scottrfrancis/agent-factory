# The orchestrator test's image (Scott, 2026-12-13; blogs plan PLAN-aoc-orchestrator-test): the puzzle
# image's harnesses (Claude Code and Codex, with web tools off and the proxy as Codex's provider),
# the factory's own vendored crates in place of the puzzle set, so an orchestrator can build and test
# this repository offline, and `delegate`, the one command that hands a task to the laptop's worker
# through the spool B-103 serves. Built on dev:
#
#   docker build -t af-orch:stage0 images/orchestrator
FROM af-toolchain:stage0 AS factory
FROM af-puzzle:stage0
USER root
COPY --from=factory /opt/vendor /opt/vendor
COPY delegate /usr/local/bin/delegate
RUN chmod 755 /usr/local/bin/delegate
USER rig
RUN claude --version && codex --version && delegate 2>&1 | grep -q usage
