//! Shared library for the Advent of Code 2026 day 12 puzzle.
//!
//! The schematic describes a set of room types. A type has a template (a square grid of room
//! names) and a deployment diagram (a square grid of wall and floor cells). The map is built by
//! repeatedly substituting each cell of a grid of names with that name's template, then
//! replacing every remaining name with its deployment diagram.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};

/// A wall cell in a deployed map.
pub const WALL: u8 = 0;
/// A floor cell in a deployed map.
pub const FLOOR: u8 = 1;
/// The name of the room type the puzzle starts from.
pub const START: char = 'T';

/// One room type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    pub name: char,
    /// The template: a square grid of room names.
    pub template: Vec<Vec<char>>,
    /// The deployment diagram: a square grid of [`WALL`] and [`FLOOR`] cells.
    pub deployment: Vec<Vec<u8>>,
}

/// A parsed schematic.
#[derive(Clone, Debug)]
pub struct Schematic {
    pub rooms: Vec<Room>,
    index: HashMap<char, usize>,
    pub start: char,
}

impl Schematic {
    /// Parses a schematic, rejecting malformed input.
    pub fn parse(text: &str) -> Result<Schematic, String> {
        let mut blocks: Vec<(char, Vec<&str>)> = Vec::new();
        let mut current: Option<(char, Vec<&str>)> = None;
        for line in text.lines() {
            if let Some(name) = header_name(line) {
                if let Some(finished) = current.take() {
                    blocks.push(finished);
                }
                current = Some((name, Vec::new()));
            } else if !line.trim().is_empty() {
                match current.as_mut() {
                    Some((_, block)) => block.push(line),
                    None => return Err("content before the first room header".to_string()),
                }
            }
        }
        if let Some(finished) = current.take() {
            blocks.push(finished);
        }
        if blocks.is_empty() {
            return Err("the schematic defines no room".to_string());
        }

        let side = blocks[0].1.len() / 2;
        if side == 0 || blocks[0].1.len() % 2 != 0 {
            return Err("the first room's diagrams are not two equal squares".to_string());
        }
        for (name, block) in &blocks {
            if block.len() != 2 * side {
                return Err(format!("room {} does not have two {}x{} diagrams", name, side, side));
            }
            for line in block {
                if line.chars().count() != side {
                    return Err(format!("a diagram row of room {} is not {} cells wide", name, side));
                }
            }
        }

        let mut rooms = Vec::with_capacity(blocks.len());
        for (name, block) in &blocks {
            let template: Vec<Vec<char>> = block[..side]
                .iter()
                .map(|line| line.chars().collect())
                .collect();
            let mut deployment: Vec<Vec<u8>> = Vec::with_capacity(side);
            for line in &block[side..] {
                let mut row = Vec::with_capacity(side);
                for symbol in line.chars() {
                    match symbol {
                        '#' => row.push(WALL),
                        '.' => row.push(FLOOR),
                        other => {
                            return Err(format!("room {} deploys an unknown symbol {:?}", name, other))
                        }
                    }
                }
                deployment.push(row);
            }
            rooms.push(Room { name: *name, template, deployment });
        }

        let mut index = HashMap::new();
        for (position, room) in rooms.iter().enumerate() {
            if index.insert(room.name, position).is_some() {
                return Err(format!("room {} is defined twice", room.name));
            }
        }
        for room in &rooms {
            for row in &room.template {
                for &name in row {
                    if !index.contains_key(&name) {
                        return Err(format!("room {} names the undefined room {}", room.name, name));
                    }
                }
            }
        }

        Ok(Schematic { rooms, index, start: START })
    }

    /// The room with the given name.
    pub fn room(&self, name: char) -> &Room {
        &self.rooms[self.index[&name]]
    }
}

/// The room name in a header line, or `None` if the line is not a header.
fn header_name(line: &str) -> Option<char> {
    let trimmed = line.trim_end();
    let prefix = "Room \"";
    if !trimmed.starts_with(prefix) || !trimmed.ends_with("\":") {
        return None;
    }
    let inner = &trimmed[prefix.len()..trimmed.len() - 2];
    let mut characters = inner.chars();
    let name = characters.next()?;
    if characters.next().is_some() {
        return None;
    }
    Some(name)
}

