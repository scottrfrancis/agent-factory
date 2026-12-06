# Recipe, part 1: the plan

Read the puzzle at `/puzzle/puzzle.md`. Write `PLAN.md` at the workspace root before any code: a design complete enough that another engineer, given only the puzzle and `PLAN.md`, could build the solution from it.

`PLAN.md` opens with YAML front matter:

- `principle`: the core computer-science, algorithm or mathematical idea the puzzle turns on, named in a few words, for example `bottom-k selection`;
- `category`: one of `parsing`, `simulation`, `grid`, `graph search`, `shortest path`, `dynamic programming`, `combinatorics`, `number theory`, `geometry`, `sorting and selection`, `data structures`, `string processing`, `bit manipulation`, `cycle detection`, `constraint solving` or `other`.

Then these sections:

- `Approach`: the design in a paragraph.
- `Input`: how the input is parsed, and into which types.
- `Data structures`: what holds the data while the solution runs.
- `Algorithm`: the steps, and their cost at the input's size.
- `Edge cases`: the cases the text implies.
- `Tests`: the tests to write, the puzzle's examples first, each with its input and expected answer. When an example uses a different parameter from the real puzzle, such as a smaller grid or fewer steps, name the function that takes the parameter.

For part 2, add `principle_part2` and `category_part2` to the front matter, and a `Part 2` section on what changes in the design.
