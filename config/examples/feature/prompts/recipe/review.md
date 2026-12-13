# Recipe: the review

Review the change in `/work` against `SPEC.md` and `ACCEPTANCE.md`. Change no file except `REVIEW.md`: the factory keeps `REVIEW.md` from your session and puts every other file back as you found it.

Run the whole test suite, then check:

- Every case in `SPEC.md`'s `Acceptance` section has a test `ACCEPTANCE.md` lists, and it passes.
- No test file `ACCEPTANCE.md` lists, and none that existed before the build, was changed.
- The code does what `SPEC.md`'s `Behaviour` and `Interfaces` say, and nothing its `Out of scope` section excludes.

Write `REVIEW.md` at the workspace root. Its first line is exactly `verdict: pass` or `verdict: changes`. After `verdict: changes`, list each finding: the file and function, what is wrong, and what the builder should change. After `verdict: pass`, one line saying what you ran and checked is enough.
