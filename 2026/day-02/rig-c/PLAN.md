---
principle: modular arithmetic on a cyclic pattern (next-occurrence step in Z/6)
category: simulation
principle_part2: greedy selection — repeatedly spend the remaining colour with the largest step
category_part2: sorting and selection
---

# Day 2: Fulminating Farmland (part 1)

## Approach

The waypoint strip is the infinite periodic word [puzzle example removed] repeated, so a waypoint's
identity is fully determined by its index modulo 6: index `i` has colour `i % 6`
with `r=0, o=1, y=2, g=3, b=4, v=5`. The robot's state is therefore just the colour
index of the waypoint it is standing on (it starts on `r`, index 0). From a waypoint
of colour `c`, the next waypoint of colour `t` lies `d = (t - c) mod 6` steps ahead,
except when `t == c` where the *next* waypoint of that colour is a full period away,
`d = 6`. So each instruction is an O(1) arithmetic update — `pos += d`, `c = t` — and
the answer is the sum of the step sizes over the whole program. We never build the
waypoint strip; we simulate the program directly on the residue.

## Input

The input is a single line of 950 characters, one instruction per character, drawn
from `r`, `o`, `y`, `g`, `b`, `v`, followed by a trailing newline. The binary reads
`input.txt` from its working directory to a `String`, strips ASCII whitespace
(spaces, tabs, `\r`, `\n`) so a trailing newline or accidental wrapping is harmless,
and passes the remaining byte slice to the library. Each byte is mapped through a
small lookup to a `u8` colour index in `0..6`; an unknown byte is a parse error
(`ParseError` with the offending byte and its offset), which the binary reports on
stderr and exits non-zero. The library's public entry point takes the program as a
parameter, `pub fn travel_distance(program: &str) -> Result<u64, ParseError>`,
because every puzzle example is a different program from the real input.

## Data structures

- The program: the raw `String` read from disk, then iterated as bytes; no copy of
  the whole program is needed beyond the string itself.
- Robot state: `pos: u64` (absolute index in the waypoint strip, the running total
  distance travelled) and `colour: u8` (`pos % 6`, kept in a variable for clarity).
- `ParseError { byte: u8, offset: usize }` for malformed input.

Everything is scalar; nothing grows with the input except the program string itself.

## Algorithm

1. Read `input.txt`, strip whitespace, giving `program`.
2. `total = 0u64; colour = 0u8` (red).
3. For each byte `b` of `program`, in order:
   1. `target = colour_index(b)?` — `r→0, o→1, y→2, g→3, b→4, v→5`.
   2. `step = (target + 6 - colour) % 6; if step == 0 { step = 6 }`.
   3. `total += step; colour = target`.
4. Return `total`.

Cost: `O(n)` time and `O(1)` extra space, with `n = 950` instructions and at most
`6n = 5700` total distance, so a `u64` accumulator is far more than enough (a `u32`
would be too). The handful of arithmetic ops per instruction run in well under a
millisecond.

## Edge cases

- A colour instruction equal to the colour the robot is standing on moves it a full
  period, `6`, not `0`: the robot always goes to the *next* waypoint of that colour
  (puzzle: "`r` [from a red waypoint] would cause it to travel a distance of `6`";
  example [puzzle example removed] → `35 = 5 + 5*6`).
- Empty program (only whitespace in the file) → distance `0`.
- Trailing newline / `\r\n` / any whitespace inside the file → ignored, since only
  [puzzle example removed] characters are meaningful.
- First instruction taken from red: e.g. `o` → 1, `r` → 6, `v` → 5.
- Characters outside [puzzle example removed] (other than whitespace) → `ParseError`, not a silent
  skip.
- The real input happens to contain no `g` instructions; that is incidental
  and must not be assumed.

## Tests

All in the `common` crate, calling `travel_distance` (the function that takes the
program parameter); the binary calls the same function with the real program from
`input.txt`.

| test | input | expected |
| --- | --- | --- |
| `example_obbvb` | [puzzle example removed] | `16` |
| `example_roygbv` | [puzzle example removed] | `11` |
| `example_vbgyor` | [puzzle example removed] | `30` |
| `example_vvvvvv` | [puzzle example removed] | `35` |
| `empty_program_travels_nowhere` | `` (empty string) | `0` |
| `single_repeat_of_current_colour_is_a_full_period` | `r` | `6` |
| `single_step_forward` | `o` | `1` |
| `whitespace_is_stripped` | `"obbvb\n"` | `16` |
| `invalid_instruction_reports_error` | `roxyb` | `Err` at offset 2 (`x`) |

Built test-first: write each test, run `cargo test` and watch it fail against the
stubbed implementation, then implement `travel_distance` to turn them green.

## Part 2

The keyboard can only *rearrange* the program: the multiset of colours is fixed, and
the trick is that at every move the robot should get the instruction that moves it
furthest among the instructions still unused. Answer: the total distance of that
rearranged program.

### Approach

