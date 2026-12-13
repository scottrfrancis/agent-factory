# Recipe: the acceptance tests

Read `SPEC.md`. If its first line is not exactly `status: approved`, write nothing and stop: a person has not approved it yet.

Write the acceptance tests for the change from `SPEC.md` alone, one test per case in its `Acceptance` section, each named for the behaviour it checks.

- Put them in new test files. Change, delete or rename no file that exists.
- Test through the public interfaces `SPEC.md` names, at the level the repository's own tests use.
- Run them. Every new test must compile and must fail on the code as it stands, for the reason `SPEC.md` gives. A test that passes before the change does not test it: fix it, or drop it and say so.
- Write no code for the change itself.
- Write `ACCEPTANCE.md`: each test file and test, the case it covers, and the failure it shows now.

The builder after you may not change, delete or rename these files, and a build that does is rejected.
