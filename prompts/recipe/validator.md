# Validator recipe

- Read `/puzzle/puzzle.md`.
- Copy the part's examples into the acceptance suite in `suite/` in this workspace: each example whose text states the answer to the part's question, with its input and that answer.
- Write one pair of files per example: `NN.input` holding the example's input and `NN.expected` holding exactly the answer the text states, numbered `01`, `02` and on.
- Add nothing else: no case of your own, and no answer you work out yourself. The examples are the only source of truth outside the solvers.
- Leave out an example that uses a different parameter from the real puzzle, such as a smaller grid or fewer steps, and any value the text shows as an intermediate step. When no example is left, leave `suite/` empty.
- Write no solution code and no other files.
