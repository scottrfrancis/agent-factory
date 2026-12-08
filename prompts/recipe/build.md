# Recipe, part 2: the build

Build the solution `PLAN.md` describes.

- Work in a cargo workspace in `/work`, with a shared library in its `common` crate and exactly one binary. The binary reads `input.txt` from its working directory and prints the answer and nothing else.
- Build test-first, red then green: for each test in `TESTS.md`, write it, run `cargo test` and see it fail, then write the code that makes it pass.
- When an example uses a different parameter from the real puzzle, test it through the function that takes the parameter, and have the binary use the real puzzle's value.
- Test what the binary prints, not only what your functions return: for each example the binary can run, a test runs it on the example's input and compares its output, trimmed, with the expected answer. The binary prints the answer alone: no label, no punctuation and no Markdown around it.
- If you cannot find the answer, print nothing and exit with a non-zero status. Never print a guess, a placeholder or another part's answer.
- Use the pinned toolchain offline and only the vendored crates, `itertools`, `regex` and `rustc-hash`. Stay inside the workspace.
- Self-test: run the whole `cargo test`, run `cargo run --release` on the input, and check that it prints the answer alone. Write what ran and what it printed in `SELFTEST.md`. Add a `Self-test` section to `PLAN.md` with the number of tests, how long the run took and where the build departed from the plan, and leave the answer out of it.
- Stop when the self-test passes.
