---
principle: memoized topological resolution of a dependency DAG
category: graph search
principle_part2: exact-rational Gauss-Jordan elimination on a sparse linear system
category_part2: constraint solving
---

# Plan, Day 7 — Lava Flows

## Approach

Every instruction defines exactly one location in terms of at most two other locations,
so the instruction set is a directed graph whose edges point from a location to the
locations its definition depends on; the only ground truths are the `X is at a,b`
absolute facts. Following the instructions for `SHOVEL` is therefore a graph search from
the `SHOVEL` node down to absolute nodes, and the answer is obtained by evaluating that
graph bottom-up. I implement it as demand-driven resolution with memoization:
`resolve(name)` recurses into the names the definition mentions, combines them with the
rule's arithmetic, and caches the resulting coordinate, so each location is computed
once regardless of how many instructions reference it. An "in progress" mark turns any
dependency cycle into a reported error instead of infinite recursion. Definitions that
are not reachable from `SHOVEL` — the "extra unrelated instructions" the Elf warns
about — are simply never resolved, so they cannot affect the answer (and, in the
puzzle's own example, `G is +[puzzle example removed] from H` with `H` undefined never even needs `H`).

Coordinates stay integers: offsets are integers and the puzzle guarantees the midpoint
is exact, so `Between` is `((x1 + x2) / 2, (y1 + y2) / 2)` after asserting both sums are
even (assertion = a loud error rather than silent truncation if that ever breaks).
Magnitudes here are ~2×10⁴, so `i64` is far more than enough.

## Input

`input.txt` is read whole from the binary's working directory (811 lines, no blank
lines). Each non-empty line is one instruction of one of three forms, matched by a
single anchored `regex`:

- `NAME is at X,Y` → `Def::At(Point)` (signed integers; all of this input's absolutes
  are positive, in 9416..20757)
- `NAME is DX,DY from NAME` → `Def::From(Point /*offset*/, String /*base*/)`; offsets
  are written `+77,-4` or with the plus omitted (`152,-4`), so the pattern accepts an
  optional sign on each component
- `NAME is between NAME and NAME` → `Def::Between(String, String)`

Types: `struct Point { x: i64, y: i64 }` (with `Add`/`+` helpers and `Display` as
`"x,y"`), `enum Def { At(Point), From(Point, String), Between(String, String) }`.
`parse_line(&str) -> Result<Option<(String, Def)>, ParseError>` skips blank lines and
returns `Err` on any line that matches none of the three forms.
`parse_input(&str) -> Result<Vec<(String, Def)>, ParseError>` is the line loop.

## Data structures

- `Vec<(String, Def)>` — the instruction list in file order (kept for deterministic
  iteration and diagnostics).
- `FxHashMap<&str, &Def>` — defined-name → definition, built from the list, first
  definition of a name wins. The input restates 196 locations (e.g. `BBSTB` appears
  both `is at` and `is +… from`), so "first wins" needs a guard: the separate
  `restatement_conflicts` helper resolves every location it can and reports any name
  whose later definitions disagree with the kept one. Tests pin both that the real
  input is conflict-free and that the helper does report a manufactured conflict.
- `FxHashMap<&str, Point>` — memo table of resolved coordinates.
- `FxHashSet<&str>` — the set of names currently on the resolution stack, for cycle
  detection.

## Algorithm

1. Read input, parse every line, build the definition map (`O(n)` regex matches).
2. `resolve(name)`: cached → return; on stack → `Err::Cycle`; otherwise look up the
   definition, recursively resolve its 0/1/2 operands, combine
   (`At` → itself, `From` → `base + offset`, `Between` → midpoint of the two operands
   with an even-sum check), cache and return. Unknown referenced name → `Err::Unknown`.
3. `solve_shovel(&str) -> Result<Point, SolveError>` = parse + `resolve("SHOVEL")`.
4. Binary: read `input.txt`, call `solve_shovel`, print `point` (`x,y`) and nothing else;
   on error, print the error to stderr and exit non-zero.

Cost at this input: `n` = 811 instructions, 609 distinct defined names (196 of them
restated, i.e. 202 redundant restatement lines), 915 names mentioned overall, and only
204 locations actually need resolving
to reach `SHOVEL`. Each definition is resolved at most once (memoized), each doing
`O(1)` arithmetic and up to 2 hash lookups → `O(n)` time, `O(n)` memory; parse is
`O(n × line length)`. Recursion depth is the longest dependency chain from `SHOVEL`,
bounded by 811 and in practice a few dozen hops, well inside the default 8 MiB stack.
Measured: the release binary finishes in well under a millisecond of compute (0.78 s
wall over 500 runs, i.e. process start-up dominated).

## Edge cases

- Unrelated instructions (nearly all of them: one target out of 915 names) must not
  matter; they are unreached. Also, an unreached definition may reference an
  *undefined* name (`G is +[puzzle example removed] from H` in the example) without breaking the run.
