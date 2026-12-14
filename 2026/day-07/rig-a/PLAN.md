---
principle: fixpoint constraint propagation over a dependency graph
category: graph search
principle_part2: solving a linear system by Gaussian elimination over a prime field
category_part2: constraint solving
---

## Approach
Each instruction defines one location as a function of zero, one or two other
locations, so the instructions form a dependency graph. Although the puzzle
says names are unique, the real input defines 196 names two or three times
[input removed]
and some definitions depend on names that can never be resolved. So rather
than evaluate one definition per name, propagate: start from the `is at`
facts and keep applying any definition whose inputs are known, until nothing
changes. A name is known once any one of its definitions fires. Every later
firing is checked against the stored value, and a disagreement is an error.
Answer with `SHOVEL`'s coordinates as `x,y`.

## Input
One instruction per line, three shapes, parsed by splitting on whitespace:
- `NAME is at X,Y` -> `Def::At(i64, i64)`
- `NAME is DX,DY from REF` -> `Def::Offset(i64, i64, String)` (`i64::from_str`
  accepts a leading `+`, so `+[puzzle example removed]` is fine)
- `NAME is between A and B` -> `Def::Between(String, String)`
Blank lines are skipped and malformed lines are an error. The result is a
`Vec<(String, Def)>`, which keeps duplicates.

## Data structures
- `Vec<(String, Def)>`: all instructions.
- `FxHashMap<String, (i64, i64)>`: the known coordinates.

## Algorithm
Repeat passes over all instructions. For each one whose dependencies are all
known, compute its point. If the name is new, insert it and mark the pass as
changed. If the name is already known with a different point, return an error.
For `Between`, return an error if the coordinate sums are odd, since the
puzzle says "exactly halfway". Stop after a pass with no change. Then look up
the requested name, which is an error if it is unknown.
Cost: at most n passes of n instructions, with n = 811, so under 10^6 steps
in the worst case; in practice there are only a few passes.

## Edge cases
- Instructions come in any order, and references may point forward.
- `+[puzzle example removed]` offsets parse to 0.
- Duplicate definitions: any definition that resolves may be used, and all of
  them must agree.
- Definitions that reference undefined names, or that sit on a cycle, simply
  never fire. They are harmless unless `SHOVEL` ends up unknown.
- A midpoint with an odd coordinate sum is an error.

## Tests
1. `solve(EXAMPLE)` on the puzzle's 8-line example
   (`A is at [puzzle example removed]` … `D is between E and B`) == `"[puzzle example removed]"`.
2. Intermediate values from the walkthrough, via `resolve_all(EXAMPLE, name)`:
   `B` == ([puzzle example removed]), `D` == ([puzzle example removed]), `C` == ([puzzle example removed]).
3. `parse_line("G is +[puzzle example removed] from H")` == `("G", Offset(0,0,"H"))`.
4. Cycle: (`A is between B and C`, `B is +1,+1 from A`, `C is at 0,0`,
   `SHOVEL is +0,+0 from A`) makes `solve` return an error.
5. Duplicate where the first definition can't resolve:
   `X is +1,+1 from NOWHERE`, `X is at 5,5`, `SHOVEL is between X and Y`,
   `Y is at 7,9` -> `"6,7"`.
6. Conflicting duplicates: `X is at 0,0`, `X is at 2,2`,
   `SHOVEL is +0,+0 from X` -> error.

## Part 2
The answer is the coordinates of location `X`, printed `x,y`. In the real input
[input removed]
forward propagation leaves `X` unknown (only 233 names resolve). But every
instruction is a linear equation in the unknown coordinates, the same
equation for x and for y:
- `N is at cx,cy`: N = c.
- `N is D from R`: N - R = D.
- `Z is between A and B`: 2Z - A - B = 0.
Solving each equation for one unknown at a time in both directions (reverse
propagation) is not enough: it reaches only 297 names, and `X` is not among
them. `X` is fixed only by combining several equations at once. So part 2
solves the whole linear system.

