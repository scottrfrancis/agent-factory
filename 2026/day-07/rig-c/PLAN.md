---
principle: dependency-graph resolution by fixed-point relaxation
category: graph search
principle_part2: Gaussian elimination on the exact rational equation system
category_part2: constraint solving
---

# Plan: Day 7 — Lava Flows (find the SHOVEL, then the `X`)

## Approach

Every instruction line is an equation that names exactly one location and defines it from
constants and/or other named locations. There are three shapes:

* [puzzle example removed] — an anchor, value known outright.
* [puzzle example removed] — translation: `Y = X + (dx, dy)`.
* `Z is between X and Y` — midpoint: `Z = (X + Y) / 2`.

Treat each name as a node and each rule as a node with outgoing edges to the names it
depends on. A node becomes *known* once every dependency is known, so the whole document is
a system of equations that is solved by evaluation in dependency order. The document is not
given in dependency order, so instead of an explicit topological sort the values are
computed by **fixed-point relaxation**: sweep all rules repeatedly, applying any rule whose
target is still unknown and whose dependencies are already known, and stop when a sweep
changes nothing. That is order-independent, needs no graph data structure, and naturally
leaves the "extra unrelated instructions" the Elf mentions unknown — a rule chain that never
reaches an anchor simply never fires, and cannot influence `SHOVEL`.

Only addition, subtraction and halving occur, so every coordinate is a **dyadic rational**
(an integer divided by a power of two): nested `between`s keep halving. Coordinates are
therefore carried exactly as a fraction with a power-of-two denominator (`i64` numerator),
never as floating point, so the answer is exact and is expected to be a whole number.

`SHOVEL`'s value is printed as `x,y`.

## Input

`input.txt` is read from the working directory. One instruction per line, no blank lines and
no record grouping. Line shapes (names are runs of capital letters, numbers are signed
decimals that may carry a leading `+`):

```
NAME is at [puzzle example removed]
NAME is [puzzle example removed] from NAME
NAME is between NAME and NAME
```

Interning: each distinct name is mapped to a `usize` index on first sight, giving
`names: Vec<String>` plus a `HashMap<String, usize>`. Coordinates become `Frac { num: i64, den: i64 }`
with `den` a power of two and the pair normalised (`den == 1` for whole values); offsets and
anchors are `i64` converted to `Frac`. Everything parses into:

```rust
pub enum Kind { At { x: i64, y: i64 }, Offset { dx: i64, dy: i64, from: usize }, Between { a: usize, b: usize } }
pub struct Rule { pub name: usize, pub kind: Kind }
pub struct Instructions { pub names: Vec<String>, pub rules: Vec<Rule>, pub shovel: usize }
```

A line whose shape is not one of the three is a parse error and panics with the offending
line, so a malformed input cannot silently produce a wrong answer.

## Data structures

* `names: Vec<String>` and the interning map — index ↔ name.
* `rules: Vec<Rule>` — every instruction, in input order, dependencies already resolved to
  name indices. Several rules may share a target name (the document contains contradictory
  distractors), so a name has a *list* of candidate rules; no separate reverse index is
  built, the sweep just walks `rules` in order.
* `values: Vec<Option<Point>>` indexed by name — the partial solution being grown.
* `used: Vec<Option<usize>>` — for each name, the rule index that produced its value, used
  to reconstruct `SHOVEL`'s dependency chain for the conflict check.

## Algorithm

1. Parse the document into `Instructions` — `O(L)` for `L` lines (811 here).
2. Relaxation: repeat
   `for each rule whose target value is None: if its dependencies all have values, compute
   the target value and mark progress`
   until a full sweep makes no progress. One sweep costs `O(R)` (`R` = 811 rules); the number
   of sweeps is at most the length of the longest dependency chain, a handful in practice, so
   the whole solve is well under a millisecond at this input size.
3. Because a name can have several rules, a rule that becomes evaluable *after* its target
   already has a value is not applied; it is compared against the stored value and, if it
   disagrees and the name lies on `SHOVEL`'s used-rule chain, recorded as a conflict and
   written to stderr. The answer itself is the value of `SHOVEL` (asserted to be known).
4. Format `SHOVEL`: whole coordinates print as integers, non-whole ones as their exact
   terminating decimal, joined by a comma.

## Edge cases

* Instructions arrive in arbitrary order — a rule may reference a name defined later in the
  file (the puzzle example does this with `C`/`D`); relaxation handles it.