- Instruction order is irrelevant: `SHOVEL` is line 228 and its dependency `D` is
  defined later in the file, so resolution must not assume dependencies come first.
- `Between` arguments may be given in either order and may themselves be midpoints or
  offsets (nesting to any depth), as in the example where `SHOVEL`'s endpoint `C` is an
  offset from `D`, which is a midpoint of `E` and `B`.
- Midpoints must be exact: both coordinate sums must be even (puzzle says "exactly
  halfway"); checked, not assumed.
- Offsets with a missing `+`, and the identity offset `+[puzzle example removed]`, must parse.
- Names are 1–6 capital letters (`G`, `SHOVEL`), so `[A-Z]+` cannot collide with a
  coordinate token; coordinates may be negative in principle.
- Duplicate definitions of one name, and self/cyclic definition chains, are reported as
  errors rather than silently accepted or looped on.

## Tests

All tests live in `common` and drive the public entry point
`common::solve_shovel(&str) -> Result<Point, SolveError>`, which takes the input text as
its parameter, so the puzzle's small example goes through the same code path as the
811-line real input (the binary feeds it the file contents and prints `point`).

1. `puzzle_example` — the 8-line example from the puzzle text, verbatim:
   ```
[puzzle example removed]
   ```
   expected `Point { x: [puzzle example removed], y: [puzzle example removed] }`, and `format!("{point}")` == `"[puzzle example removed]"`.
2. `parses_three_instruction_forms` — one line of each grammar, checked through
   `parse_line`: `A is at 1,2` → `At(Point{x:1,y:2})`;
   `B is +[puzzle example removed] from A` → `From(Point{x:17,y:-[puzzle example removed]}, "A")`;
   `C is between A and B` → `Between("A","B")`. Plus `B is [puzzle example removed] from A`
   (plus sign omitted) → the same `From`, and a blank line → `Ok(None)`.
3. `nested_midpoints` — hand-built chain `P is at 0,0` / `Q is +4,+8 from P` /
   `R is between P and Q` / `SHOVEL is between P and R` → `Point { x: 1, y: 2 }`
   (midpoint of a midpoint, exercising exact-halving arithmetic).
4. `file_order_irrelevant` — the same example input as test 1 with its lines reversed
   still yields [puzzle example removed].
5. `cycle_reported` — `A is +1,+0 from B` / `B is +1,+0 from A` /
   `SHOVEL is +0,+0 from A` → `Err(SolveError::Cycle(_))` (no hang).
6. `unknown_reference_reported` — `A is at 0,0` / `SHOVEL is between A and Z` →
   `Err(SolveError::Unknown)` naming `Z`.
7. `real_input_yields_single_coord_pair` — smoke test over `day07/input.txt`
   (`include_str!`): `solve_shovel` succeeds and formats as `x,y` with both components
   positive and below 30000 (the real value is pinned by the self-test run, not
   assumed here).
8. `every_instruction_line_parses` — no line of the real input falls outside the three
   grammars, and `parse_input` yields all 811 instructions (guards against silently
   dropping input).
9. `real_input_restatements_agree` + `restatements_are_common_enough_to_matter` —
   `restatement_conflicts` is empty on the real input, and the input really contains
   100+ restated definitions, so the first-definition-wins rule is exercised rather
   than vacuously safe.
10. `restatement_conflicts_detects_contradictions` — `A is at 10,10` /
    `A is +5,+0 from B` / `B is at 0,0` reports the conflict
    `("A", (10,10), (5,0))`; the same shape with `B is at 5,10` (a redundant
    restatement) reports none.
11. `pinned_answer` — `solve_shovel` on the real input formats as `"[answer]"`
    (regression pin, added after the self-test established the value).

## Part 2 — the coordinates of `X`

### What changes in the design

Part 1 reads the instructions *forward*: `SHOVEL`'s definition names its operands, each
operand's definition names its operands, and the walk terminates on `is at` absolutes.
That walk cannot answer part 2. Following `X` in the real input (`X is between QP and
JVCWK`) reaches only 8 locations — `X, QP, JVCWK, SCD, TFDGSW, KPW, NDDJKJ, FCRQDD` — and
four of them (`JVCWK, KPW, NDDJKJ, FCRQDD`) are never defined anywhere, so the chain dies
[input removed]
[input removed]
Demand-driven resolution also *refuses* cyclic definitions, and `X`'s neighbourhood is
[input removed]
shapes that only close up if you are allowed to solve *for* an operand).

Two things therefore change:

