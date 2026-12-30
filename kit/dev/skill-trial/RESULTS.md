# Skill trial results, 2026-12-29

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