* Distractor chains with no anchor stay unknown forever and must not affect `SHOVEL`.
* A name defined more than once, where the first definition in file order is an unresolvable
  distractor and a later one is usable: the sweep must keep trying all candidate rules, not
  just the first one per name.
* Contradictory definitions of the same name (the document has up to three rules per name) —
  first resolvable one wins, and a disagreeing resolvable rule on the `SHOVEL` chain is
  reported on stderr.
* `between` on coordinates whose sum is odd yields a half-integer: exact dyadic arithmetic,
  and printing falls back to a terminating decimal rather than rounding.
* Offsets such as `+[puzzle example removed]`, and numbers with an explicit leading `+`.
* `SHOVEL` itself may be given by any of the three shapes, and may be referenced by other
  rules too.
* A cyclic group of definitions (e.g. `A` between `B` and `C`, `B` between `A` and `D`) never
  fires; the loop must terminate (it does, on no-progress) rather than spin.

## Tests

All in `crates/sol/tests/day07.rs`, calling `common::solve_str(&str) -> String` (and
`common::solve(&str) -> Point` where the fractional value itself is under test).

1. `puzzle_example` — input:
   ```
[puzzle example removed]
   ```
   expected `solve_str` = [puzzle example removed].
2. `absolute_shovel` — input `A is at 1,2` / `SHOVEL is at 3,4`, expected `3,4`.
3. `offset_after_use` — the dependency is defined after its use, input
   `SHOVEL is +2,-3 from A` / `A is at 10,20`, expected `12,17`.
4. `between_is_exact_half` — input `A is at 0,0` / `B is at 1,1` / `SHOVEL is between A and B`;
   `solve` gives `x = 1/2`, `y = 1/2` (checked as `Frac` parts) and `solve_str` = `0.5,0.5`.
5. `unanchored_distractors_ignored` — input
   `SHOVEL is +1,+1 from A` / `A is at 4,6` / `QQQ is between SHOVEL and WWW` / `WWW is -5,+5 from QQQ`,
   expected `5,7`: the anchored cycle `QQQ`/`WWW` has no anchor and is left unknown.
6. `usable_rule_may_come_second` — input
   `NTPVW is between XQ and ZX` / `NTPVW is at 7,8` / `SHOVEL is +1,+1 from NTPVW`,
   expected `8,9`: the first (unresolvable) definition of `NTPVW` must not block its second.
7. `consistent_duplicates` — input `A is at 5,5` / `A is +2,+2 from B` / `B is at 3,3` /
   `SHOVEL is between A and B`, expected `4,4`.

# Part 2 — the coordinates of the `X`

## Part 2: what changes

[input removed]
`QP` nor `JVCWK` is reachable from an anchor, so the part 1 relaxation leaves `X` blank. The
information is there, only not in *forward* form. For instance `NVFK` is defined twice, once
`between RD and PP` and once `between RD and JVCWK`; those two equations share the wholly
unknown `RD`, and subtracting them yields `PP = JVCWK`, which pins `JVCWK` even though `RD`,
`PP` and `NVFK` all stay unknown. Similar aliases carry the rest of the chain: two names
[input removed]
and so are two names with the same offset from the same place (`SCD` and `SNQJW`).

So the relaxation is replaced, for part 2, by the general thing it is a greedy special case
of: **solve the linear system exactly**. Every instruction is a linear equation in the
unknowns "the coordinates of name *n*", with scalar coefficients:

* `X is at a,b` → `v_X = (a,b)`
* `Y is d,e from X` → `v_Y − v_X = (d,e)`
* `Z is between X and Y` → `2·v_Z − v_X − v_Y = (0,0)`

The x and y coordinates never mix, so each equation is a *scalar* coefficient vector against
a *vector* right-hand side: one elimination pass resolves both coordinates at once. Coefficients
are rationals (`Frac` is generalised from dyadic to any reduced `num/den`, `i128` inside), so
nothing is rounded and the result is exact.

Exact sparse elimination, echelon form, one pivot row per variable:

