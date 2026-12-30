---
name: graph-review
description: Review an agent workflow that runs unattended or repeatedly, and decide which steps to declare in code and which to leave to the agent. Use when someone asks to review, harden or simplify an agent pipeline, multi-agent system, agent graph or scheduled agent job, or asks whether they need a graph.
license: MIT
compatibility: The bundled checker needs Python 3.9 or later.
---

# Review an agent workflow

Read the workflow's code, configuration, prompts and any run history before you judge it. A prompt asks the model to do something. Only code outside the model makes it happen. Treat a rule that exists only in a prompt as a rule that some runs will break.

## 1. Sort the steps

If a person is still working the problem out with the agent, say that no graph is needed yet and stop.

Otherwise ask of each step: would the owner accept a run in which the model skipped it?

- Yes: leave it to the agent. How to split the work, what to read, whether to use subagents and when to backtrack usually belong here.
- No: declare it in code the agent can't edit. The check that accepts the result, approvals before anything that can't be undone, limits and the files a run must leave usually belong here.

## 2. Look for these faults

Check every item against the code. Report one only when you can quote the line that shows it, or name the place where the missing check should be.

1. **Idempotency.** Follow each action that reaches the outside world: a payment, message, post, ticket or deploy. What happens if the step is retried, or the job runs twice? The key should come from the job, because a run ID changes on every rerun.
2. **Postconditions.** After each step, does code check that the step did its work, by its files, its results or its model usage? Look for a missing or empty output that passes as success.
3. **Least privilege.** List the credentials and tools each step holds, and what it uses. Report the difference.
4. **Limits.** Find where code caps spend, time, retries and parallel work. A cap written in a prompt is missing.
5. **Race conditions.** Find state that two workers or two runs can write. Look for one writer, a lock or a merge step.
6. **Dead steps.** Compare the declared steps and routes with the run history. Ask about any that never fire. Leave error handlers alone.

If an item is handled properly, say so in one line. A sound workflow should get a short review.

## 3. Report

Give, in this order:

1. The verdict in one or two sentences.
2. A two-column table: leave to the agent, declare in code.
3. The faults, worst first. For each: the classical name, the evidence, what goes wrong in practice, and the smallest fix. Link the source from `references/sources.md`.
4. The items you checked and found sound.

Prefer removing a step to adding one. Don't recommend a framework unless runs have to pause and resume.

## 4. Offer the checker

If steps must happen on every run, offer to declare them in a graph file and check each run's log with `scripts/check_run.py`. Run it with `--help` for usage. The runner or CI has to call it, because a check that the agent runs is one the agent can skip.
