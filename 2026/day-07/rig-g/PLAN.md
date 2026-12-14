# Lava Flows

- `principle`: topological resolution of coordinate dependencies
- `category`: parsing

## Approach

Parse each line into a location definition (absolute position, relative offset, or midpoint). Resolve coordinates by starting from known absolute positions and iteratively computing derived locations whose dependencies are all resolved. Use a worklist/queue approach: when a location's dependencies become satisfied, compute its coordinates and add it to the queue.

## Input

Each line is one of:
- `X is at x,y` — absolute position
- `X is +dx,+dy from Y` — relative offset from another location
- `X is between Y and Z` — midpoint of two locations

Parsed into a `Location` struct with `name: String` and a `Definition` enum (`Absolute(i64, i64)`, `Relative(String, i64, i64)`, `Between(String, String)`).

## Data structures

- `HashMap<String, Location>` — all parsed definitions
- `HashMap<String, (i64, i64)>` — resolved coordinates
- `HashMap<String, Vec<String>>` — dependency graph (each location lists the names of locations it depends on)

## Algorithm

1. Parse all lines into the definition map.
2. Build dependency graph: for each non-absolute location, list the locations it depends on.
3. Seed the resolved map with all absolute locations.
4. Maintain a worklist of newly-resolved locations.
5. While worklist is non-empty:
   - Pop a location.
   - For each unresolved location that depends on it, check if all its dependencies are now resolved.
   - If yes, compute coordinates and add to resolved map and worklist.
6. Look up SHOVEL in the resolved map.

Cost: O(n²) worst case where n is number of locations, since each resolution step may scan all unresolved locations. With ~400 locations this is trivial.

## Edge cases

- A location may be defined multiple times (same name, different definitions) — use the first definition encountered.
- The dependency graph is a DAG (no cycles in valid input).
- SHOVEL itself may be defined with an absolute coordinate.

## Tests

- Example from puzzle: SHOVEL at [puzzle example removed]
- Self-test with real input: binary prints `[answer]` (coordinates only)

## Self-test

- `cargo test` — 1 test passed (example), 0 failed.
- `cargo build --release` — compiled cleanly, no warnings.
- `cargo run --release` — printed `[answer]` on real input.
- Build departed from plan: initial `strip_suffix` for "is at" was wrong (it's a mid-line pattern, not a suffix); fixed by using `find(" is at ")` instead.

## Part 2

- `principle_part2`: same topological resolution of coordinate dependencies
- `category_part2`: parsing

Part 2 asks for the coordinates of the location named `X` instead of `SHOVEL`.

### What changes

The resolution algorithm and data structures are identical. Only the lookup name changes:
instead of `resolved.get("SHOVEL")`, look up `resolved.get("X")`.

### Tests

- No new algorithmic tests needed; the existing `example` test covers the resolution logic.
- Self-test with real input: binary prints `X,<x>,<y>`.
