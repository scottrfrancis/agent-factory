# Recipe, part 3: the review

Review the build in `/work` against `PLAN.md`, `TESTS.md` and the build rules below. Change no file except `REVIEW.md`: the factory keeps `REVIEW.md` from your session and puts every other file back as you found it.

Run `cargo test` and `cargo run --release` in `/work`, then check:

- The workspace builds offline and the whole `cargo test` passes.
- Every test `TESTS.md` lists exists and exercises the code it names, and for each example the binary can run, a test runs the binary on the example's input and compares its trimmed output with the expected answer.
- The binary reads `input.txt` from its working directory and prints the answer alone, with no label, punctuation or Markdown around it. When it cannot find the answer, it prints nothing and exits with a non-zero status.
- The code follows the approach, data structures and algorithm in `PLAN.md`, or the `Self-test` section of `PLAN.md` names each departure and its reason.
- The algorithm's cost fits the input's size as `PLAN.md` states it, and the edge cases `PLAN.md` lists are handled.

Write `REVIEW.md` at the workspace root. Its first line is exactly `verdict: pass` or `verdict: changes`.

- After `verdict: changes`, list each finding: the file and function, what is wrong, and what the builder should change. List only findings that bear on whether the binary prints the right answer or meets the rules above, and leave style alone.
- After `verdict: pass`, one line saying what you ran and checked is enough.

Put no answer, no example and no line of the input in `REVIEW.md`.
