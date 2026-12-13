use crate::{Error, Schematic, NO_TYPE};

fn perr(msg: impl Into<String>) -> Error {
    Error::Parse(msg.into())
}

/// Parses `Room "X":` and returns the one-byte name `X`.
fn header_name(line: &str) -> Result<u8, Error> {
    let inner = line
        .strip_prefix("Room \"")
        .and_then(|s| s.strip_suffix("\":"));
    match inner.map(str::as_bytes) {
        Some(&[b]) if b.is_ascii_graphic() => Ok(b),
        _ => Err(perr(format!("bad room header {line:?}"))),
    }
}

pub fn parse(input: &str) -> Result<Schematic, Error> {
    let lines: Vec<&str> = input
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .filter(|l| !l.trim().is_empty())
        .collect();

    let first_row = lines.get(1).ok_or_else(|| perr("no room diagram"))?;
    let n = first_row.len();
    if n < 3 || n % 2 == 0 {
        return Err(perr(format!("diagram side {n} must be odd and at least 3")));
    }
    let mid = n / 2;
    let group = 1 + 2 * n;
    if lines.len() % group != 0 {
        return Err(perr("truncated schematic"));
    }

    let mut names = Vec::new();
    let mut index_of = [NO_TYPE; 256];
    let mut groups = Vec::new();
    for base in (0..lines.len()).step_by(group) {
        let name = header_name(lines[base])?;
        if index_of[name as usize] != NO_TYPE {
            return Err(perr(format!("room {} defined twice", name as char)));
        }
        index_of[name as usize] = names.len() as u8;
        names.push(name);
        groups.push((
            &lines[base + 1..base + 1 + n],
            &lines[base + 1 + n..base + group],
        ));
    }

    let top = index_of[b'T' as usize];
    if top == NO_TYPE {
        return Err(perr("no room T"));
    }

    let mut rec = Vec::with_capacity(names.len());
    let mut plain = Vec::with_capacity(names.len());
    for (&name, &(rec_rows, plain_rows)) in names.iter().zip(&groups) {
        let mut children = Vec::with_capacity(n * n);
        for row in rec_rows {
            if row.len() != n {
                return Err(perr(format!("room {}: recursive row {row:?} is not {n} wide", name as char)));
            }
            for &b in row.as_bytes() {
                let t = index_of[b as usize];
                if t == NO_TYPE {
                    return Err(perr(format!("room {}: undefined room {:?}", name as char, b as char)));
                }
                children.push(t);
            }
        }

        let mut floors = Vec::with_capacity(n * n);
        for (r, row) in plain_rows.iter().enumerate() {
            if row.len() != n {
                return Err(perr(format!("room {}: plain row {row:?} is not {n} wide", name as char)));
            }
            for (c, &b) in row.as_bytes().iter().enumerate() {
                let floor = match b {
                    b'.' => true,
                    b'#' => false,
                    _ => return Err(perr(format!("room {}: bad plain cell {:?}", name as char, b as char))),
                };
                let on_border = r == 0 || r == n - 1 || c == 0 || c == n - 1;
                if on_border {
                    let door = ((c == 0 || c == n - 1) && r == mid) || ((r == 0 || r == n - 1) && c == mid);
                    if floor != door {
                        return Err(perr(format!(
                            "room {}: border cell ({r},{c}) must be {}",
                            name as char,
                            if door { "floor" } else { "wall" }
                        )));
                    }
                }
                floors.push(floor);
            }
        }
        rec.push(children);
        plain.push(floors);
    }

    Ok(Schematic {
        n,
        mid,
        names,
        index_of,
        top: top as usize,
        rec,
        plain,
    })
}