/// One substitution round: every name in `names` is replaced by that room's template.
pub fn substitute(names: &[Vec<char>], schematic: &Schematic) -> Vec<Vec<char>> {
    let side = schematic.rooms[0].template.len();
    let mut expanded: Vec<Vec<char>> = Vec::with_capacity(names.len() * side);
    for row in names {
        let mut block: Vec<Vec<char>> = vec![Vec::with_capacity(row.len() * side); side];
        for &name in row {
            let room = schematic.room(name);
            for (row_index, template_row) in room.template.iter().enumerate() {
                block[row_index].extend_from_slice(template_row);
            }
        }
        expanded.extend(block);
    }
    expanded
}

/// The grid of names obtained from the starting template after `rounds` substitutions.
pub fn expand(schematic: &Schematic, rounds: usize) -> Vec<Vec<char>> {
    let mut names = schematic.room(schematic.start).template.clone();
    for _ in 0..rounds {
        names = substitute(&names, schematic);
    }
    names
}

/// The deployed map: every name is replaced by its deployment diagram.
pub fn deploy(names: &[Vec<char>], schematic: &Schematic) -> Vec<Vec<u8>> {
    let side = schematic.rooms[0].deployment.len();
    let mut grid: Vec<Vec<u8>> = Vec::with_capacity(names.len() * side);
    for row in names {
        let mut block: Vec<Vec<u8>> = vec![Vec::with_capacity(row.len() * side); side];
        for &name in row {
            let room = schematic.room(name);
            for (row_index, deployment_row) in room.deployment.iter().enumerate() {
                block[row_index].extend_from_slice(deployment_row);
            }
        }
        grid.extend(block);
    }
    grid
}

/// A plain breadth-first search over a materialised map: the fewest steps from any floor cell
/// in the leftmost column to any floor cell in the rightmost column.
///
/// This is the reference the dynamic program is checked against; it is far too slow and too
/// hungry for the real map.
pub fn reference_answer(grid: &[Vec<u8>]) -> Option<u64> {
    let height = grid.len();
    if height == 0 || grid[0].is_empty() {
        return None;
    }
    let width = grid[0].len();
    let mut distance = vec![u32::MAX; height * width];
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    for row in 0..height {
        if grid[row][0] == FLOOR {
            distance[row * width] = 0;
            queue.push_back((row, 0));
        }
    }
    let mut best = u32::MAX;
    while let Some((row, column)) = queue.pop_front() {
        let steps = distance[row * width + column];
        if steps >= best {
            continue;
        }
        if column + 1 == width && steps < best {
            best = steps;
        }
        for (next_row, next_column) in [
            (row + 1, column),
            (row.wrapping_sub(1), column),
            (row, column + 1),
            (row, column.wrapping_sub(1)),
        ] {
            if next_row < height && next_column < width && grid[next_row][next_column] == FLOOR {
                let next_steps = steps + 1;
                let cell = next_row * width + next_column;
                if next_steps < distance[cell] {
                    distance[cell] = next_steps;
                    queue.push_back((next_row, next_column));
                }
            }
        }
    }
    if best == u32::MAX {
        None
    } else {
        Some(best as u64)
    }
}

/// One of the four sides of a square block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    North,
    East,
    South,
    West,
}

/// An opening on the boundary of a block, at a given offset along its side.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Door {
    pub side: Side,
    pub offset: u64,
}

/// The summary of one block at one level of the substitution hierarchy: the openings on its
/// boundary that a path can use, grouped by connectivity through the block, with the distance
/// inside the block between every pair of openings in a group.
///
/// An opening that is not connected through the block to another opening is a dead end and is
/// absent: no path can enter the block there and leave again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Portal {
    pub doors: Vec<Door>,
    /// Groups of indices into [`Portal::doors`]; every group holds at least two openings.
    pub groups: Vec<Vec<usize>>,
    /// For each group, its matrix of distances through the block, indexed by position in the
    /// group.
    pub dist: Vec<Vec<Vec<u64>>>,
}

