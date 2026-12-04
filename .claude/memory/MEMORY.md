# Memory index

- [Build plan](../../docs/plan.md): hosts, the issue thread, the bootstrap and its build issues, components, rigs, containment, budget, rules, schedule.
- [Decisions](../../docs/decisions/): ADR-0001 to ADR-0012; ADR-0005 and ADR-0006 are still proposed.
- [Action items](../../ACTION_ITEMS.md): announced to Beaufort as project `agent-factory`.
- Secrets live in `~/.config/agent-factory/env` (mode 600) on dev.local and hasami, outside every checkout. Move a secret between hosts on stdin, never in a command line or a session's output.
- hasami and dev.local never connect to each other; every exchange goes through issues in `agent-factory-data` (ADR-0009).
- Rig C uses Studio's oMLX (`coder`), an exception to the KB's coder/workhorse policy. Studio must be kept awake overnight.
- Research and the blog series live in `/Volumes/workspace/blogs/agent-factory/`. This repo is for the work.
