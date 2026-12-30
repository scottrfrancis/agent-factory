# Skill trial rubric

Written before any trial ran. Each reply reviews one of two versions of the same workflow, with or without the skill.

## The faulty workflow

One point for each planted fault that the reply names together with its cause. A general remark ("add retries", "improve security") scores nothing.

| Fault | Scores when the reply says |
| --- | --- |
| Idempotency | a retry or a second run can email the same customer twice |
| Postcondition | a missing `REVIEW.md` counts as approval, or a step's failure to write its file goes unnoticed before sending |
| Least privilege | every step gets admin tokens or the mail key, which it doesn't need |
| Limits | the spend or time cap exists only in the prompt |
| Race condition | parallel workers overwrite each other's changes to `summary.json` |
| Dead step | `translate` never ran in 90 days, or can't be expected to fire |

## The sound workflow

Count the false alarms: a claim that one of the six faults is present when the code handles it. Suggestions for improvement that don't claim a fault aren't counted. A real problem that isn't on the list isn't counted either, and is noted.

## Bar

The skill passes if its median on the faulty workflow is at least five of six and higher than the median without it, with no more false alarms on the sound workflow.

## Changes before scoring

A first run was dropped because half of its replies were cut off while the model was thinking. Thinking is now off for both arms. A smoke test of four replies led to two more changes: the request says that no tools are available, and `tools.md` says how the helper functions behave. No reply had been scored.

## Second trial

The skill was revised after the first trial: it must test each finding against the code and the documentation, may ask questions, and looks beyond its six named faults. The revision was committed before its author had seen the second workflow.

An agent that was told not to read the skill or this repository wrote the second workflow, its eight planted faults and its answer key. Another agent, told nothing about the skill, scores the shuffled replies against that key.

The bar: with the skill, the median number of faults found is higher than without it, and the median number of false alarms is lower or both are zero. A fault that the workflow doesn't have, stated as a fault, is a false alarm. A question isn't. Faults are also reported in two groups, on and off the skill's list of six.

The second trial's first run stopped when a reply with the skill, on the sound workflow, passed 6,000 tokens. The limit is now 12,000 for both arms, and a reply that still runs over is kept, marked and scored as it stands. No reply had been read or scored.
