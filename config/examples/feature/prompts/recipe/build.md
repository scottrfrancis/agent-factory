# Recipe: the build

Build the change `SPEC.md` describes, until the tests `ACCEPTANCE.md` lists pass.

- The acceptance tests are the contract. Change, delete or rename no test file `ACCEPTANCE.md` lists, and no test file that existed before you started: a build that does is rejected.
- Build test-first for anything the acceptance tests do not reach: a failing test, then the least code that passes it.
- Run the whole test suite, not only the new tests, and leave it passing.
- Stay inside `/work`, and follow the project's rules in its `CLAUDE.md` or `AGENTS.md`.
- Write `BUILD.md`: what changed, what ran and its result, and anything `SPEC.md` should say that it does not.
- Stop when the whole suite passes.
