# Plan — Advent of Code 2026, Day 7, Part 1: Lava Flows

```yaml
principle: dependency-graph evaluation with memoized recursion
category: graph search
principle_part2: exact rational linear-system solving by variable elimination
category_part2: constraint solving
```

## Approach

Parse the location instructions into a name → definition map, then evaluate
`SHOVEL` by recursively resolving the locations it depends on, memoizing
results so each location is computed at most once. Each definition is either
a constant point, a point plus an offset from another location, or the
component-wise midpoint of two other locations. Only the reachable subgraph
from `SHOVEL` is ever evaluated, which also handles the "extra unrelated
instructions" the puzzle warns about.

## Input

The input is a text file, one instruction per line, three shapes:

- [puzzle example removed] — absolute coordinates (x and y are plain integers,
  possibly negative).
- [puzzle example removed] — offset: `dx,dy` carry explicit signs, added to the
  coordinates of the referenced location.
- `Z is between A and B` — midpoint: component-wise average of two locations.

Parse into an enum:

```rust
enum Defn { At(i64, i64), Offset(i64, i64, String), Between(String, String) }
```

Names are sequences of capital letters (e.g. `SHOVEL`, `RFDDH`). Parsing is
done by splitting the line on spaces; offsets come after `"is"` and before
`" from "`. Lines may have a trailing `\r` (strip). Empty lines are skipped.

## Data structures

- `HashMap<String, Defn>` (rustc-hash `FxHashMap`) mapping location name to
  its definition.
- `HashMap<String, (i64, i64)>` memo table for resolved coordinates.
- Coordinates as `(i64, i64)`.

## Algorithm

`resolve(name)`:

1. If memoized, return the cached coordinates.
2. Look up the definition:
   - `At(x, y)` → `(x, y)`.
   - `Offset(dx, dy, from)` → `resolve(from)` + `(dx, dy)` component-wise.
   - `Between(a, b)` → `((ax+bx)/2, (ay+by)/2)` of the two resolutions.
3. Insert into memo, return.

Start at `resolve("SHOVEL")` and print `x,y`. Work is O(n) in the number of
instructions (811 lines): each location is resolved once, string lookups are
O(1) amortized. A call stack of at most the dependency depth is used; depth
is tiny relative to n.

## Edge cases

- Dependency chains and fan-in (a location referenced by several others) —
  memoization keeps this linear.
- Instructions that are never reachable from `SHOVEL` must not break anything
  (they are simply never evaluated).
- Midpoints are guaranteed exact by the puzzle ("exactly halfway"), so integer
  division is fine; even if odd, truncation would be the defined behavior.
- Offsets use explicit `+`/`-` signs on both components, including `+[puzzle example removed]`.
- Names vary in length (2–6 uppercase letters); `SHOVEL` is the fixed target.

## Tests

1. **Puzzle example** (from puzzle.md): the 8-line example resolves `SHOVEL`
   to `([puzzle example removed], [puzzle example removed])`. Test: feed the example block to the library's solver,
   expect `"[puzzle example removed]"`.
2. **Direct absolute**: single line `SHOVEL is at 1,2` → `(1, 2)`.
3. **Offset chain**: `A is at 10,10`; `B is -3,+5 from A`; `SHOVEL is +1,+1 from B`
   → `(8, 16)`.
4. **Between**: `A is at 0,0`; `B is at 10,20`; `SHOVEL is between A and B`
   → `(5, 10)`.
5. **Unreachable instruction ignored**: an extra line referencing unknown
   names (parseable but never resolved from `SHOVEL`) leaves the answer
   unchanged.

# Part 2

Part 2 asks for the coordinates of the location named `X` (the barrel was
buried "under a giant X"). Naively re-running part 1's forward evaluation
on `X` is impossible: the real input's X-chain references names that **have
[input removed]
`NDDJKJ`, `FCRQDD`, ... are never defined — forward evaluation panics).
The input also defines many names **more than once** (~190 duplicates).