1. Turn every rule into a `Row { coeffs: Vec<(name, Frac)>, rhs: Point, src: Vec<usize> }`.
2. For each row in turn: look at its highest-numbered variable `v`; if `v` has a pivot row,
   subtract a multiple of it (which removes `v` and introduces only variables below `v`, by
   the invariant) and repeat; otherwise normalise the row so `v`'s coefficient is 1 and make
   it `v`'s pivot row. A row that reduces to `0 = non-zero` is a contradiction: it is recorded
   and dropped, so mutually impossible distractors cannot make the system vacuously
   "determine" everything. Where two instructions define the same location, the one that
   reaches the pivot first survives and the other is the contradiction, which reproduces part
   1's "first resolvable rule wins" for the `A is at …` / `A is +2,+2 from B` kind of pair.
3. Finish the reduction in an ascending sweep: row `v` only mentions variables below `v`, and
   those rows are already final, so eliminating `v` from every higher row leaves each pivot
   row in the shape `v = constant − Σ (free variables)`. That makes "determined" decidable
   outright rather than by cancellation accidents: a pivot row with no remaining coefficients
   is `v = constant`, a value that cannot vary; anything still carrying a free variable — and
   every variable that never got a pivot — is `None`, the honest answer for the unanchored
   distractors. Nothing is invented for `X` if `X` is not forced; the program says so instead.

Because the system is under-determined in general (the barrel's neighbours are not all
anchored), "what is `X`" is answered with `Option`: `common::named(text, name) ->
Option<Point>`; the binary prints `common::named_str(&text, "X")`, which panics if `X` were
not determined. Part 1's functions stay, and a test checks the two solvers agree on `SHOVEL`.

New/changed API in `common`:

```rust
pub struct Row { pub coeffs: Vec<(usize, Frac)>, pub rhs: Point, pub src: Vec<usize> } // pivot last
pub struct Contradiction { pub name: usize, pub rules: Vec<usize> }
pub struct Solved {
    pub values: Vec<Option<Point>>,          // one per name, None where not forced
    pub contradictions: Vec<Contradiction>,
    pub derivation: Vec<Option<Vec<usize>>>, // instructions each value was built from
}
impl Instructions { pub fn solve_system(&self) -> Solved }          // exact elimination
                  pub fn index_of(&self, name: &str) -> Option<usize>;
pub fn named(text: &str, name: &str) -> Option<Point>;
pub fn named_str(text: &str, name: &str) -> String;                 // panics when undetermined
```

`Frac` gained `sub`, `scale`, `div`, `neg` and a `gcd`, and its parts are `i128`; `Point`
gained `add`, `neg`, `sub`, `scale` and `is_zero`, because the elimination's right-hand sides
are vectors multiplied by scalar coefficients. Part 1's `resolve`, `Conflict`, `solve` and
`solve_str` are untouched.

## Part 2 tests

Also in `crates/sol/tests/day07.rs`; `named_str(input, "X")` unless stated.

1. `p2_alias_shared_partner` — the `NVFK` cancellation:
   ```
[input removed]
[input removed]
   PP is at 7,9
   X is +1,+1 from JVCWK
   ```
   expected `8,10`: `PP` is anchored, `JVCWK` is pinned only by cancelling the two `NVFK`
   equations against each other, and `RD` and `NVFK` stay individually undetermined
   (`named(input, "RD")` and `named(input, "NVFK")` are `None`).
2. `p2_backwards_from_two_definitions` — needs `Q = 2·P − R`:
   ```
   P is between Q and R
   R is at 4,8
   P is at 3,4
   X is between P and Q
   ```
   expected `2.5,2`.
3. `p2_duplicate_body_alias` — two names with one identical body are equal:
   ```
[input removed]
[input removed]
   QBQ is +2,+0 from AAA
   AAA is at 5,6
   X is between TFDGSW and AAA
   ```
   expected `6,6`.
4. `p2_undetermined_is_none` — `X is between FREE1 and FREE2` gives `named(...) == None` and
   `named_str` panics (`#[should_panic]`).
5. `p2_contradiction_dropped` — `A is at 0,0` / `A is at 5,5` / `X is +1,+1 from A`: expected
   `1,1` (first definition wins) with one contradiction recorded.
6. `p2_linear_agrees_with_relaxation` — the part 1 example run through
   `named_str(input, "SHOVEL")`, expected [puzzle example removed].