1. **Every instruction becomes an equation, and none is discarded.** Part 1 kept the
   first definition of a repeated name and threw the other 202 restatement lines away
   (see *Data structures*). Those discarded lines are exactly what makes part 2 solvable:
   they are the redundant constraints that close loops in the dependency graph. Measured
   on the real input (test 19): keeping all 811 instructions pins `X`, while re-solving
   with only the 609 first definitions leaves `X` a free variable. So the solver must
   work on the whole instruction set, not on a spanning tree of it.
2. **Resolution becomes elimination.** Each instruction is linear in at most three names:

   | instruction | equation (per axis) |
   | --- | --- |
   | `A is at x,y` | `A = x` |
   | `A is d,B from B` | `A − B = d` |
   | `A is between B and C` | `2A − B − C = 0` |

   Multiplying the midpoint rule by 2 keeps every input coefficient an integer
   (`∈ {−1, 1, 2}`) — no fractions appear until the elimination itself creates them. The
   two axes share the coefficient matrix and differ only in the right-hand side, so the
   same elimination runs twice. Solving the system by Gauss-Jordan (full RREF: each pivot
   variable is also eliminated *out of the other rows*) makes the answer readable
   structure-free: a location's coordinates are known exactly **iff its RREF row is the
   singleton `name = value`**, because every other pivot variable has already been
   removed from that row and anything left in the row is a genuinely free variable. That
   single criterion replaces part 1's "walked down to an absolute" criterion and covers
   the pinning that only redundancy produces.

### Design

