---
principle: fixpoint constraint propagation
category: constraint solving
principle_part2: exact Gaussian elimination over a sparse linear system
category_part2: constraint solving
---

# Advent of Code 2026, Day 7: Lava Flows

The sections up to `Tests` describe Part 1. The `Part 2` section describes
what changes for the second half of the puzzle.

## Approach

Every instruction is a linear constraint on the integer coordinates of named
2D locations. Absolute instructions ([puzzle example removed]) pin a location;
offset instructions ([puzzle example removed]) relate two locations by a fixed
vector; midpoint instructions (`Z is between X and Y`) force one location to
be the exact midpoint of two others. The puzzle is therefore a small
constraint-propagation problem: seed the known coordinates from all absolute
instructions, then repeatedly apply the two derivation rules (offset and
midpoint) until a fixpoint is reached. Definitions that mention locations which
are never defined or never resolvable simply stay unresolved and are ignored,
which is exactly how the "extra unrelated instructions" are handled. The
answer is the resolved coordinate of `SHOVEL`.

The propagation must not require the instructions to appear in dependency
order: the real input lists `SHOVEL` before the locations it depends on, and
the worked example lists `SHOVEL` first. A pass-based fixpoint loop handles
forward references naturally.

## Input

The binary reads the whole file `input.txt` (UTF-8) from its working directory
and passes the string to the library. Input is line-oriented; blank lines and
surrounding whitespace are ignored. Every non-empty line is one of exactly
three forms (names are tokens of ASCII capital letters; in this input they are
1 to 6 characters long, e.g. `SHOVEL`):

* `<NAME> is at <x>,<y>` — both numbers are signed 64-bit integers.
* `<NAME> is <dx>,<dy> from <NAME>` — signed offsets, e.g. [puzzle example removed].
* `<NAME> is between <NAME> and <NAME>`.

Parsing is by token, not by fixed column: split each line on `" is "`, then
inspect the remainder for `at `, `between `, or the `<dx>,<dy> from <name>`
shape. Numbers use `i64` (`str::parse`), so negative coordinates and offsets
are handled. Parsed data is returned as:

```rust
pub struct Point { pub x: i64, pub y: i64 }

pub enum Definition {
    At(Point),
    Offset { dx: i64, dy: i64, from: String },
    Midpoint(String, String),
}

pub struct Instruction {
    pub name: String,
    pub definition: Definition,
}

pub fn parse(input: &str) -> Result<Vec<Instruction>, ParseError>;
```

`ParseError` carries the 1-based line number and offending text; a malformed
line is an error rather than silently skipped.

## Data structures

* `Vec<Instruction>` — all instructions, in file order (needed for parsing and
  for repeated passes).
* `HashMap<String, Point>` — the set of currently known locations and their
  coordinates; the fixpoint state.
* `HashMap<String, Vec<&Definition>>` is not required for correctness; a
  linear scan of the instructions per pass is simpler and fast enough at this
  input size. (If larger inputs were expected, an index from referenced name to
  dependent definitions plus a worklist would make propagation `O(n + e)`.)
* Local values: `Point { x: i64, y: i64 }`; names are `String`.

## Algorithm

1. `parse` the input into `Vec<Instruction>`.
2. Seed `known` with every `Definition::At(point)`: the first absolute
   definition for a name wins. (A consistent puzzle gives the same value for
   duplicates; this input contains 196 names with 2–3 definitions.)
3. Fixpoint: repeat passes over all instructions until a complete pass adds
   nothing. For each instruction whose name is not yet known:
   * `Offset { dx, dy, from }` — if `from` is known, the candidate is
     `known[from] + (dx, dy)`.
   * `Midpoint(a, b)` — if both are known, the candidate is
     `((a.x + b.x) / 2, (a.y + b.y) / 2)`, but only if both sums are even;
     otherwise the midpoint is not an integer point and this definition cannot
     resolve the name (another definition might).
   * `At` — already seeded.
   A newly computed value is inserted into `known`; existing values are never
   overwritten.