/// The cell a boundary opening occupies.
fn door_cell(door: &Door, side: usize) -> (usize, usize) {
    match door.side {
        Side::North => (0, door.offset as usize),
        Side::South => (side - 1, door.offset as usize),
        Side::West => (door.offset as usize, 0),
        Side::East => (door.offset as usize, side - 1),
    }
}

/// The portal structure of a block, computed directly from its materialised map.
pub fn portal_from_grid(grid: &[Vec<u8>]) -> Portal {
    let side = grid.len();
    let mut doors: Vec<Door> = Vec::new();
    for column in 0..side {
        if grid[0][column] == FLOOR {
            doors.push(Door { side: Side::North, offset: column as u64 });
        }
        if grid[side - 1][column] == FLOOR {
            doors.push(Door { side: Side::South, offset: column as u64 });
        }
    }
    for row in 0..side {
        if grid[row][0] == FLOOR {
            doors.push(Door { side: Side::West, offset: row as u64 });
        }
        if grid[row][side - 1] == FLOOR {
            doors.push(Door { side: Side::East, offset: row as u64 });
        }
    }

    // Label the connected components of floor cells.
    let mut component = vec![u32::MAX; side * side];
    let mut component_count = 0u32;
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    for row in 0..side {
        for column in 0..side {
            if grid[row][column] != FLOOR || component[row * side + column] != u32::MAX {
                continue;
            }
            component[row * side + column] = component_count;
            queue.push_back((row, column));
            while let Some((current_row, current_column)) = queue.pop_front() {
                for (next_row, next_column) in [
                    (current_row + 1, current_column),
                    (current_row.wrapping_sub(1), current_column),
                    (current_row, current_column + 1),
                    (current_row, current_column.wrapping_sub(1)),
                ] {
                    if next_row < side
                        && next_column < side
                        && grid[next_row][next_column] == FLOOR
                        && component[next_row * side + next_column] == u32::MAX
                    {
                        component[next_row * side + next_column] = component_count;
                        queue.push_back((next_row, next_column));
                    }
                }
            }
            component_count += 1;
        }
    }

    // Count the openings in every component.
    let mut openings_per_component = vec![0usize; component_count as usize];
    for door in &doors {
        let (row, column) = door_cell(door, side);
        openings_per_component[component[row * side + column] as usize] += 1;
    }

    let mut portal = Portal::default();
    for component_index in 0..component_count {
        let members: Vec<usize> = (0..doors.len())
            .filter(|&door_index| {
                let (row, column) = door_cell(&doors[door_index], side);
                component[row * side + column] == component_index
            })
            .collect();
        if members.len() < 2 {
            continue;
        }
        let mut matrix = vec![vec![0u64; members.len()]; members.len()];
        for (a, &door_a) in members.iter().enumerate() {
            let (row, column) = door_cell(&doors[door_a], side);
            let distance = bfs_distances(grid, row, column);
            for (b, &door_b) in members.iter().enumerate() {
                if a != b {
                    let (other_row, other_column) = door_cell(&doors[door_b], side);
                    matrix[a][b] = distance[other_row * side + other_column];
                }
            }
        }
        let group: Vec<usize> = members.iter().map(|&member| {
            portal.doors.push(doors[member].clone());
            portal.doors.len() - 1
        }).collect();
        portal.groups.push(group);
        portal.dist.push(matrix);
    }
    portal
}

/// Distances from one floor cell to every floor cell of a materialised map.
fn bfs_distances(grid: &[Vec<u8>], row: usize, column: usize) -> Vec<u64> {
    let side = grid.len();
    let mut distance = vec![u64::MAX; side * side];
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    distance[row * side + column] = 0;
    queue.push_back((row, column));
    while let Some((current_row, current_column)) = queue.pop_front() {
        let steps = distance[current_row * side + current_column];
        for (next_row, next_column) in [
            (current_row + 1, current_column),
            (current_row.wrapping_sub(1), current_column),
            (current_row, current_column + 1),
            (current_row, current_column.wrapping_sub(1)),
        ] {
            if next_row < side && next_column < side && grid[next_row][next_column] == FLOOR {
                let cell = next_row * side + next_column;
                if distance[cell] == u64::MAX {
                    distance[cell] = steps + 1;
                    queue.push_back((next_row, next_column));
                }
            }
        }
    }
    distance
}

