# Recipe: the specification

Read the feature request at `/puzzle/request.md` and the repository in `/work`. Write `SPEC.md` at the workspace root: the change, stated so that someone who has not read the request could write its acceptance tests from `SPEC.md` alone. Change no other file.

`SPEC.md` opens with the line `status: draft`. A person reads it and changes that line to `status: approved` before any test or code is written from it.

Then these sections:

- `Behaviour`: what changes, as behaviour someone can observe: inputs, outputs, files, exit codes and messages.
- `Interfaces`: the functions, commands, configuration keys or file formats the change adds or alters, by name.
- `Out of scope`: what the change leaves as it is.
- `Acceptance`: the cases that show the change works, one per line, each with its setup, its action and the result expected. Include the failure cases the request implies.
- `Open questions`: anything the request leaves undecided, for the person who approves the spec.
