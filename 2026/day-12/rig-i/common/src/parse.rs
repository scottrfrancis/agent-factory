use std::collections::HashMap;

pub struct Room {
    pub name: char,
    pub rec: Vec<Vec<u8>>,
    pub mundane: Vec<Vec<bool>>,
}

pub struct Workshop {
    pub rooms: Vec<Room>,
    pub index: HashMap<u8, usize>,
    pub size: usize,
    pub cell: usize,
}

fn parse_header(line: &str) -> Result<char, String> {
    line.strip_prefix("Room \"")
        .and_then(|rest| rest.strip_suffix("\":"))
        .filter(|name| name.len() == 1 && name.is_ascii())
        .map(|name| name.chars().next().unwrap())
        .ok_or_else(|| format!("bad room header: {line}"))
}

pub fn parse(input: &str) -> Result<Workshop, String> {
    let lines: Vec<&str> = input
        .lines()
        .map(|line| line.trim_end())
        .filter(|line| !line.is_empty())
        .collect();
    let mut rooms = Vec::new();
    let mut pos = 0;
    while pos < lines.len() {
        let name = parse_header(lines[pos])?;
        pos += 1;
        let size = lines
            .get(pos)
            .map(|line| line.len())
            .ok_or_else(|| format!("room {name} has no recursive layout"))?;
        let rec_lines = lines
            .get(pos..pos + size)
            .ok_or_else(|| format!("room {name} recursive layout is short"))?;
        let rec: Vec<Vec<u8>> = rec_lines.iter().map(|line| line.as_bytes().to_vec()).collect();
        if rec.iter().any(|row| row.len() != size) {
            return Err(format!("room {name} recursive layout is not square"));
        }
        pos += size;
        let mut mundane_lines = Vec::new();
        while pos < lines.len() && !lines[pos].starts_with("Room \"") {
            mundane_lines.push(lines[pos]);
            pos += 1;
        }
        let cell = mundane_lines.len();
        if mundane_lines.iter().any(|line| line.len() != cell) {
            return Err(format!("room {name} mundane layout is not square"));
        }
        let mundane = mundane_lines
            .iter()
            .map(|line| {
                line.bytes()
                    .map(|byte| match byte {
                        b'.' => Ok(true),
                        b'#' => Ok(false),
                        _ => Err(format!("room {name} has a bad mundane cell")),
                    })
                    .collect::<Result<Vec<bool>, String>>()
            })
            .collect::<Result<Vec<Vec<bool>>, String>>()?;
        rooms.push(Room { name, rec, mundane });
    }
    let first = rooms.first().ok_or("no rooms in input")?;
    let size = first.rec.len();
    let cell = first.mundane.len();
    let mut index = HashMap::new();
    for (k, room) in rooms.iter().enumerate() {
        if room.rec.len() != size {
            return Err(format!("room {} has a different recursive size", room.name));
        }
        if room.mundane.len() != cell {
            return Err(format!("room {} has a different mundane size", room.name));
        }
        if index.insert(room.name as u8, k).is_some() {
            return Err(format!("room {} is defined twice", room.name));
        }
    }
    for room in &rooms {
        for &name in room.rec.iter().flatten() {
            if !index.contains_key(&name) {
                return Err(format!("room {} uses undefined room {}", room.name, name as char));
            }
        }
    }
    Ok(Workshop { rooms, index, size, cell })
}