/// The portal structure of one more substitution level, for the room whose template is given.
///
/// `sub_side` is the side length in cells of one sub-block, that is of a block at the level the
/// given portal structures describe.
fn compose(template: &[Vec<char>], portals: &[Portal], schematic: &Schematic, sub_side: usize) -> Portal {
    let blocks = template.len();

    // One graph node per surviving opening of each sub-block.
    let mut node_of: Vec<Vec<Vec<usize>>> = Vec::with_capacity(blocks);
    let mut adjacency: Vec<Vec<(usize, u64)>> = Vec::new();
    for row in 0..blocks {
        let mut per_row = Vec::with_capacity(blocks);
        for column in 0..blocks {
            let room_index = schematic.index[&template[row][column]];
            let mut ids = Vec::with_capacity(portals[room_index].doors.len());
            for _ in 0..portals[room_index].doors.len() {
                ids.push(adjacency.len());
                adjacency.push(Vec::new());
            }
            per_row.push(ids);
        }
        node_of.push(per_row);
    }

    // Openings joined through a sub-block, and openings joined across two neighbouring
    // sub-blocks.
    for row in 0..blocks {
        for column in 0..blocks {
            let room_index = schematic.index[&template[row][column]];
            let portal = &portals[room_index];
            for (group_index, group) in portal.groups.iter().enumerate() {
                for (a, &door_a) in group.iter().enumerate() {
                    for (b, &door_b) in group.iter().enumerate() {
                        if a != b {
                            let from = node_of[row][column][door_a];
                            let to = node_of[row][column][door_b];
                            let weight = portal.dist[group_index][a][b];
                            adjacency[from].push((to, weight));
                        }
                    }
                }
            }
            for (door_index, door) in portal.doors.iter().enumerate() {
                let from = node_of[row][column][door_index];
                let (next_row, next_column, facing) = match door.side {
                    Side::East if column + 1 < blocks => (row, column + 1, Side::West),
                    Side::South if row + 1 < blocks => (row + 1, column, Side::North),
                    _ => continue,
                };
                let neighbour = schematic.index[&template[next_row][next_column]];
                for (other_index, other) in portals[neighbour].doors.iter().enumerate() {
                    if other.side == facing && other.offset == door.offset {
                        let to = node_of[next_row][next_column][other_index];
                        adjacency[from].push((to, 1));
                        adjacency[to].push((from, 1));
                    }
                }
            }
        }
    }

    // The openings on the outer boundary of the arrangement, in whole-block coordinates.
    let mut candidates: Vec<(Door, usize)> = Vec::new();
    for column in 0..blocks {
        for (door_index, door) in portals[schematic.index[&template[0][column]]].doors.iter().enumerate() {
            if door.side == Side::North {
                candidates.push((Door { side: Side::North, offset: column as u64 * sub_side as u64 + door.offset }, node_of[0][column][door_index]));
            }
        }
        for (door_index, door) in portals[schematic.index[&template[blocks - 1][column]]].doors.iter().enumerate() {
            if door.side == Side::South {
                candidates.push((Door { side: Side::South, offset: column as u64 * sub_side as u64 + door.offset }, node_of[blocks - 1][column][door_index]));
            }
        }
    }
    for row in 0..blocks {
        for (door_index, door) in portals[schematic.index[&template[row][0]]].doors.iter().enumerate() {
            if door.side == Side::West {
                candidates.push((Door { side: Side::West, offset: row as u64 * sub_side as u64 + door.offset }, node_of[row][0][door_index]));
            }
        }
        for (door_index, door) in portals[schematic.index[&template[row][blocks - 1]]].doors.iter().enumerate() {
            if door.side == Side::East {
                candidates.push((Door { side: Side::East, offset: row as u64 * sub_side as u64 + door.offset }, node_of[row][blocks - 1][door_index]));
            }
        }
    }

    // Distances through the block between the boundary openings.
    let mut reachable: Vec<Vec<u64>> = vec![vec![u64::MAX; candidates.len()]; candidates.len()];
    for (from, (_, source)) in candidates.iter().enumerate() {
        let distance = dijkstra(&adjacency, *source);
        for (to, (_, target)) in candidates.iter().enumerate() {
            if distance[*target] != u64::MAX {
                reachable[from][to] = distance[*target];
            }
        }
    }

    // Group the boundary openings by connectivity through the block, keeping only the groups
    // of at least two openings: the others are dead ends.
    let mut portal = Portal::default();
    let mut grouped = vec![false; candidates.len()];
    for start in 0..candidates.len() {
        if grouped[start] {
            continue;
        }
        grouped[start] = true;
        let mut members = vec![start];
        let mut stack = vec![start];
        while let Some(member) = stack.pop() {
            for other in 0..candidates.len() {
                if !grouped[other] && reachable[member][other] != u64::MAX {
                    grouped[other] = true;
                    members.push(other);
                    stack.push(other);
                }
            }
        }
        if members.len() < 2 {
            continue;
        }
        let mut matrix = vec![vec![0u64; members.len()]; members.len()];
        let mut group = Vec::with_capacity(members.len());
        for (a, &member) in members.iter().enumerate() {
            group.push(portal.doors.len());
            portal.doors.push(candidates[member].0.clone());
            for (b, &other) in members.iter().enumerate() {
                if a != b {
                    matrix[a][b] = reachable[member][other];
                }
            }
        }
        portal.groups.push(group);
        portal.dist.push(matrix);
    }
    portal
}