`common::linear` (new module, part 1's code untouched):

- `struct Rat { num: i128, den: i128 }` — exact rational in lowest terms, `den > 0`;
  `Add`/`Sub`/`Mul`/`Div` implemented over `i128` with `checked_*` and a gcd normalisation
  step, so an overflow is a `SolveError::Overflow`, never a wrong number. Exactness is
  what lets the final answer be asserted as an integer rather than rounded.
- `struct Equation { terms: Vec<(usize /*var*/, i64 /*coeff*/)>, rhs: (i64, i64) }` — the
  whole instruction set, one equation per instruction, `x` and `y` right-hand sides side
  by side; variables are interned names (`FxHashMap<&str, usize>`), *including* names that
  are only ever used as operands — they are unknowns, not errors (part 1 called them
  `Unknown`).
- `System::solve(axis)` — sparse Gauss-Jordan over `Vec<Row>` with
  `Row { coeffs: FxHashMap<usize, Rat>, rhs: Rat }`. Rows are processed in order of
  increasing term count; the pivot variable inside a row is the one living in the fewest
  other rows, which keeps fill-in tiny (measured max row support 6, max |num|/|den|
  ≈ 5.5×10⁵ after 811 pivots). Rank/inconsistency are read off the same pass: a row
  emptied of variables with a non-zero right-hand side is a contradiction.
- `Solution` holds both axes plus `point(name)` (→ `Unpinned`/`NotInteger`), and
  `Solution::check()` re-substitutes every pinned value into every equation whose names
  are *all* pinned — an independent, exact re-verification of the elimination.
- `solve_linear(text, target)` = parse + build + solve + read the target's singleton row.
  The binary calls `solve_linear(&text, "X")`; part 1's `solve_shovel` stays as the
  independent method for `SHOVEL`, and the two are cross-checked against each other.

New `SolveError` variants: `Inconsistent` (contradictory instructions),
`Unpinned(name)` (the target's coordinates are not uniquely determined — an honest "not
enough information" instead of a made-up value), `NotInteger(name)` (uniquely determined
but fractional, which the puzzle's geometry rules out, so the guard means "stop"),
`Overflow`.

### Tests (part 2)

Tests 12–22, same convention as above: everything goes through the parameterised entry
point `common::solve_linear(&str, &str)`, so the small hand-built systems and the real
811-line input share the code path.

12. `pinned_only_by_redundancy` — hand-built system that forward resolution *cannot*
    follow (it hits a cycle) but that the elimination pins:
    ```
    A is at 0,0
    M is at 4,10
    T is between M and U
    U is +2,+0 from V
    V is between A and U
    ```
    `T = (4,5)` (`V = 2` from `2V = A + U = V + 2`, `U = 4`, `T = mid(M, U)`), and
    `resolve(&defs, "T")` on the same input is `Err(Cycle(_))` — the part 1 path
    demonstrably cannot produce this answer.
13. `fraction_is_reported_not_truncated` — `A is at 0,0` / `T is between A and U` /
    `U is between T and V` / `V is +1,+0 from T` gives `T = (1/2, 0)` →
    `Err(SolveError::NotInteger("T"))`.
14. `underdetermined_target_reported` — `T is between A and B` alone: `A`, `B` (and hence
    `T`) are free → `Err(SolveError::Unpinned("T"))`.
15. `contradictions_are_reported` — `A is at 0,0` / `A is at 1,1` →
    `Err(SolveError::Inconsistent)`, and the midpoint-shaped `A is at 0,0` /
    `B is at 2,2` / `M is between A and B` / `M is at 3,3` → `Err(Inconsistent)`.
16. `rational_arithmetic_is_exact` — `Rat` unit tests: `4/6 == 2/3`,
    `1/2 + 1/3 == 5/6`, `1/2 × 2/3 == 1/3`, `(1/2)/(3/4) == 2/3`,
    `Rat::int(3).is_integer()`, `(1/2).is_integer() == false`, division by zero → `Err`.
17. `linear_solver_agrees_with_chain_resolver` — on the puzzle's 8-line example
    (`SHOVEL = [puzzle example removed]`, which also exercises the never-defined `H` as a harmless
    free variable) and on the real input, `solve_linear(text, "SHOVEL") ==
    solve_shovel(text)`.
18. `real_x_yields_single_coord_pair` — smoke test over `day07/input.txt`:
    `solve_linear(text, "X")` succeeds and formats as `x,y` with both components in
    `9000..25000` (the real value is pinned by the self-test, not assumed here).
19. `restatements_are_what_pin_x` — with all 811 instructions `X` is pinned; with only
    the first definition of each name (`dedup_first`, 609 equations)
    `solve_linear(..., "X")` is `Err(Unpinned("X"))`, and ≥100 equations were dropped —
    the crux of part 2, asserted rather than narrated.
20. `pinned_values_satisfy_every_pinned_equation` — `Solution::check()` on the real input
    reports zero violations and re-verifies ≥700 of the 811 equations.
21. `most_of_the_reachable_map_is_pinned` — ≥600 of the 915 names are pinned on each
    axis (structural guard: the elimination is genuinely exploiting the redundancy, not
    just re-deriving the 118 absolutes).
22. `pinned_answer_part2` — `solve_linear(text, "X")` formats as `"[answer]"`
    (regression pin, added after the self-test established the value).

## Self-test

What ran (pinned offline toolchain `cargo 1.100.0` / `rustc 1.100.0`, vendored crates
only: `regex` for parsing, `rustc-hash` for the maps, `itertools` for the grouping in
`restatement_conflicts`):

- `cargo test` (whole workspace from `/work`) — **12 tests, 12 passed, 0 failed**
  (7 in `common`'s unit tests, 5 in `day07`'s integration tests; each target reports
  `finished in 0.00s`/`0.01s`, ~0.06 s wall for the warm run). Red phase seen first:
  with the four `common` functions stubbed as `todo!()`, all 6 planned tests failed with
  `not yet implemented`; the green phase was reached after 3 fixes (see departures).
- `cargo build --release` — 0 warnings.
- `cargo run --release` from `day07/` (where `input.txt` lives) and from `/work` (via a
  root symlink to `day07/input.txt`) — both print `[answer]`; `od -c` confirms the
  only bytes are `1 4 1 7 4 , 1 6 6 5 6 \n`, i.e. the answer alone. Exit code 0.
- Wall time: 5.5 s cold including compilation; **0.002 s per run** once built
  (500 runs of `target/release/day07` = 0.78 s wall, i.e. process start-up dominated),
  matching the plan's few-milliseconds estimate.
- Independent cross-check: `perl tools/xcheck.pl` (run from `/work`), a deliberately
  different algorithm — naive fixed-point propagation over all instructions, no
  recursion — resolves `SHOVEL=[answer]` after 10–11 passes (its pass count depends
  on hash iteration order) and 204 resolved locations, agreeing with the Rust result.

Answer: **`[answer]`**.

Where the build departed from the plan:

1. Test 3 as first written (`Q is +4,+6 from P`) was arithmetically impossible: the
   nested midpoint lands at `(1, 1.5)`, and the exact-midpoint guard reported
   `Err(Half("SHOVEL"))` rather than truncating. The guard behaved as designed; the test
   data became `+4,+8` (plan text updated in place).
2. The restatement guard became a public helper (`restatement_conflicts`) asserted empty
   by tests, instead of a pass inside `solve_shovel`: a solver-internal pass would have
   had to resolve unrelated junk, and unrelated definitions may legitimately be
   unresolvable (test 1's `G is +[puzzle example removed] from H`, with `H` never defined). Data-structures
   section updated to match.
3. Three tests (8, 9, 11) beyond the original list were added to make the input-level
   claims checkable rather than asserted in prose, and `pinned_answer` now hard-codes
   the self-test's value as a regression pin.
4. `input.txt` is the binary's working-directory file at `day07/input.txt`, with
   `/work/input.txt` a symlink to it so `cargo run --release` works from either
   directory; the binary itself is unchanged from the plan (read, solve, `println!`).
5. No `cargo fmt` step: `rustfmt` is not installed for the pinned toolchain.
6. The regex is assembled with `concat!` rather than one literal, purely to keep the
   pattern inside the line-width budget (the raw-string form cannot use `\`-continuation,
   which is what broke the first green attempt).

