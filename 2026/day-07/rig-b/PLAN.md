---
principle: dependency-driven propagation (topological evaluation of a definition graph)
category: graph search
principle_part2: Gauss-Jordan elimination of a sparse integer linear system
category_part2: constraint solving
---

# Day 7: Lava Flows — Part 1

## Approach

Each instruction defines one location (the *target*) from zero, one or two
other locations (its *dependencies*): `is at` has none, `is … from X` has one,
`is between X and Y` has two. Together they form a directed dependency graph
that may contain unrelated junk: names defined more than once, references to
names that are never defined, and cycles (the example's `G is +[puzzle example removed] from H`,
where `H` is never defined). Rather than recursing from `SHOVEL`, which gets
awkward with cycles and multiple definitions, we propagate forward the way
Kahn's topological sort does. Each rule counts how many of its dependencies
are still unknown. Every `is at` rule seeds a worklist. Whenever a name
becomes known, every rule that depends on it gets its count decremented, and a
rule that reaches zero evaluates its target. When the worklist is empty,
`SHOVEL` is either known or unreachable. Coordinates are exact integers.
Instructions only work forwards (we never solve `Y is d from X` for `X`),
which is all the puzzle describes. A check of the real input showed forward
propagation reaches `SHOVEL`.

## Input

- Text lines, trimmed, blank lines skipped. Each line is parsed by hand
  (`split_whitespace`) into
  `enum Instr { At(Point), Offset { delta: Point, from: String }, Between(String, String) }`
  paired with its target name: `struct Rule { target: String, instr: Instr }`.
- `Point { x: i64, y: i64 }`. Coordinates parse with `i64::from_str`, which
  accepts a leading `+` or `-`. So `+[puzzle example removed]` becomes `(0,0)`, and an `is at`
  with negative numbers would also work.
- Line forms (word positions after splitting on whitespace):
  - `NAME is at X,Y` → 4 words, word[2] == "at".
  - `NAME is DX,DY from OTHER` → 5 words, word[3] == "from".
  - `NAME is between A and B` → 6 words, word[2] == "between", word[4] == "and".
  - Anything else is a parse error (`Result<_, String>`).
- `parse(input: &str) -> Result<Vec<Rule>, String>`.

## Data structures

- Name interning: `FxHashMap<String, usize>` mapping each distinct name to a
  dense id (input: about 915 names).
- Rules after interning: `struct IRule { target: usize, kind: IKind }` with
  `IKind::{At(Point), Offset(Point, usize), Between(usize, usize)}`.
- `pos: Vec<Option<Point>>` indexed by id.
- `dependents: Vec<Vec<usize>>`: for each name id, the indices of the rules
  that read it. If a rule reads the same name twice (`Z is between X and X`),
  that rule is listed twice, so the counts stay consistent.
- `missing: Vec<u8>`: unknown-dependency count per rule.
- `queue: VecDeque<usize>`: rules ready to evaluate.

## Algorithm

1. Parse, then intern names and build `dependents` and `missing`.
2. Push every rule with `missing == 0` (the `is at` rules) onto the queue.
3. Pop rule `r`, then evaluate its target value:
   - `At(p)` → `p`;
   - `Offset(d, a)` → `pos[a] + d`;
   - `Between(a, b)` → `((ax+bx)/2, (ay+by)/2)`. If either sum is odd, the
     midpoint is not a lattice point and we return `Err`; the real input never
     has an odd sum.
4. If `pos[target]` is already set: equal value → nothing to do (a redundant
   duplicate definition); different value → `Err("conflicting definitions")`.
   Otherwise set it, and for each rule in `dependents[target]` decrement
   `missing`; at zero, push the rule.
5. When the queue is empty, return `pos[SHOVEL]` or `Err("SHOVEL unresolved")`.
6. Format the answer as `"x,y"`.

Cost: every rule is queued at most once and every dependency edge is
decremented once, so it is O(rules + names) ≈ O(800), plus hashing during
interning. That runs in microseconds.

API in `common`:
- `parse(input) -> Result<Vec<Rule>, String>`
- `resolve(rules: &[Rule]) -> Result<FxHashMap<String, Point>, String>`: all
  reachable names.
