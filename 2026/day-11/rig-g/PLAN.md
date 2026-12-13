## Plan

### Puzzle
Parse a simple assembly-like language with one accumulator register. Instructions are either `acc = acc + X` or `acc = X - acc`, optionally followed by a condition `if acc < Y` or `if acc > Y`. Starting accumulator value is 2026. Execute all instructions top-to-bottom. Output the final accumulator value.

### Input
~180 lines of instructions, each on its own line. Values are 64-bit integers (some large, fit in i64).

### Data structures
- Vector of parsed instruction structs (op type, operand, optional condition).

### Algorithm
1. Parse each line into an instruction.
2. Initialize `acc = 2026`.
3. Execute each instruction in order, checking conditions before applying.
4. Print final accumulator.

### Edge cases
- Conditions that are never met (instruction skipped).
- Large integer values (use i64).
- `acc = acc + X` where X can be negative.
- `acc = X - acc` flips the sign and adds X.

### Tests
- Example from puzzle: item 2026 → 3545.
- Binary test: run on example input, compare output.

### Self-test
4 tests passed, build clean, binary outputs `[answer]` on real input. Build took ~0.5s, tests ~0.5s. No departures from plan.

### Part 2

**Puzzle:** Find how many different starting values (location IDs) produce a final accumulator of 2026.

**Approach:** Work backwards through the program. Each instruction is a piecewise affine function (slope ±1). The preimage of an interval under an affine map is an interval. The conditional branches split intervals at thresholds. Represent the set of valid preimages as a sorted union of disjoint intervals. Start with `{2026}` and apply reverse transformations for each instruction (in reverse order). Count total integers in the final interval set.

**principle_part2:** interval arithmetic; piecewise affine inverse functions
**category_part2:** constraint solving

**Input:** Same as part 1. Target final value is 2026.

**Data structures:** Same instruction list, plus interval set (sorted, non-overlapping `(i128, i128)` pairs representing inclusive intervals).

**Algorithm:**
1. Parse program (same as part 1).
2. Start with target set `{[2026, 2026]}`.
3. For each instruction in reverse order:
   - Compute preimage of current target set under the instruction's inverse.
   - For unconditioned `acc = acc + X`: shift all intervals by `-X`.
   - For unconditioned `acc = X - acc`: negate and shift: `[a,b] → [X-b, X-a]`.
   - For conditioned instructions: split the preimage into those where the condition held and those where it didn't, then take the union.
   - Merge overlapping/adjacent intervals.
4. Sum the lengths of all intervals in the final set.

**Edge cases:** Intervals can be very large (values in input are up to ~10^14). Use i128. Intervals may merge after each step.

**Tests:** Example from puzzle: 40 preimages of 2026. Binary test: run on example input, compare output `40`.