4. After the fixpoint, return `known.get("SHOVEL")`. If it is absent (name
   missing, or its chain depends on never-defined names), the result is `None`.
5. The binary prints the answer as `x,y` (e.g. [puzzle example removed]) and nothing
   else.

Cost at the real input's size: parsing is `O(L)` for `L = 811` lines. The
fixpoint performs at most one new resolution per pass and therefore at most
`n = 811` passes over at most `n` instructions, i.e. at most about 658,000
candidate evaluations, each `O(1)`; well under a millisecond in release mode.
Memory is `O(n)` for the instructions and the known map.

## Edge cases

* Extra unrelated instructions: definitions whose referenced locations are
  unknown are skipped and retried on later passes; unresolved noise (e.g. the
  many two-definition names such as `FW`) must not affect `SHOVEL`.
* Duplicate definitions: 196 names have more than one definition. Resolution
  keeps the first derived value; all definitions that become evaluable must
  agree (the real input is fully consistent, and the worked example is too).
* Forward references and out-of-order definitions: `SHOVEL` appears before
  its dependencies, so resolution must iterate to a fixpoint rather than
  process lines once.
* Exact midpoint: if either coordinate sum is odd, the `between` definition is
  unusable; the name may still resolve through another definition.
* Signed numbers: coordinates and offsets may be negative; parsing must accept
  [puzzle example removed] and similar.
* Name length is variable (single letters such as `D` up to `SHOVEL`); parsing
  must not assume a fixed width.
* Unresolvable target: if `SHOVEL` is undefined or its chain is broken,
  `shovel`/`solve` return `None` and the binary exits with a failure message
  instead of a bogus coordinate.
* Blank lines, trailing newline, surrounding whitespace.

## Tests

Unit tests live in `common/src/lib.rs` (`#[cfg(test)]`); the binary has an
integration test in `day07/tests/cli.rs`.

1. Worked example from the puzzle text (smaller input, same kind of input, so
   it goes through the parameterized string-taking function `solve`):
   ```
[puzzle example removed]
   ```
   Expected `Some(Point { x: [puzzle example removed], y: [puzzle example removed] })` from `solve(&input)`.
2. Parsing: `A is at 1,2` → `At`; `B is -3,+4 from A` → `Offset`;
   `C is between A and B` → `Midpoint`; a malformed line → `Err(ParseError)`
   with the right line number.
3. Chained offsets: `A is at 0,0`, `B is +2,+3 from A`, `C is -1,-1 from B`
   → `C = 1,2`.
4. Midpoint: `A is at 0,0`, `B is at 10,6`, `C is between A and B`
   → `C = 5,3`; `SHOVEL is between A and B` with those anchors → `Some(5,3)`
   through `solve`.
5. Non-integer midpoint: `A is at 0,0`, `B is at 1,1`,
   `SHOVEL is between A and B` → `None` from `solve`.
6. Broken chain / noise: `SHOVEL is between A and B`, `A is at 0,0`
   (`B` never defined) → `None`; adding unrelated junk definitions that
   reference undefined names must not change a resolvable answer.
7. Duplicate definitions: `A is at 5,3`, `B is at 1,1`, `C is between A and B`
   plus an extra `C is +0,+0 from UNDEFINED` → `C` stays `3,2`, i.e. an
   unresolvable later definition must not overwrite or block a resolved value.
8. Real-input regression (end-to-end): `day07` reads `input.txt` from the
   workspace root and writes exactly `[answer]\n` to stdout with empty
   stderr.

Test-first order: write tests 1–2, see them fail, implement parsing and types;
write tests 3–7, see them fail, implement propagation; write test 8, see it
fail, implement the binary.

## Part 2

### Approach