Nothing about the physics changes — a move from colour `c` to colour `t` still costs
`(t - c) mod 6`, read as `6` when it comes out `0` — so part 1's step function is
reused verbatim. What changes is how the instruction is chosen. Only the *counts*
of the six colours matter, not their order, so the state is a 6-element count vector
plus the current colour. From colour `c`, the six possible targets have pairwise
different step sizes: step `d ∈ {1..6}` corresponds bijectively to target
`(c + d) mod 6` (with `d = 6` landing back on `c`). Because that map is a bijection,
for a given standing colour there is a strict total order over the six colours by
distance — `c` (6), `c+5` (5), `c+4` (4), `c+3` (3), `c+2` (2), `c+1` (1), all
arithmetic mod 6 — and **no ties are possible**, so the greedy rule is deterministic
and needs no tie-breaking: scan `d` from `6` down to `1`, take the first colour
`(c + d) mod 6` whose count is still positive, spend one copy and stand on it — that
move covers `d` by construction. No search, no dynamic programming: the greedy choice
is forced, so the whole rearrangement is a single `O(n)` pass.

To keep part 1's code in the loop as a cross-check, the new library entry point is
split in two: `rearrange(program) -> Result<String, ParseError>` produces the
rearranged program itself (the puzzle quotes it for two examples), and
`rearranged_distance(program) -> Result<u64, ParseError>` is just
`travel_distance(&rearrange(program)?)`. The binary calls `rearranged_distance`.

### Input

Identical to part 1: the same single line of 950 [puzzle example removed] characters read from
`input.txt`, ASCII-whitespace stripped, each byte mapped to a colour index in
`0..6` with `ParseError { byte, offset }` on anything else. `rearrange` parses in a
first pass into the count vector (`[u32; 6]`) and remembers the length; offsets in
errors are again after whitespace stripping, and errors are reported before any
instruction is spent, so an invalid program never produces a partial answer.

### Data structures

- `counts: [u32; 6]` — remaining unused instructions per colour index; the only
  bookkeeping the greedy needs, since the arrangement of the leftovers is irrelevant.
- `colour: u8` — the colour the robot stands on (`0` at the start), updated to the
  target each move.
- `out: String` with the capacity of the program — the rearranged program emitted by
  `rearrange`, one colour letter per move; part 1's `travel_distance` then scores it.

All scalar/fixed size apart from the output string, which is exactly as long as the
input.

### Algorithm

1. Parse: for each non-whitespace byte, `counts[colour_index(byte)?] += 1`,
   `length += 1`.
2. `colour = 0` (red), `out = String::with_capacity(length)`.
3. Repeat `length` times:
   1. `step = the largest d in 6..=1 with counts[(colour + d) % 6] > 0` — one of the
      six always qualifies while instructions remain, since the counts still sum to
      the number of moves left.
   2. `target = (colour + step) % 6`; `counts[target] -= 1`; `out.push(letter(target))`;
      `colour = target`.
4. `rearranged_distance = travel_distance(&out)` — the part-1 residue walk over the
   rearranged program.

Cost: `O(6n)` comparisons and `O(n)` time overall, with `n = 950`; at most 6
count-vector probes per move, so microseconds. Space `O(n)` for the output string
(`O(1)` besides it). The total is at most `6n = 5700`, so `u64` is ample.

### Edge cases

- Empty program → `rearrange` gives `""`, distance `0`.
- A program of one colour is unchangeable: [puzzle example removed] rearranges to [puzzle example removed], and the
  answer equals part 1's (`35`): the first move is `5`, not `6`, because the robot
  starts on red, then every move is a full period.
- No ties, ever: the six colours give the six distinct distances `1..=6` from any
  standing colour, so "the instruction that moves furthest" is always unique.
- The first move is measured from red: e.g. from `rybryb` the first instruction is
  `r` (6), and with only `v` left it is `v` (5).
- Exhausting a colour just skips its distance in the next scan (the `rybryb`
  walkthrough: after the two `r`s the best left is `b` at 4, not `y` at 2).
- Greedy is per-move, so a colour may be worth spending early even when it is also
  the best colour later (`rybryb` spends both `b`s before any `y`).
- Whitespace inside or after the program is ignored, and both the plain and the
  rearranged program must be permutations of each other (same counts).
- Invalid byte → same `ParseError`, propagated by `rearranged_distance`.
- The real input contains no `g` instructions; the count for `g` simply stays 0 and
  is never chosen. Nothing may assume that (tests use programs containing `g`).

### Tests

All in the `common` crate. `rearranged_distance` takes the program parameter and is
the function the examples are tested through; `rearrange` is additionally checked
where the puzzle names the rearranged program.

| test | input | expected |
| --- | --- | --- |
| `rearranged_rybryb` | `rybryb` | `32` |
| `rearrange_rybryb_program` | `rybryb` | `"rrbbyy"` |
| `rearranged_vrvbvg` | [puzzle example removed] | `33` |
| `rearrange_vrvbvg_program` | [puzzle example removed] | `"rvvvbg"` |
| `rearranged_groovyyoyo` | [puzzle example removed] | `55` |
| `rearranged_roygbv_thrice` | [puzzle example removed] | [puzzle example removed] |
| `rearranging_one_colour_changes_nothing` | [puzzle example removed] | `35` (and `"vvvvvv"`) |
| `rearranged_is_a_permutation` | [puzzle example removed], [puzzle example removed] | sorted output == sorted input |
| `rearranged_never_shorter_than_written` | [puzzle example removed], [puzzle example removed], [puzzle example removed], `rybryb` | `rearranged_distance ≥ travel_distance` |
| `empty_program_rearranges_to_nothing` | `` (empty string) | `""`, `0` |
| `whitespace_is_stripped_when_rearranging` | `"  ryb ryb\n"` | `32` |
| `invalid_instruction_rejects_rearranging` | `roxyb` | `Err` at offset 2 (`x`) |

