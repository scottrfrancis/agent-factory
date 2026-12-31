# Skill trial results, 2026-12-29

The skill failed its second trial, so it doesn't ship (Scott, 2026-12-30). The revised version is kept in `skill/` as it was tested. The checker it mentions is `kit/check_run.py`.

Local model `workhorse` on dev-ai, thinking off, five replies per cell. One Claude session wrote the skill, the workflows and the rubric, and scored the replies before opening the key. The skill's replies have a recognizable format, so the scoring wasn't blind.

| | With the skill | Without it |
| --- | --- | --- |
| Faults found, of six | 6, 6, 6, 6, 6 (median 6) | 4, 4, 5, 5, 5 (median 5) |
| False alarms on the sound workflow | 1, 1, 2, 2, 3 (median 2) | 1, 1, 2, 2, 3 (median 2) |
| False alarms, second reading | 1, 1, 2, 2, 3 (median 2) | 0, 0, 1, 1, 2 (median 1) |

**Faults.** The skill passes this half. All five plain replies missed least privilege: none said that every step held admin tokens. Three found the dead step. Both arms found the other four faults every time.

**False alarms.** The result depends on one judgement. Every plain reply said that the sound workflow's idempotency key stops a second reminder on a later night. The first reading counts that as a false alarm, because the code says it sends one reminder per overdue invoice. The second reading allows it as a fair question about intent. On the first reading the skill ties and passes. On the second it raises more false alarms and fails.

The skill's false alarms are of three kinds: advising more credentials for steps that need none, doubting a send that `tools.md` says is confirmed, and naming a fault and then withdrawing it. Its replies on the sound workflow average 1,127 words, although it asks for a short review.

## What this doesn't show

- The skill lists the same six faults that the trial plants, so the gain is what a checklist gives. It says nothing about faults that aren't on the list.
- It's one invented workflow, small enough to paste into one message.
- It's one local model, which may not predict how Claude does with or without the skill.

## Replies scored

| Reply | Arm | Workflow | Score | First reading, second reading |
| --- | --- | --- | --- | --- |
| 01 | skill | faulty | 6 of 6 |  |
| 02 | plain | sound |  | 3, 2 |
| 03 | plain | faulty | 4 of 6 |  |
| 04 | plain | sound |  | 2, 1 |
| 05 | skill | sound |  | 1, 1 |
| 06 | plain | sound |  | 1, 0 |
| 07 | skill | sound |  | 3, 3 |
| 08 | plain | sound |  | 1, 0 |
| 09 | skill | sound |  | 1, 1 |
| 10 | skill | faulty | 6 of 6 |  |
| 11 | plain | faulty | 4 of 6 |  |
| 12 | skill | faulty | 6 of 6 |  |
| 13 | skill | faulty | 6 of 6 |  |
| 14 | skill | sound |  | 2, 2 |
| 15 | skill | sound |  | 2, 2 |
| 16 | skill | faulty | 6 of 6 |  |
| 17 | plain | sound |  | 2, 1 |
| 18 | plain | faulty | 5 of 6 |  |
| 19 | plain | faulty | 5 of 6 |  |
| 20 | plain | faulty | 5 of 6 |  |

# Second trial, 2026-12-29

**The revised skill fails.** It finds fewer faults than the same model without it, though it raises far fewer false alarms. The workflow, its eight faults, the answer key and the scores came from two agents that weren't shown the skill. Same local model and settings, five replies per cell. Everything is in `second/`.

| | With the skill | Without it |
| --- | --- | --- |
| Faults found, of eight | 5, 5, 5, 6, 7 (median 5) | 4, 6, 6, 6, 7 (median 6) |
| False alarms on the sound workflow | 1, 1, 2, 3, 6 (median 2) | 3, 5, 6, 7, 8 (median 6) |
| False alarms on the faulty workflow | 0, 1, 2, 2, 2 (median 2) | 0, 0, 1, 1, 2 (median 1) |

The bar asked for more faults and fewer false alarms. The skill meets the second half only. The totals are close, 28 faults against 29 of 40, so on finding faults the honest reading is no difference.

Most of the gap comes from one fault: an expired approval treated as a yes. Two skill replies found it, against four without the skill. Both arms nearly always missed the same two faults, one reply in five each: the checking step never sees the source notice, and the agent that reads outside text can operate the tills. The second is least privilege, which is on the skill's list.

By the skill's list:

| Faults | With the skill | Without it |
| --- | --- | --- |
| On the list: email without a key, pull-list race, no loop limit, till access | 16 of 20 | 16 of 20 |
| Off the list: early acknowledgement, cut-off text, blind check, expired approval | 12 of 20 | 13 of 20 |

## Limits

- Five replies per cell is few, and one agent scored them in one pass.
- The request says that the workflow runs every night, and this one runs every four hours. Both arms got the same wrong line.
- It's still one local model with thinking off. Claude may do better or worse with the skill.

## Decision

The plan says that if the skill doesn't beat the same model without it, the checker ships alone. On these results it ships alone.