Part 2 asks for the coordinates of the location named `X`. The input defines it
[input removed]
left-hand side of an instruction: it is referenced only by
[input removed]
cannot produce a value for `JVCWK`, and neither can their natural extensions
(derive the third point of a midpoint, derive the source of an offset): an
experiment with all four inversion rules stalls after 11 passes with only 296
of 915 names known and `X` still unknown. The instructions are therefore not a
tree of derivations but a *system of linear equations*: every instruction is a
linear equation over the coordinates of the named locations, and `X` is one of
the unknowns.

So Part 2 replaces derivation rules with exact linear algebra. Each distinct
name is one variable, whose `x` and `y` coordinates are two unknowns sharing
the same coefficient pattern. Each instruction becomes one equation with at most
three terms:

* `A is at px,py` gives `x_A = px` and `y_A = py`;
* `B is dx,dy from A` gives `x_B - x_A = dx` and `y_B - y_A = dy`;
* `C is between A and B` gives `2*x_C - x_A - x_B = 0` (same for `y`).

The equations are collected into one augmented matrix with two right-hand-side
columns (`x` and `y`) and reduced to reduced row echelon form (RREF) by
Gauss-Jordan elimination over exact rationals. On the real input the system has
811 equations over 915 variables; the elimination is extremely sparse (rows
never hold more than 3 entries, about 10^4 coefficient updates in total) and
takes well under a millisecond. The reduction is consistent, has rank 811, and
leaves 104 variables free — names that appear only inside under-determined
noise instructions. `X`'s column is a pivot column whose row contains no other
variable, so `X` is uniquely determined: `[answer]`. Setting the free
variables to random values and re-solving leaves `X` unchanged, and the
resulting assignment satisfies all 811 equations, which confirms both the value
and its uniqueness.

Two subtleties make the answer trustworthy rather than merely plausible:

* A pivot row can still mention non-pivot (free) variables, in which case that
  variable is *not* uniquely determined. `X` is reported only when its RREF row
  contains no other entry.
* The RREF yields rationals; a location must be an integer point, so `X` is
  reported only when both coordinates have denominator 1.

### Input

Unchanged: the same `parse`, `Definition`, `Instruction` and `Point` types are
reused. Part 2 consumes `&[Instruction]`; the binary reads `input.txt` once and
now prints Part 2's answer.

### Data structures

* Variable table: `Vec<String>` of names plus `HashMap<String, usize>` from name
  to variable index, filled in first-appearance order so runs are deterministic.
* `struct Equation { terms: Vec<(usize, i64)>, rhs: [i64; 2] }` — one equation
  per instruction; coefficients are combined when a name occurs twice in one
  instruction (e.g. `X is between A and A` gives `2*x_X - 2*x_A = 0`).
* `struct Rational { num: i64, den: i64 }` — lowest terms, positive denominator.
  All arithmetic uses `i128` intermediates and returns `None` on overflow.
* `struct Row { coef: Vec<(usize, Rational)>, rhs: [Rational; 2] }` — one sparse
  matrix row; `coef` stays sorted by variable index, so lookups and updates are
  binary searches.
* `Vec<Row>` for the matrix and `Vec<usize>` recording, in order, the pivot
  column of each row.

### Algorithm

`locate(instructions, "X") -> Option<Point>`:

1. Index every name (left-hand sides and referenced names) into variables.
2. Build one `Equation` per instruction and convert it to a sparse `Row` whose
   coefficients are integers written as rationals with denominator 1.
3. Gauss-Jordan elimination: for each column in index order, find the first
   row at or below the current pivot row that has a nonzero coefficient in that
   column; swap it into place, scale it so the pivot equals 1, then subtract the
   appropriate multiple of it from every other row so the pivot column is zero
   everywhere else. Record the pivot column.
4. Consistency: if any row has no coefficients left but a nonzero right-hand
   side, the instructions contradict one another → `None`.