Built test-first: add these tests against stubs (`rearrange` → `Ok(String::new())`,
`rearranged_distance` → `Ok(0)`), run `cargo test` and watch them fail, then
implement the greedy selection to turn them green. Part 1's nine tests must stay
green unchanged.

## Self-test

Workspace layout: `/work/Cargo.toml` (workspace) with the library in `common/src/lib.rs`
(`travel_distance`, `ParseError`) and the single binary in `day02/src/main.rs`, which
reads `input.txt` from its working directory and prints only the answer. The puzzle
input was copied to `/work/input.txt` (950 instructions, one line).

- Red: with `travel_distance` stubbed to `Err(ParseError { byte: 0, offset: 0 })`,
  `cargo test --offline` gave `test result: FAILED. 0 passed; 9 failed` — every
  `PLAN.md` test, including `invalid_instruction_reports_error` (right kind of error,
  wrong byte/offset).
- Green: after implementing the modular step, `cargo test --offline` gave
  `test result: ok. 9 passed; 0 failed` for `common`, plus empty runs for the binary
  and doc tests; `cargo build --offline --all-targets` is warning-free.
- Real input: `time cargo run --release --offline` from `/work` printed exactly
  `[answer]` (stdout is 5 bytes, `[answer]\n`, answer alone; all cargo chatter on stderr),
  exit code 0, wall clock `0.145s` including process start (the computation itself is
  well under a millisecond over 950 instructions).
- Cross-check with an algorithm independent of the residue arithmetic — a real
  character-by-character scan for the next occurrence over an explicitly built
  [puzzle example removed]-repeated strip of 12 000 waypoints (`awk` over `/puzzle/input.txt`) —
  gives `instructions: 950`, distance `[answer]`, final index `[answer]`. Agrees.

Departures from the plan: none of substance. Two notes. (1) The `ParseError.offset`
is the offset *after* whitespace stripping, as documented, so offsets do not shift
when the input wraps or has a trailing newline. (2) No external crates are used —
`itertools`, `regex` and `rustc-hash` are available but an `O(n)` residue walk needs
none, so `common` has an empty dependency list.

## Self-test (part 2)

- Red: with `rearrange` stubbed to `Ok(String::new())` and `rearranged_distance` to
  `Ok(0)`, `cargo test --offline` gave
  `test result: FAILED. 10 passed; 11 failed` — eleven of the twelve part-2 tests
  of `PLAN.md`; only `empty_program_rearranges_to_nothing` passed, which the stub
  already satisfies. Part 1's nine tests stayed green throughout.
- Green: after the greedy selection, `cargo test --offline` gave
  `test result: ok. 21 passed; 0 failed` for `common` (9 part-1 + 12 part-2), plus
  empty runs for the binary and doc tests; `cargo build --offline --all-targets` is
  warning-free.
- Real input: `cargo run --release --offline` from `/work` printed exactly `[answer]`
  (stdout is 5 bytes, `[answer]\n` — the answer alone, all cargo chatter on stderr),
  exit 0, wall clock `0.173s` including cargo/process start; the bare
  `./target/release/day02` runs in `0.001s`. Part 1's `travel_distance` on the same
  input still gives `[answer]`, so the rearrangement gains `2113`.
- Sanity bound: 950 moves at most 6 each is `5700`, and `[answer]` is `5700 - 5`.
  Independently, an `awk` re-implementation written the other way round — argmax
  over the six target colours using `(t - c + 6) % 6` (0 read as 6) instead of
  scanning step sizes `6..=1` downwards — also prints `[answer]`, and reports the
  rearranged program as five runs, `r^244 v^134 b^243 y^176 o^153` (counts match
  `uniq -c`: `b=243, o=153, r=244, v=134, y=176`, no `g`). The five units of loss
  are the four colour switches `r→v` (1), `v→b` (1), `b→y` (2), `y→o` (1), and
  since the losses of any rearrangement telescope to ≡ 5 (mod 6), `[answer]` is also
  the best achievable distance, not merely the greedy one.

Departures from the plan: two cosmetic ones. (1) `common` gained
`const PERIOD: usize = 6` and a `colour_letter` helper, used by `rearrange`; part
1's `travel_distance` still spells the modulus `6` literally, so its code and tests
are untouched. (2) `rearranged_distance` scores the rearranged program through part
1's `travel_distance` instead of summing the step sizes it already computed while
choosing — an extra `O(n)` pass over a 950-byte string, kept deliberately so that
the part-2 answer is produced by the already-verified part-1 walker.