/// Distances from one node of a weighted graph to every node.
fn dijkstra(adjacency: &[Vec<(usize, u64)>], source: usize) -> Vec<u64> {
    let mut distance = vec![u64::MAX; adjacency.len()];
    let mut heap = BinaryHeap::new();
    distance[source] = 0;
    heap.push(Reverse((0u64, source)));
    while let Some(Reverse((steps, node))) = heap.pop() {
        if steps > distance[node] {
            continue;
        }
        for &(next, weight) in &adjacency[node] {
            let candidate = steps + weight;
            if candidate < distance[next] {
                distance[next] = candidate;
                heap.push(Reverse((candidate, next)));
            }
        }
    }
    distance
}

/// The portal structure of every room type at the given level, in the schematic's room order.
///
/// Level 0 is the deployment of a room's template; level `k + 1` is one more substitution round.
pub fn portals(schematic: &Schematic, level: usize) -> Vec<Portal> {
    let mut current: Vec<Portal> = schematic
        .rooms
        .iter()
        .map(|room| portal_from_grid(&deploy(&room.template, schematic)))
        .collect();
    let template_side = schematic.rooms[0].template.len();
    let deployment_side = schematic.rooms[0].deployment.len();
    let mut sub_side = template_side * deployment_side;
    for _ in 0..level {
        current = schematic
            .rooms
            .iter()
            .map(|room| compose(&room.template, &current, schematic, sub_side))
            .collect();
        sub_side *= template_side;
    }
    current
}

/// The fewest steps from the leftmost column of the deployed map to its rightmost column.
pub fn solve(schematic: &Schematic, rounds: usize) -> Option<u64> {
    let structures = portals(schematic, rounds);
    let start = schematic.index[&schematic.start];
    answer_from(&structures[start])
}

/// The fewest steps between a west boundary opening and an east boundary opening of a block.
fn answer_from(portal: &Portal) -> Option<u64> {
    let mut best: Option<u64> = None;
    for (group_index, group) in portal.groups.iter().enumerate() {
        for (a, &door_a) in group.iter().enumerate() {
            for (b, &door_b) in group.iter().enumerate() {
                if portal.doors[door_a].side == Side::West && portal.doors[door_b].side == Side::East {
                    let distance = portal.dist[group_index][a][b];
                    best = Some(match best {
                        Some(current) => current.min(distance),
                        None => distance,
                    });
                }
            }
        }
    }
    best
}