The intended semantics: **every instruction line is an equation** over the
named locations' coordinates. Undefined names get pinned by other equations
[input removed]
`SNQJW` anchored elsewhere, determines `KPW`); duplicated names supply the
extra equations that make this work. Some puzzles need equations solved
[input removed]
[input removed]
two equations (`RD` is never determined) — so single-unknown constraint
propagation insuffices; full linear solving is required.

All equations are affine-linear and the two axes are independent, so this
is a plain rational linear system, solved exactly:

- `N is at x,y` → `[N] = x` (per axis constant).
- `N is dx,dy from M` → `[N] - [M] = dx` (per axis).
- `N is between A and B` → `2·[N] - [A] - [B] = 0`.

### Design

`solve_system(input, target) -> String`:

1. **Parse** all lines into a `Vec<(name, Defn)>` — keeping duplicates
   (part 1's `HashMap` overwrite is not reusable here; `parse` gains a
   vector-returning variant sharing `parse_line`).
2. **Component extraction**: BFS over the bipartite graph (names ↔
   equations that mention them) from `target`, keeping only the connected
   component of instructions relevant to `target`. On the real input X's
   component is 661 of 811 lines; SHOVEL's is 150. Disconnected junk
   (e.g. `G is +[puzzle example removed] from H`) is excluded, so underdetermined unrelated
   names never perturb the solve.
3. **Linearise** the component's equations into sparse rows:
   `FxHashMap<var_idx, Rat>` for coefficients plus two constant
   (`Rat`) columns — one for the x-axis, one for the y-axis — so both
   axes are solved by a single elimination pass. `Rat` is an exact
   rational `{n: i64, d: i64}` kept normalised (d > 0, gcd(|n|,d) = 1),
   with `add/sub/mul/div/neg/is_zero/is_one`.
