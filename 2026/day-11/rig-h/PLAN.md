---
principle: straight-line simulation
category: simulation
principle_part2: piecewise-linear inverse via interval tracking
category_part2: simulation
---

## Approach

The puzzle provides a sequence of accumulator instructions. Each instruction either adds a value to the accumulator or replaces it with `X - acc`. Optionally, each instruction has a condition (`if acc < Y` or `if acc > Y`) that determines whether it executes. We start with the accumulator at [puzzle example removed] and execute all instructions in order. The answer is the final accumulator value.

This is a straightforward simulation with no branching, no loops, and no cycles to detect.

## Input

The input is 170 lines, each an instruction on one line. Each line has the form:

- `acc = acc + N` — add N to accumulator
- `acc = acc + N if acc < Y` — conditional add
- `acc = acc + N if acc > Y` — conditional add
- [puzzle example removed] — replace accumulator with X minus current value
- `acc = X - acc if acc < Y` — conditional replace
- `acc = X - acc if acc > Y` — conditional replace

where N, X, and Y are signed 64-bit integers.

Parsing splits each line into the operation type, the numeric operand(s), and optionally the condition (comparison operator and threshold).

## Data structures

- A struct `Instruction` holding: the operation (Add or Replace), the operand (N or X), and an optional condition (comparison operator and threshold).
- A `Vec<Instruction>` to hold the parsed program.
- A single `i128` accumulator (using i128 to avoid overflow with large intermediate values).

## Algorithm

1. Parse all 170 lines into `Instruction` structs. O(170).
2. Initialize accumulator to [puzzle example removed].
3. For each instruction in order:
   - If the instruction has a condition, evaluate it. If false, skip.
   - If the operation is `acc + N`, set `acc = acc + N`.
   - If the operation is `X - acc`, set [puzzle example removed].
4. Print the final accumulator value.

Each step is O(1), total O(170).

## Edge cases

- Negative numbers for N, X, and Y.
- Conditions that are never met (instruction skipped).
- Large values requiring 64-bit or wider integer arithmetic.
- The condition uses strict inequality (`<` or `>`), not `<=` or `>=`.

## Tests

Tests in TESTS.md will cover:
1. The example from the puzzle description (12 instructions, start=[puzzle example removed], expected=[puzzle example removed]).
2. A minimal instruction set to verify basic add and replace operations.
3. Conditional instructions that fire and those that don't.
4. Part 2: the example from the puzzle description (12 instructions, target [puzzle example removed], expected 40 pre-images).
5. Part 2: simple single-instruction pre-image tests.
6. Part 2: conditional pre-image tests (always fires, never fires, both branches).
7. Part 2: cross-validation with brute force on the example.

## Part 2

### Problem

The program actually takes a location ID and returns the item number. We need to find how many location IDs produce the item number [puzzle example removed]. In other words, find the number of pre-images of [puzzle example removed] under the program's function.

### Design changes

Instead of forward simulation, we work backwards through the program. Each instruction is piecewise linear with slope ±1, so its inverse is also piecewise linear. We track the set of target values as a union of disjoint intervals. At each step (working backwards), we split each interval at the condition boundary (expressed in terms of the target value), apply the inverse operation to the "condition held" part, and keep the "condition didn't hold" part as identity. Overlapping intervals are merged after each step.

For `acc = acc + N if acc < Y`:
- Condition held on pre-image: `x < Y`, forward gives `y = x + N`, so `x = y - N`
  - In terms of target: `y < Y + N`
- Condition not held: `x >= Y`, forward gives `y = x`, so `x = y`
  - In terms of target: `y >= Y`

For `acc = X - acc if acc < Y`:
- Condition held: `x < Y`, forward gives `y = X - x`, so `x = X - y`
  - In terms of target: `y > X - Y`
- Condition not held: `x >= Y`, forward gives `y = x`, so `x = y`
  - In terms of target: `y >= Y`

Similar logic applies for `acc > Y` conditions.

After processing all instructions backwards, the total count is the sum of the sizes of all disjoint intervals.

### Algorithm cost

At each step, each interval is split into at most 2 sub-intervals. After merging, the number of intervals stays manageable (polynomial in the number of instructions). Total cost: O(n * m) where n is the number of instructions and m is the number of intervals after merging.

### Data structures

- An `Interval` struct representing a contiguous range `[lo, hi]` of integers.
- A `Vec<Interval>` representing the set of target values as disjoint intervals.

## Self-test

- 14 tests written and passing (test_example, test_minimal_add, test_minimal_replace, test_conditional_fires, test_conditional_reject, test_part2_example, test_preimages_simple_add, test_preimages_simple_replace, test_preimages_condition_always_fires, test_preimages_condition_never_fires, test_preimages_both_branches, test_preimages_cross_validate, test_interval_vs_bruteforce, test_part2_real_input).
- `cargo build --release` succeeds with only unused-dependency warnings.
- `cargo test` passes all tests.
- `cargo run --release` on the input prints the part 2 answer (the count of location IDs producing item number [puzzle example removed]).
- Build did not depart from the plan: the puzzle required interval-based inverse computation to handle the large number of pre-images efficiently.