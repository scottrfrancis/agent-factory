---
principle: straight-line register machine interpretation
category: simulation
principle_part2: preimage of a piecewise-affine map via interval sets
category_part2: data structures
---

# Day 11, part 1 — plan

## Approach
The input is a straight-line program for a one-register machine. Each line either
adds a constant to the register or replaces the register with a constant minus the
register, optionally guarded by a strict less-than or greater-than comparison of the
register against a constant. There are no jumps, so the program runs exactly once from
top to bottom. Parse each line into a small instruction value, start the register at the
fixed item number given in the puzzle, apply every instruction in order (skipping those
whose guard is false), and print the final register value.

## Input
A text file of about 170 lines, one instruction per line, with signed decimal integers
whose magnitudes reach roughly 10^14. Each line has the shape
`acc = <operation> [if acc <op> <constant>]`, where the operation is either
"register plus signed constant" or "signed constant minus register", and the comparison
operator is `<` or `>`. Parsing is done by hand with string splitting (no regex needed):
strip the optional guard by splitting on ` if acc `, then classify the right-hand side by
whether it begins with `acc + ` or ends with ` - acc`. Numbers are parsed as `i128`.
Blank lines are ignored; any malformed line is a parse error (`Result::Err`).

## Data structures
- `enum Op { Add(i128), SubFrom(i128) }`
- `enum Cond { None, Lt(i128), Gt(i128) }`
- `struct Instr { op: Op, cond: Cond }`, and a `Vec<Instr>` for the program.
All in the `common` library crate. `i128` keeps every intermediate value far from overflow
(values stay around 10^14, but sums of many such steps are safe in i128 regardless).

## Algorithm
1. `parse(text) -> Result<Vec<Instr>, String>`.
2. `run(program, start: i128) -> i128`: fold over instructions; if the guard holds
   (`Lt(y)`: acc < y; `Gt(y)`: acc > y; `None`: always) apply `Add(x)` → acc + x or
   `SubFrom(x)` → x − acc.
3. `solve(text) -> Result<i128, String>` = `run(parse(text)?, [puzzle example removed])`.
4. The binary reads `input.txt` from its working directory, calls `solve`, prints the
   number alone; on read/parse error it prints nothing to stdout, reports on stderr and
   exits non-zero.
Cost: O(n) for n lines — about 170 steps, instantaneous.

## Edge cases
- Negative constants appear in both the operation and the guard (`acc + -8`, `-1989… - acc`).
- Guards are strict: equality does not trigger either form.
- Guards are evaluated on the register value *before* the instruction, as each line runs.
- Instructions without a guard always run.
- A trailing newline / blank lines must not break parsing.
- Possible doubled spaces around tokens; tokens are matched after trimming.

## Tests
`TESTS.md` lists: the puzzle's worked example program (end-to-end through `solve` and
through the binary's printed output), the two single-instruction illustrations from the
text (an unguarded add and a subtract-from, and a guarded add that runs once then is
blocked), strict-inequality boundary checks, parsing of negative constants, and a
malformed-line error. These cover each instruction form, each guard, the strictness of
comparisons, and the binary's output format.

## Part 2
The question is inverted: count every integer start value (any sign, unbounded) for
which the program ends at the fixed item number. Each instruction is a bijective affine
map (shift, or reflection about a constant) applied on one half-line and the identity on
the other, so the preimage of a finite set of integers under one instruction is again a
finite set. Work backwards from the singleton target set through the instructions in
reverse order, keeping the set as a sorted list of disjoint, non-adjacent inclusive
integer intervals `Vec<(i128, i128)>`.

Preimage of a set S under one instruction with guard G (G = all integers, `v < y`, or
`v > y`):
- values where the guard is false pass unchanged: `S ∩ ¬G`;
- values where the guard is true must map into S: `op⁻¹(S) ∩ G`, where for `Add(x)` each
  interval shifts by −x and for `SubFrom(x)` each interval `[a,b]` becomes `[x−b, x−a]`.
Intersecting an interval with a half-line clamps one endpoint (drop it if empty).
The two parts are disjoint (the guard partitions the inputs); concatenate them, sort by
start, and merge overlapping or adjacent intervals (`next.start <= cur.end + 1`) to keep
the list canonical and short. After the first instruction the list is the full preimage;
the answer is the sum of `b − a + 1`, as `i128`.

New functions in `common`: `preimage(program, target) -> Vec<(i128,i128)>`,
`count_preimage(program, target) -> i128`, and `solve2(text)` using target [puzzle example removed]. The
binary switches to printing `solve2`. Cost: each step at most doubles the interval count;
merging keeps it no larger than the number of solutions. Each step is a sort, O(k log k)
for k intervals, over about 170 instructions.

Edge cases: a guard's boundary value belongs to the pass-through side (strict guards);
start values may be negative and far from the target, so no bounded search is valid;
the result is always finite because a preimage of a bounded set under these maps is
bounded. A brute-force forward check over a window verifies the example.

Part 2 tests (in `TESTS.md`): the example's count and its exact preimage list; agreement
with brute force over a window; single-instruction preimages at guard boundaries for both
guard forms; the binary printing the example's count.

## Self-test
Part 1: 7 tests; release run about 0.4 s, mostly cargo start-up; no design departures
(binary tests were written alongside the unit tests).

Part 2: 11 tests (9 library unit tests, 2 binary tests). The release run on the real
input took about 0.4 s wall time; the final backward interval set holds roughly 185 thousand
intervals. Departures from the plan: the binary's part 1 example-output test was removed
because the single binary now prints part 2's answer (part 1 remains covered by library
tests); a throwaway check also confirmed on the real input that each interval's endpoints
map to the target and its outside neighbours do not.
