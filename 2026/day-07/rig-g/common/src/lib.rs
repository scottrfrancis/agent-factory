use std::collections::HashMap;

#[derive(Debug, Clone)]
pub enum Definition {
    Absolute(i64, i64),
    Relative(String, i64, i64),
    Between(String, String),
}

#[derive(Debug)]
pub struct Location {
    pub name: String,
    pub definition: Definition,
}

pub fn parse(input: &str) -> Vec<Location> {
    let mut locations = Vec::new();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(loc) = parse_line(line) {
            locations.push(loc);
        }
    }
    locations
}

fn parse_line(line: &str) -> Option<Location> {
    // "X is at x,y"
    if let Some(idx) = line.find(" is at ") {
        let name = &line[..idx];
        let coords = &line[idx + 7..];
        if let Some(comma_pos) = coords.rfind(',') {
            let x: i64 = coords[..comma_pos].trim().parse().ok()?;
            let y: i64 = coords[comma_pos + 1..].trim().parse().ok()?;
            return Some(Location {
                name: name.trim().to_string(),
                definition: Definition::Absolute(x, y),
            });
        }
    }

    // "X is between Y and Z"
    if let Some(idx) = line.find(" is between ") {
        let name = &line[..idx];
        let rest = &line[idx + 12..]; // skip " is between "
        // rest is "Y and Z"
        if let Some(and_pos) = rest.rfind(" and ") {
            let y = rest[..and_pos].trim();
            let z = rest[and_pos + 5..].trim();
            return Some(Location {
                name: name.trim().to_string(),
                definition: Definition::Between(y.to_string(), z.to_string()),
            });
        }
    }

    // "X is +dx,+dy from Y" or "X is -dx,-dy from Y"
    if let Some(idx) = line.find(" is ") {
        let name = &line[..idx];
        let after_is = &line[idx + 4..];
        if let Some(from_pos) = after_is.rfind(" from ") {
            let offset_str = &after_is[..from_pos];
            let dep = &after_is[from_pos + 6..];
            let parts: Vec<&str> = offset_str.split(',').collect();
            if parts.len() == 2 {
                let x: i64 = parts[0].parse().ok()?;
                let y: i64 = parts[1].parse().ok()?;
                return Some(Location {
                    name: name.trim().to_string(),
                    definition: Definition::Relative(dep.trim().to_string(), x, y),
                });
            }
        }
    }

    None
}

/// Resolve coordinates for all locations.
/// Only uses the first definition for each name.
pub fn resolve(locations: &[Location]) -> HashMap<String, (i64, i64)> {
    let mut defs = HashMap::new();
    for loc in locations {
        defs.entry(loc.name.clone()).or_insert(loc.definition.clone());
    }

    let mut resolved: HashMap<String, (i64, i64)> = HashMap::new();
    let mut queue: Vec<String> = Vec::new();

    for (name, def) in &defs {
        if let Definition::Absolute(x, y) = def {
            resolved.insert(name.clone(), (*x, *y));
            queue.push(name.clone());
        }
    }

    loop {
        let mut newly_resolved = Vec::new();
        for (name, def) in &defs {
            if resolved.contains_key(name) {
                continue;
            }
            let coords = match def {
                Definition::Absolute(_, _) => unreachable!(),
                Definition::Relative(dep, dx, dy) => {
                    if let Some((px, py)) = resolved.get(dep.as_str()) {
                        (px + dx, py + dy)
                    } else {
                        continue;
                    }
                }
                Definition::Between(a, b) => {
                    if let Some((ax, ay)) = resolved.get(a.as_str()) {
                        if let Some((bx, by)) = resolved.get(b.as_str()) {
                            let x = (ax + bx) / 2;
                            let y = (ay + by) / 2;
                            (x, y)
                        } else {
                            continue;
                        }
                    } else {
                        continue;
                    }
                }
            };
            newly_resolved.push((name.clone(), coords));
        }
        if newly_resolved.is_empty() {
            break;
        }
        for (name, coords) in newly_resolved {
            resolved.insert(name.clone(), coords);
            queue.push(name);
        }
    }

    resolved
}