Design:
- Give every name, defined or only referenced (915 in the real input), a
  column. Each instruction is a row with integer coefficients and a right-hand
  side for x and one for y. The real input has 811 rows.
- Run Gauss-Jordan elimination over the prime field mod p = 2^61 - 1, in
  `i128`, so there is no fraction blow-up. Both right-hand sides are carried as
  two extra columns. Cost: rank × rows × columns ≈ 811 · 811 · 917 ≈ 6·10^8
  cheap operations, well under a second in release.
- If a zero row has a non-zero right-hand side, the input is inconsistent:
  error.
- A name is determined if its column is a pivot and its pivot row has no other
  non-zero variable entry. If `X` is not determined: error.
- Map the residue back to a signed integer (v > p/2 means v - p). Run the
  whole solve again with a second prime, 2^31 - 1, and accept only if both
  primes give the same integer of magnitude < 2^29. That rules out a
  non-integer rational, which would give unrelated large residues, so a true
  answer is accepted by both checks.
- `solve_part2(input)` returns `x,y` of `X`. `linear_solve(input, name)` returns
  the integer point. The binary prints `solve_part2`. Part 1 is unchanged.

Part 2 tests:
7. Reverse offset: `A is +2,+3 from R`, `A is at 10,10`, `X is +0,+0 from R`
   -> `solve_part2` == `"8,7"`.
8. Reverse midpoint: `N is between R and P`, `R is at 0,0`, `P is at 4,6`,
   `N is between R and J`, `X is between J and R` -> J = (4,6), so X = `"2,3"`.
9. Reverse conflict: `A is +1,+1 from R`, `A is at 5,5`, `R is at 0,0`,
   `X is at 0,0` -> error.
10. Part 1 still gives [puzzle example removed] on the example, and `solve_part2` on the
    example errors, since it has no `X`.
11. Simultaneous equations that no single instruction can solve:
    `Z is at 0,0`, `Z is between X and Y`, `X is +2,+4 from Y` -> `"1,2"`.
12. Underdetermined: `X is between A and B`, `A is at 0,0` -> error.
13. Linear check on part 1: `linear_solve(EXAMPLE, "SHOVEL")` == ([puzzle example removed]).

## Self-test
- `cargo test`: all 6 unit tests in `common` pass.
- `cargo run --release` in `day07/` (with `input.txt` copied there) prints
  `[answer]` and a newline, nothing else. The built binary runs in about
  2 ms; `cargo run`, including the cargo check, takes about 0.4 s.
- Departures from the plan: the first draft assumed unique names, as the puzzle
  text says, and used a memoized DFS that rejected duplicates. On the real
  input this failed with `duplicate location FW`. A throwaway diagnostic found
  196 duplicated names: 190 defined twice and 6 three times. Every
  definition that resolves agrees (0 conflicts, no odd midpoints), and only
  233 names resolve at all. The design moved to fixpoint propagation, and
  tests 5 and 6 were added, red then green. The cycle-detection stack is gone,
  because propagation never fires a definition on a cycle.

### Part 2 self-test
- `cargo test`: all 13 unit tests in `common` pass (6 from part 1, 7 from part 2).
- `cargo run --release` in `day07/` prints `[answer]` and a newline, nothing
  else. The built binary runs in about 45 ms (two eliminations, one per
  prime); `cargo run` including the build check takes about 0.6 s. The binary
  now prints `solve_part2`.
- Departures from the plan: the first part 2 design was bidirectional
  propagation (`propagate_both`). On the real input it reached only 297 names,
  not `X`, and produced a half-integer midpoint at `PPG` through a reverse
  step. A throwaway diagnostic also ruled out a visual "X" in the plotted
  points and crossing midpoint pairs. A mod-p Gaussian elimination of the full
  system found it consistent (rank 811 over 915 unknowns, no contradictions),
  determining 615 names including `X` = [answer]. It also gives
  `SHOVEL` = [answer], which matches part 1. So the Part 2 section was
  rewritten to the linear-system design, `propagate_both` was removed, and
  tests 11–13 were added red, then green. Tests 7–10 still apply and pass.