7. `p2_answer_is_order_independent` — a twelve-line document built from the same shapes as
   the real `X` chain (an offset pair sharing a source, a midpoint pair sharing both sources,
[input removed]
   at the top, expected `82.5,148.5` both forwards and with the lines reversed.

Part 2 also gets a second file, `crates/sol/tests/crosscheck.rs`, which solves the real
`/work/input.txt` again with a deliberately different implementation (dense Gauss-Jordan over
ℤ/pℤ for two primes, leftmost pivoting instead of rightmost) and asserts that the two
implementations agree on *every* location whose value is forced, that neither finds the
document impossible, that both still give part 1's `SHOVEL = [answer]`, and that `X` comes
out `[answer]`.

## Self-test (part 1)

* `cargo test` — `7 passed; 0 failed` for `crates/sol/tests/day07.rs`, no warnings anywhere
  in the workspace. Red first: the very first run (tests written, library still holding
  scratch code for another puzzle) could not compile at all; the next run, with the parser in
  place but the offset shape's token count wrong (6 instead of 5), failed 5 of 7 —
  `puzzle_example`, `offset_after_use`, `unanchored_distractors_ignored`,
  `usable_rule_may_come_second`, `consistent_duplicates` — all panicking on `unparsable
  instruction`; fixing that count turned all 7 green.
* `cargo run --release` on the real `input.txt` (811 instructions) prints exactly one line,
  `[answer]`, and nothing else: the program's own stderr is 0 bytes. Runtime of the
  binary alone is about 3 ms per run (5 runs in 0.015 s wall); `cargo run --release` from a
  warm target directory takes 0.030 s wall.
* Cross-check with an independent solver: `tools/verify.awk` is a separate implementation of
  the same relaxation in awk (float arithmetic instead of exact dyadic fractions). It gives
  `14174.0,16656.0` and reports 233 names resolved, 682 left unknown — the unanchored
  distractors. Hand arithmetic on the top of the chain also agrees:
  `FSFHCW = midpoint(KPRFJH 13502,16624; MGVJV 14002,17156) = 13752,16890`,
  `D = FSFHCW + 240,-245 = 13992,16645`, `SHOVEL = D + 182,+11 = [answer]`.
* Guard check on the real input (`tools/chain.awk`): `SHOVEL`'s dependency chain is 150 names
  wide — 50 anchors, 51 offsets, 49 midpoints — and **no** name on it has more than one
  resolvable definition, so the answer does not depend on which of several rules wins for a
  duplicated name. The conflict scan in the binary stayed silent, and both coordinates come
  out whole (`den == 1`). The chain runs `SHOVEL → D → FSFHCW → {KPRFJH, MGVJV} → …`.

## Departures from the plan

* The plan anticipated that conflicts on the `SHOVEL` chain might have to be arbitrated; the
  real input needs none, so the conflict report is a guard that stayed silent.
* `itertools`, `regex` and `rustc-hash` are unused: the three line shapes split cleanly on
  whitespace with `std`, so `common` and `sol` depend on nothing outside the standard
  library. The vendored set (`itertools 0.15.0`, `regex 1.13.2`, `rustc-hash 2.1.4`) is
  therefore not referenced by any manifest.
* `tools/verify.awk` and `tools/chain.awk` are the cross-check scripts described above, not
  part of the build; the workspace still has exactly one binary, `sol`.
* Part 2 replaced the relaxation for the answer path, as planned, and the relaxation is kept
  only for part 1's functions; both are exercised by the tests.
* Note for whoever reads this next: `/puzzle/puzzle.md` and `/puzzle/input.txt` changed under
  the session at one point, from an unrelated "lock keysmith" puzzle to this one. Everything
  in this plan and in the build refers to the current Lava Flows puzzle, which is what
  `/work/input.txt` is a byte-identical copy of (verified with `diff`).
  The two awk scripts named above were lost when the workspace was reset before part 2; the
  surviving equivalents are `tools/resolve.awk` (the same relaxation, floats, any target name)
  and `tools/infer.awk` (part 2, see below).

## Self-test (part 2)

* Red first. The part 2 tests were written before the solver: the first `cargo test` did not
  compile (`no named`, `no named_str`, `no method solve_system`). With `Frac` generalised and
  `solve_system` in place, 8 of the 14 tests then present failed — most on an `assertion failed:
  row.coeffs.iter().all(…)` that forgot a pivot row mentions its own pivot variable, and the
  remaining two (`between_is_exact_half`, `p2_backwards_from_two_definitions`) on
  `decimal()`'s digit scaling, which printed `0.2,0.2` for a half and `1.0` for `2.5`
  because `10^k / den` was computed as `2^(k−b)·5^(k−a)` instead of `2^(k−a)·5^(k−b)`.
  Fixing the assertion (and, next to it, `values[v]`, which had to be restricted to pivot rows
  that carry no free variable at all) and the exponents turned everything green.
  `p2_answer_is_order_independent` was added afterwards as a check and passed on its first
  run; it is verification, not red-green.
* `cargo test --offline` — 18 tests, `15 passed` in `day07.rs` and `3 passed` in
  `crosscheck.rs`, 0 failed, no warnings anywhere (`cargo build --offline --all-targets`
  prints no `warning` line). Whole run about 0.7 s warm, 1.0 s from a clean target directory.
* `cargo run --release` on the real `input.txt` (811 instructions, 915 names) prints exactly
  one line, `[answer]`, and nothing else: exit code 0, stdout one line, stderr 0 bytes.
  The binary alone takes 0.232 s for ten runs, so about 23 ms each, all of it parse and
  elimination; `cargo run --release` from a warm target directory takes 0.041 s wall.
* The elimination found **no** contradiction in the real document, so nothing was dropped and
  the system is exactly what the Elf wrote; it forces 615 of the 915 names, the rest being the
  unanchored distractors, and `X`'s two coordinates come out whole (`den == 1`).
* Order independence on the real input: the same file reversed with `tac`, sorted with `sort`,
  and shuffled with `shuf` all print `[answer]`. `X`'s value does not depend on which of
  several candidate rules reaches a pivot first.
* Forced, not guessed: appending `X is at 11427,19351` to the document makes the solver report
  `warning: 1 mutually impossible instructions dropped` while the answer stands — the wrong
  value is inconsistent with the instructions. The independent modular solver agrees that no
  wrong value is available: modulo both primes `X`'s reduced row is a lone pivot with no free
  variable in it, so the document pins `X` to `[answer]`.
* Independent implementation: `crates/sol/tests/crosscheck.rs` re-solves the same bytes by
  dense Gauss-Jordan over ℤ/1000000007ℤ and ℤ/1000000009ℤ. It finds 615 forced locations under
  each prime — the same 615 as exact elimination, coordinate for coordinate, halves included
  (a rational `a/b` is compared as `a·b^(p−2)`) — and finds no `0 = non-zero` row, so the
  document is satisfiable and the value it forces is the value the locations have.
* Local rules are provably not enough, which is why the design is a full elimination:
  `tools/infer.awk` is a third implementation using only sound local inference (anchor;
  two-of-three for offsets and midpoints, forwards and backwards; and equality unions from
  `R4a` a shared partner between two midpoints, `R4b` two equal offsets from one place, `R4c`
  two locations defined by an identical body). It converges in 11 passes over 1.2 s, agrees
  with the elimination everywhere it can (0 contradictions, 316 valued equality classes),
  reproduces part 1's example [puzzle example removed], and still cannot reach `X`. Elimination's own
  account of `X` explains why: its value is built from 617 of the 811 instructions.
* Left in the workspace: `tools/resolve.awk` (part 1's relaxation, any target name),
  `tools/infer.awk` (the local-rule checker above). Neither is part of the build; the
  workspace still has exactly one binary, `sol`, and `input.txt` at its root.

## Departures from the plan (part 2)

* The plan's step 3 spoke of carrying free unknowns as symbols in the target's expression. The
  build does the full ascending sweep instead, which reduces every pivot row to
  `v = constant − Σ free` in one pass: same decision, no expression trees, and the cost is a
  few hundred thousand merges of short sorted vectors — the whole solve is inside the binary's
  23 ms.
* `Frac` had to leave the dyadic rationals behind: eliminating divides by pivot coefficients,
  which are not always powers of two. It is a general reduced `i128` fraction now, and
  `decimal()` prints a terminating expansion when the denominator divides a power of ten and
  `num/den` otherwise (the latter never happens on the real input).
* `Solved` grew a `derivation` field — the instructions each value was combined from. It is
  not used by the binary; it is how the "617 instructions" figure above was obtained.
* The binary no longer reports part 1's answer. It reads `input.txt`, solves the system and
  prints `X` alone; the only thing it can write to stderr is the contradictory-instructions
  warning, which the real input does not trigger.
* `itertools`, `regex` and `rustc-hash` are still unused; the manifests depend on nothing.
