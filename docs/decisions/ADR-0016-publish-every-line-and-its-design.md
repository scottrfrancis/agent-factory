# ADR-0016: Publish every line's code, its design files and the run records

- **Status:** Accepted
- **Date:** 2026-12-07
- **Deciders:** Scott Francis
- **Related ADRs:** ADR-0008 (extends), ADR-0014 (related)

## Context

ADR-0008 puts each passing solution's `src/` and a scoreboard without answers in the public repo, and keeps everything else in the private data repo. Scott wants to share and blog the comparison the factory exists to make: how the lines' designs and outputs vary against the time and cost each line spent (2026-12-07). For that, readers need every line's code, the wrong and failed solutions included, each line's design, and the measures behind the scoreboard.

The data repo holds these, mixed with what must stay private. A scan of days 1 to 7 on hasami found:

- each line's `PLAN.md` naming the accepted answers, 10 to 14 times a day;
- `PLAN.md` copying the puzzle's example blocks on most days, and quoting input lines on days 5 and 7;
- the explainer's `DECISION.md` and the book chapter naming the answers;
- `TRANSCRIPT.md` quoting the puzzle text throughout;
- the run records holding the answer only in their `answer` field.

The agent streams are 735 MB for seven days and quote the puzzle, the input and the answers.

## Decision

We will publish, for each day once it is over, every line's `src/`, the design files `PLAN.md`, `DECISION.md` and `README.md` from each line's crate, the explainer's book chapter, and every run record of the day without its `answer` field. Line G is included (Scott, 2026-12-07: "each lines code and Design files"). Markdown is redacted before it is published: answers, example lines, input lines and runs of puzzle text become markers. A line whose code would leak is withheld and named on the scoreboard. `TRANSCRIPT.md` and the agent streams stay private (Scott, 2026-12-07: "okay to skip streams"). The inputs, the answers, the puzzle text and its examples stay private, as ADR-0008 decided.

## Consequences

- **Positive:** readers can set each line's design and code beside its wall time, tokens and cost, for the right and the wrong solutions alike, and the blog can link to them.
- **Negative:** redaction leaves markers in the design files, so a plan that walked through an example reads with gaps. The filter catches copied text. A paraphrase of the puzzle, or a one-line example, can pass it, so each publish PR also gets the independent leak scan before it merges, and Scott reviews the first one. Readers cannot see how a line worked, turn by turn, without the transcripts.
- **Neutral:** days 1 to 7, already published under ADR-0008, are published again on new branches, and the nightly job publishes the wider set from day 8. Line G's code and design files are public from here on.

## Alternatives considered

- Publish the transcripts and streams too, compressed and redacted: Scott judged them of little value against the work and size.
- Fail the whole day on any match, as the code filter does: every day so far would fail, since the plans name the answers.
- Publish the records only: shows cost without the designs it bought.