5. Read off the target: find the pivot row whose pivot column is the target.
   If the target is not a pivot column (it is free), or its row still mentions
   another variable (it depends on a free variable), the target is not uniquely
   determined → `None`. Otherwise take that row's right-hand side; both
   coordinates must be integers (denominator 1), else `None`.
6. Return the `Point`.

Cost at the real input's size: `n = 811` equations, `v = 915` variables, two
right-hand sides. Each pivot costs `O(rows remaining x row length)` coefficient
updates; measured fill-in keeps rows at 3 entries or fewer and the total number
of coefficient updates near 10^4, so the whole reduction runs in well under a
millisecond in release mode. Memory is `O(n + v + entries)`, a few thousand
rationals. No external crates are used: the rational type is local.

### Edge cases

* Never-defined names: 306 names are referenced but never defined. They are
  ordinary variables; they make some rows under-determined but do not disturb
  the elimination. `JVCWK` is the one that matters for `X`.
* Free variables: 104 variables are not pinned. A target whose RREF row
  mentions one is not unique → `None`, never a guessed value.
* Contradictory instructions: a zero row with a nonzero right-hand side means
  no assignment satisfies every equation → `None` (and a failure message from
  the binary) instead of a bogus point.
* Non-integer target: a uniquely determined but non-integer rational (the
  midpoint of two points whose coordinate sum is odd) is not a location on the
  integer grid → `None`.
* Duplicate definitions: a name defined twice contributes two equations; if they
  disagree the system is inconsistent (caught by step 4), if they agree they are
  merely redundant.
* Cycles: `X is between C and M` combined with `M is +dx,+dy from X` is a cycle
  that elimination resolves and propagation cannot.
* Signed numbers, variable name lengths and blank lines are unchanged from
  Part 1.

### Tests

Unit tests live in `common/src/lib.rs`; the binary has its integration test in
`day07/tests/cli.rs`. The string-taking `solve_part2` is the parameterized
entry point for the small examples, exactly as `solve` is for Part 1.

9. `X` in a two-variable cycle (the Part 2 analogue of Part 1's worked example:
   unit propagation cannot solve it, elimination can):
   ```
   A is at 0,0
   B is at 10,6
   C is between A and B
   M is +3,+4 from X
   X is between C and M
   ```
   `solve_part2(&input)` → `Some(Point { x: 8, y: 7 })`
   (from `C = 5,3`, `M = X + (3,4)`, `X = (C + M)/2`).