- `locate(input, name) -> Result<Point, String>`
- `solve(input) -> Result<String, String>`: `locate(input, "SHOVEL")`
  formatted as `x,y`.

## Edge cases

- Instructions in any order: a rule can refer to a name defined further down
  (the example's `C` uses `D`).
- Names defined more than once (196 names in the real input): consistent
  duplicates are fine; inconsistent ones are an error.
- References to undefined names, and cycles: those rules never fire. That is
  harmless unless `SHOVEL` depends on them, in which case we return an error.
- Zero offsets with a signed zero (`+[puzzle example removed]`), and `+` signs on deltas.
- A between with an odd coordinate sum → error, not silent truncation.
- `SHOVEL` defined directly with `is at`, or not defined at all.
- Trailing newline / blank lines.
- Coordinates are about 10^4, so i64 cannot overflow.

## Tests

No example uses a different parameter from the real puzzle, so everything is
tested through `solve` / `locate`.

1. **Puzzle example** (`solve`):
   ```
[puzzle example removed]
   ```
   → `"[puzzle example removed]"`. Also `locate` on the same input: `B` = ([puzzle example removed]),
   `D` = ([puzzle example removed]), `C` = ([puzzle example removed]).
2. **Text's offset/between illustration** (`locate`):
   [puzzle example removed] / [puzzle example removed] / `Z is between X and Y` →
   `Y` = ([puzzle example removed]), `Z` = ([puzzle example removed]).
3. **Parsing**: `parse` of the three line forms gives the expected `Rule`
   values, with `+[puzzle example removed]` → `Point(0,0)`; a malformed line → `Err`.
4. **Consistent duplicate**: `A is at 0,0` / `B is +2,+2 from A` /
   `B is at 2,2` / `SHOVEL is +1,+0 from B` → `"3,2"`.
5. **Conflicting duplicate**: `A is at 0,0` / `B is at 2,2` /
   `B is +4,+4 from A` / `SHOVEL is between A and B` → `Err` whose message
   contains `conflicting`. (The midpoint is even either way, so only the
   conflict check can cause the error.)
6. **Unresolvable**: `SHOVEL is +1,+1 from X` / `X is between SHOVEL and Y` /
   `Y is at 0,0` → `Err` (cycle).
7. **Odd midpoint**: `A is at 0,0` / `B is at 1,2` /
   `SHOVEL is between A and B` → `Err`.
8. **Real input** (binary, via `cargo run --release`): prints exactly one line
   `x,y`.

## Part 2

The question is now the coordinates of the location named `X` (the "giant X";
[input removed]
Forward propagation cannot reach it: `JVCWK` is never defined. Its value is
[input removed]
[input removed]
though `RD` and `NVFK` stay unknown. Solving rules backwards one unknown at a
time (`u = v − d`, `b = 2v − a`) is not enough either. An exploration script
showed that gets 297 names but not `X`, because the step above needs two
equations combined. So part 2 treats the instructions as what they are: a
linear system, solved exactly.

### What changes in the design

- **Model.** Every rule is one linear equation over the unknown positions.
  `x` and `y` share the coefficients and differ only in the right-hand side,
  so one elimination carries a two-component RHS:
  - `T is at c` → `T = c`
  - `T is d from U` → `T − U = d`
  - `T is between A and B` → `2T − A − B = 0`
  Repeated names merge into one term: `between A and A` gives `2T − 2A = 0`,
  and `T is d from T` gives `0 = d`.
- **Determinedness.** A name's value is fixed by the system exactly when its
  unit vector lies in the row space. After Gauss–Jordan elimination (reduced
  row echelon form), that means the name is a pivot and its row has no other
  term left. Every other term in a reduced row is a free variable.
- **Input/parsing:** unchanged (`parse` → `Vec<Rule>`).
- **Data structures** (new, in `common`):
  - `Row { terms: Vec<(usize, i128)>, rhs: [i128; 2] }`, with terms sorted by
    variable id, no zero coefficients, and the content made primitive (gcd of
    all coefficients and RHS divided out; pivot coefficient positive).
  - `rows: Vec<Row>` for the pivot rows, plus `pivot_of: Vec<Option<usize>>`
    mapping a variable id to the row it is pivot of.
  - The same name interning as part 1 (`FxHashMap<&str, usize>`).
  - Arithmetic uses `i128` with checked ops, so an overflow becomes `Err`
    rather than a wrong answer. (In exploration, coefficients never went
    above 4.)
- **Algorithm** (incremental Gauss–Jordan, fraction-free):
  1. Intern the names and turn each rule into a `Row`.
  2. For each new row `r`: for each term whose variable is already a pivot,
     eliminate it with `r ← b·r − a·p` (where `a` and `b` are the variable's
     coefficients in `r` and in the pivot row `p`), then make `r`
     primitive. The pivot rows are fully reduced, so this only brings in free
     variables, and one pass over the pivot variables in `r` is enough.
  3. If `r` has no terms left, then RHS `0` means redundant (a consistent
     duplicate, dropped), and anything else is `Err("inconsistent …")`.
  4. Otherwise pick a pivot variable in `r` (the term with the smallest
     |coefficient|, with ties going to the lowest id, to limit growth), and
     eliminate it from every existing pivot row that contains it, which keeps
     the form reduced. Then store `r`.
  5. To query name `n`: the row `pivot_of[n]` must exist with exactly one term
     `c·n = (bx, by)`. Then `c` must divide both `bx` and `by` (otherwise
     `Err`, not a lattice point), and the value is `(bx/c, by/c)`. Any other
     case is `Err("… not determined")`.
  Cost: up to 811 rows over 915 variables. Each new pivot scans the at most
  811 existing rows, and rows stay short because the graph is sparse, so this
  is well under 10^6 term operations, a few milliseconds at most.
- **API added to `common`:**
  - `build_system(rules: &[Rule]) -> Result<System, String>`, where `System`
    holds `ids`, `rows` and `pivot_of` and has
    `System::value(&self, name) -> Result<Point, String>`
  - `locate_exact(input, name) -> Result<Point, String>`
  - `solve_part2(input) -> Result<String, String>`: `locate_exact(input, "X")`
    formatted `x,y`.
  The binary calls `solve_part2`. Part 1's `solve` and its tests stay.

### Edge cases (new)

- Names that are determined but not lattice points. The real input has two,
  `KPVBJN` and `PPG`, both half-integers that `X` does not depend on. These
  must not cause an error unless they are the name asked for. (Part 1's
  eager odd-midpoint error is therefore *not* reused here.)
- Underdetermined names (such as `RD`, or anything in the unconnected junk)
  give `Err` only if asked for.
- Inconsistent instructions anywhere give `Err` (none in the real input;
  the exploration found the system consistent, with rank 811 = number of
  rules).
- Self-references: `T is +0,+0 from T` is an empty row and redundant, while
  `T is +1,+0 from T` is inconsistent.
- `X` defined directly, or not defined at all.

### Tests (part 2)

The puzzle gives no part 2 example, so the tests are the part 1 example run
through the new solver, plus small systems written by hand. All of them use
the real parameter (the name), through `locate_exact` / `solve_part2`.

9. **Part 1 example through the linear solver** (`locate_exact`): `SHOVEL` =
   ([puzzle example removed]), `B` = ([puzzle example removed]), `D` = ([puzzle example removed]), `C` =
   ([puzzle example removed]); `G` → `Err` (it depends on the undefined `H`).
10. **Backward offset**: `A is +3,+4 from X` / `A is at 10,10` →
    `solve_part2` = `"7,6"`.
11. **Backward between**: `M is between A and X` / `M is at 5,5` /
    `A is at 0,0` → `"10,10"`.
12. **Shared endpoint (the real input's pattern)**:
    `N is between R and P` / `N is between R and J` / `P is at 4,6` /
    `X is between Q and J` / `Q is at 0,2` → `"2,4"`; `J` = (4,6);
    `R` and `N` → `Err` (not determined).
13. **Undetermined X**: `X is between A and B` / `A is at 0,0` → `Err`.
14. **Inconsistent**: `A is at 0,0` / `B is at 2,2` / `B is +4,+4 from A` /
    `X is at 1,1` → `Err` containing `inconsistent`.
15. **Unrelated non-lattice name is harmless**: `A is at 0,0` /
    `B is at 1,1` / `C is between A and B` / `X is +1,+1 from A` → `"1,1"`,
    while `locate_exact(.., "C")` → `Err`.
16. **Non-lattice X**: `A is at 0,0` / `B is at 1,2` / `X is between A and B`
    → `Err`.
17. **Self-references**: `X is at 3,3` / `X is +0,+0 from X` → `"3,3"`;
    `X is at 3,3` / `X is +1,+0 from X` → `Err`.
18. **Real input** (binary): prints exactly one line `x,y`, the answer for
    `X`. As a cross-check, `SHOVEL` from the linear solver must equal part
    1's `[answer]`.

## Self-test

Layout: workspace `/work` with members `common` (library; all logic and
tests in `common/src/lib.rs`, depends on `rustc-hash` only) and `day07` (the
only binary; reads `./input.txt` and prints `common::solve`). Errors go to
stderr with a non-zero exit.

What ran:
- `cargo test`: 8 passed, 0 failed (example ×2, text illustration, parsing,
  consistent duplicate, conflicting duplicate, cycle, odd midpoint).
- `cargo run --release` in `/work` with `input.txt` copied from the puzzle:
  stdout is exactly `[answer]\n`, stderr is empty, exit code 0. Wall time
  is 0.023 s through `cargo run` with the build already done, and about
  0.001 s for `target/release/day07` on its own.
- Cross-check: a throwaway Node script (in `/tmp`, not part of the build)
  using naive repeated sweeps gives the same `[answer]`. It resolves 233 of
  915 names, with no conflicting duplicates and no odd midpoints.

Where the build departed from the plan:
- Red/green: test 1 (example) was written first and failed against stubs,
  then the whole propagation went in at once. So tests 2–7 passed as soon as
  they were written instead of going red first. To check they can fail, each
  guarded behaviour was mutated by hand (parity check removed, unresolved
  names defaulting to (0,0), duplicates rejected, conflict check removed). The
  matching test then failed.
- That mutation run caught a weak test 5. With the original data
  (`B at 1,1` / `B +5,+5 from A`) it still errored without the conflict
  check, because the midpoint was odd. It was changed to the even-midpoint
  version above and now asserts the error text.
- `clippy` is not installed in the pinned toolchain, so no lint pass ran;
  `cargo build` and `cargo test` produce no warnings.

### Part 2 self-test

What ran:
- `cargo test`: 17 passed, 0 failed. That is the 8 part 1 tests plus tests
  9–17 above. The binary-only check (18) is covered below.
- Red/green: tests 9–17 were written first against stub `locate_exact`
  (returning `Err("unimplemented")`). `cargo test` showed 9 failed and 8
  passed. Then the elimination went in and all 17 passed.
- Mutation check: four guards were disabled one at a time (single-term
  determinedness check, lattice check, inconsistency check, back-elimination
  into earlier pivot rows). Each one turned exactly two part 2 tests red.
  The code was restored afterwards.
- `cargo run --release` in `/work` with `input.txt` copied from
  `/puzzle/input.txt`: stdout is exactly `[answer]\n`, the only stderr is
  cargo's own status lines, and the exit code is 0. That takes 0.049 s wall
  through `cargo run` with the build already done, and about 0.004 s for
  `target/release/day07` on its own.
- Cross-checks: temporarily pointing the binary at
  `locate_exact(input, "SHOVEL")` printed `[answer]`, which matches
  part 1. The `X` value matches the throwaway Node BigInt Gauss–Jordan script
  from exploration (`/tmp`, not part of the build). `cargo build` and
  `cargo test` give no warnings.

Where the build departed from the plan:
- `build_system` interns names through a nested `fn intern(&mut ids, …)`
  instead of a closure, because a closure borrowing `ids` clashed with
  resizing `pivot_of` to `ids.len()`. There is no behavioural change.
- Test 18's SHOVEL cross-check was a temporary edit to `main.rs`, not a
  permanent test, so the test suite does not depend on `input.txt`.
- The binary now prints only part 2's answer (`solve_part2`). Part 1 stays
  reachable as `common::solve` and is still tested.