4. **Variable elimination**: repeatedly pick a row with ≥ 1 coefficient,
   choose a pivot variable, solve the row for it (affine expression in the
   other variables + constants), substitute that expression into every
   other row containing the pivot, remember the pivot's expression, and
   drop the row. A row `0 = c` with `c ≠ 0` is a contradiction (panic —
   shouldn't occur); `0 = 0` rows are dropped.
5. Read `target`'s recorded expression: if it still mentions a variable,
   the system underdetermines it (panic — shouldn't occur for a
   well-posed puzzle); otherwise format each coordinate: bare integer when
   `d == 1`, else `n/d` (the puzzle promises integral coordinates — the
   fraction form is defensive).

Cost: ≤ ~661 rows and ~600 variables; each elimination substitute touches
only rows mentioning the pivot, at most the row count, and rows stay
short in practice — far below a second even debug-built.

`main` prints `solve_system(&input, "X")`. Part 1's `solve` and its tests
are untouched.

### Edge cases

- Names referenced but never defined (`JVCWK`, `KPW`, ...): ordinary
  variables; the system must pin them *as used by the target*, else
  elimination leaves the target non-constant → panic.
- Duplicate definitions: all kept as equations; the generator guarantees
  consistency (cross-checked by the SHOVEL regression below).
- Equations requiring simultaneous solution (shared-`RD` between-pairs,
  3-variable cycles like `X between Y Z`, `Y between X Z`): handled by
  general elimination where propagation would stall.
- Fractional intermediate/free results printed as `n/d`; integral results
  (the real answer) print bare.
- Instructions disconnected from the target are excluded by component BFS.

## Part 2 tests

1. **Backward offset**: `C is +1,+1 from X`, `C is at 4,6` → `"3,5"`.
2. **Reverse midpoint**: `X is between A and B`, `X is +1,+1 from C`,
   `C is at 3,5`, `A is at 0,0` → `"4,6"` (internally `B = (8,12)`).
3. **Simultaneous between-pair** (the real input's NVFK/RD motif,
   unsolvable by single-unknown propagation):
   `X is between RD and JV`, `X is between RD and PP`, `PP is at 9,19`,
   `JV is at 9,19`, `RD is +1,+1 from Q`, `Q is at 0,0` → `"5,10"`.
4. **Three-variable cycle** (coefficients beyond ±1,2):
   `X is between Y and Z`, `Y is between X and Z`, `Z is at 6,6`
   → `"6,6"`.
5. **Fractional output contract**: `X is between A and B`, `A is at 0,0`,
   `B is at 3,7` → `"3/2,7/2"`.
6. **System engine reproduces the part-1 example**: the 8-line puzzle
   example; `solve_system(input, "SHOVEL")` → `"[puzzle example removed]"`.
7. **Real-input motif end-to-end**: a crafted system combining backward
   offsets, double-definition sharing (`SN`/`SCD` vs `KPW`), shared-anchor
   between-pairs, plus one disconnected junk line (`G is +[puzzle example removed] from H`):
[input removed]
[input removed]
   `SN is -58,-147 from KPW`, `SN is at 100,200`,
   `QK is between ND and FC`, `QK is at 300,400`,
   `NV is between RD and JV`, `NV is between RD and PP`,
   `PP is at 8,18`, `G is +[puzzle example removed] from H`
   → `KPW = (158,347)`, `SCD = (100,200)`, `TFD = (300,400)`,
   `QP = (200,300)`, `JV = PP = (8,18)`, `X = (104,159)` → `"104,159"`.
8. **Real-input regressions** (input copied to `day07/input.txt`, read via
   `include_str!`): `solve_system(REAL, "SHOVEL")` == `"[answer]"`
   (part 1's answer — cross-validates the new engine against the
   established result) and `solve_system(REAL, "X")` == the value the
   binary prints, baked in after the first release run.

# Self-test

- `cargo test --offline`: 5/5 tests pass in `common` (puzzle example +
  component tests), after first seeing all 5 fail against a `todo!()` stub
  (red-then-green).
- `cargo run --release --offline` in `day07/` on the real `input.txt`
  (811 lines): prints `[answer]` as its only line of output; the
  end-to-end invocation including cargo overhead took ~0.4s wall time.
- Departure from plan: none. The design was implemented as written; the
  only change was cosmetic (a placeholder `main.rs` was created early so the
  workspace would build for the red phase).

## Part 2 self-test

- Red phase: 9 new `system_*` tests (including both real-input regressions)
  failed against a `todo!()` stub / `PLACEHOLDER` expectation; the 5 part-1
  tests stayed green.
- Green phase: implementing the elimination solver first exposed a sign
  slip the tests caught — rows are equations (pivot constant must be
  *subtracted* from the right-hand side) while solved expressions are
  assignments (pivot constant is *added*); fixed, then 13/14 passed with
  only the intentional placeholder failing. Baking in the observed value
  made `cargo test --offline` (debug and `--release`) 14/14 in < 0.1s.
- Cross-validation: with no shared code, the constraint solver reproduces
  part 1's established answer (`solve_system(REAL, "SHOVEL")` ==
  `"[answer]"`); the engine also asserts global consistency (no
  contradictory rows) over X's 661-instruction component.
- `cargo run --release --offline` in `day07/` on the real `input.txt`:
  the raw binary prints exactly `[answer]\n` (verified via `od -c`),
  exit code 0, ~0.03s wall time including cargo overhead.
- Departures from the plan: the Part 2 section above replaced an initial
  naive design ("same evaluation, target `X`"), which probing of the real
  input proved impossible — X's forward chain references undefined names
  (`JVCWK`, `KPW`, ...) and names are multiply defined, so the puzzle is a
  linear constraint system; the plan was rewritten before the red phase of
  the final design. Implementation then matched the rewritten plan; the
  only in-build change was the sign fix described above (the plan now
  says equations-vs-assignments explicitly). Temporary scaffolding (a
  `solve_target` wrapper and three naive tests) was removed during the
  redesign; `parse` was refactored to share the new duplicate-preserving
  `parse_all` with unchanged part-1 ordering semantics.
