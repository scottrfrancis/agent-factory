pub mod parse;
pub mod summary;

use parse::parse;
use summary::{compose, level0, Summary, EAST, WEST};

pub fn solve(input: &str, expansions: u32) -> u64 {
    try_solve(input, expansions).expect("no west-to-east path")
}

pub fn try_solve(input: &str, expansions: u32) -> Result<u64, String> {
    let workshop = parse(input)?;
    let root = workshop.index[&b'T'];
    let mut summaries: Vec<Summary> = workshop.rooms.iter().map(level0).collect();
    let mut child = workshop.cell as u64;
    let mut root_summary = None;
    for _ in 0..=expansions {
        let next: Vec<Summary> = workshop
            .rooms
            .iter()
            .map(|room| compose(&room.rec, &summaries, &workshop.index, child))
            .collect();
        root_summary = Some(next[root].clone());
        summaries = next;
        child *= workshop.size as u64;
    }
    let summary = root_summary.ok_or("no levels")?;
    let mut best = None;
    for (a, _) in summary.ports.iter().enumerate().filter(|(_, port)| port.side == WEST) {
        for (b, _) in summary.ports.iter().enumerate().filter(|(_, port)| port.side == EAST) {
            let d = summary.dist[a][b];
            if d != summary::UNREACHABLE && best.map_or(true, |m| d < m) {
                best = Some(d);
            }
        }
    }
    best.ok_or_else(|| "no west-to-east path".to_string())
}