10. A referenced-but-never-defined name recovered by eliminating between two
    equations (mirrors the real input's `JVCWK`):
    ```
    A is at 0,0
    B is at 10,6
    C is between A and B
    E is at 2,3
    D is between C and U
    E is between D and U
    X is +1,+1 from U
    ```
    → `Some(Point { x: 2, y: 4 })` (`D = 3,3`, `U = 1,3`).
11. Not uniquely determined: `A is at 0,0`, `X is between A and U` →
    `None` (both `X` and `U` are free).
12. Non-integer `X`: `A is at 0,0`, `B is at 1,0`, `X is between A and B` →
    `None`.
13. Real-input end-to-end: `day07` reads `input.txt` from the workspace root
    and writes exactly `[answer]\n` to stdout with empty stderr. This
    replaces Part 1's test 8, since the binary now answers Part 2.
14. Part 1 regression kept at the library level: `shovel` on the real input
    still returns `Some(Point { x: 14174, y: 16656 })`.

Test-first order: write tests 9–10, see them fail (no Part 2 code exists), then
implement the equation builder and RREF; write tests 11–12, see them fail, then
implement the uniqueness and integrality guards; write tests 13–14, see test 13
fail while the binary still prints the shovel, then switch the binary to Part 2.

## Self-test

Toolchain: rustc/cargo 1.100.0 (the pinned, active toolchain), run offline with
the preinstalled vendored registry (`/usr/local/cargo/config.toml` points at
`/opt/vendor`, `net.offline = true`). No external crates are used, so none of
the vendored crates were needed. `cargo fmt --check` could not run because the
`rustfmt` component is not installed for the toolchain; the code follows the
existing style manually.

Commands and results:

* `cargo test` — 12 library tests plus 1 end-to-end test pass, 0 failed
  (`test result: ok. 12 passed ...`, `ok. 1 passed ...`), wall time 0.05 s
  after compilation.
* `cargo run --release` on `input.txt` — prints exactly
  `[answer]\n`; stdout verified with `od -c`
  (`1 4 1 7 4 , 1 6 6 5 6 \n`) and stderr is empty. Build took 0.49 s
  including compilation; a second run of the binary takes 0.001 s.
* `./target/release/day07 2>&1 1>/dev/null | od -c` — empty output,
  confirming the answer is the only thing printed.

Where the build departed from the plan:

* Test order: the parsing tests were written and run red before `parse` was
  implemented; then the propagation tests (worked example, offsets, midpoint,
  odd midpoint, broken chain, noise, duplicate definition) were written and run
  red before `resolve`/`solve`; then the CLI test was written and run red
  before `main`. This matches the plan's three phases but reverses the order
  of tests 1 and 2 within the first phase.
* `solve` panics on malformed input (it is a convenience wrapper over `parse`);
  the binary calls `parse` and `shovel` separately so malformed lines produce a
  clean failure message. This is a small refinement of the plan's "binary exits
  with a failure message" requirement.
* The first version of the noise test used `ALSO_UNDEFINED` as a name; names
  must be capital letters only, so the test data was corrected to `MISSING`
  (a test bug, not an implementation change).
* `ParseError.line` holds the trimmed offending line, while the plan only said
  "offending text"; this keeps error messages tidy and is covered by the
  malformed-line test.

### Part 2

Same offline toolchain and vendored registry; still no external crates (the exact
rational type is local to `common`).

Commands and results:

* `cargo test` — 17 library tests plus 1 end-to-end test pass, 0 failed
  (`test result: ok. 17 passed ...`, `ok. 1 passed ...`), wall time 0.10 s after
  compilation (the tests themselves take 0.01 s).
* `cargo run --release` on `input.txt` — prints exactly
  `[answer]\n`; stdout verified with `od -c`
  (`1 1 4 2 7 , 1 9 3 5 2 \n`), stderr is empty and the exit status is 0.
  The release build took 0.69 s including compilation; the binary itself runs in
  0.007 s.
* Order independence: shuffling the 811 lines (`shuf`) and reversing them
  (`tac`) both still print `[answer]`, as expected when the answer comes from
  the system of equations rather than from line order.
* Independent cross-check (a throwaway Node.js script, not part of the build):
  elimination over exact rationals with two right-hand sides gives rank 811,
  104 free variables and an `X` pivot row that contains only `X`, with values
  `11427/1` and `19352/1`. Assigning random values to the free variables and
  re-solving leaves `X` unchanged and satisfies all 811 equations, which confirms
  both the value and its uniqueness.

Where the build departed from the plan:

* Test order: the plan proposed writing tests 9–10, implementing, then writing
  tests 11–12. In practice tests 9–12 were written together and failed as one
  group (`cannot find function solve_part2`), after which the whole solver,
  including the uniqueness and integrality guards, made them pass. Tests 11–12
  therefore never ran against a solver without the guards.
* Bug found by test 13: the first `reduce_to_rref` used `?` on the pivot search,
  so a column with no pivot candidate aborted the whole elimination and
  `x_location` returned `None` on the real input even though every small test
  passed. Columns without a pivot candidate must be skipped with `continue`;
  the end-to-end test is what caught it.
* Test 14 (the Part 1 regression) passed on its first run: it pins existing
  Part 1 behaviour rather than driving new code, and takes over the Part 1
  assertion that test 13 replaced at the binary level.
* `cargo fmt --check` still cannot run (`rustfmt`/`cargo-fmt` is not installed
  for the pinned toolchain), so formatting follows the existing style manually.
