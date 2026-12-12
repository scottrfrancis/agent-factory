#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op { Add(i128), SubFrom(i128) }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cond { None, Lt(i128), Gt(i128) }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instr { pub op: Op, pub cond: Cond }

fn num(s: &str) -> Result<i128, String> {
    s.trim().parse::<i128>().map_err(|e| format!("bad number {s:?}: {e}"))
}

fn parse_line(line: &str) -> Result<Instr, String> {
    let err = || format!("malformed line: {line:?}");
    let rest = line.trim().strip_prefix("acc =").ok_or_else(err)?;
    let (body, guard) = match rest.split_once(" if acc ") {
        Some((b, g)) => (b.trim(), Some(g.trim())),
        None => (rest.trim(), None),
    };
    let cond = match guard {
        None => Cond::None,
        Some(g) => {
            if let Some(y) = g.strip_prefix('<') { Cond::Lt(num(y)?) }
            else if let Some(y) = g.strip_prefix('>') { Cond::Gt(num(y)?) }
            else { return Err(err()) }
        }
    };
    let op = if let Some(x) = body.strip_prefix("acc +") {
        Op::Add(num(x)?)
    } else if let Some(x) = body.strip_suffix("- acc") {
        Op::SubFrom(num(x)?)
    } else {
        return Err(err());
    };
    Ok(Instr { op, cond })
}

pub fn parse(text: &str) -> Result<Vec<Instr>, String> {
    text.lines().filter(|l| !l.trim().is_empty()).map(parse_line).collect()
}

pub fn run(program: &[Instr], start: i128) -> i128 {
    program.iter().fold(start, |acc, ins| {
        let go = match ins.cond {
            Cond::None => true,
            Cond::Lt(y) => acc < y,
            Cond::Gt(y) => acc > y,
        };
        if !go { return acc; }
        match ins.op {
            Op::Add(x) => acc + x,
            Op::SubFrom(x) => x - acc,
        }
    })
}

pub fn solve(text: &str) -> Result<i128, String> { Ok(run(&parse(text)?, 2026)) }


fn merge(mut v: Vec<(i128, i128)>) -> Vec<(i128, i128)> {
    v.sort_unstable();
    let mut out: Vec<(i128, i128)> = Vec::with_capacity(v.len());
    for (a, b) in v {
        match out.last_mut() {
            Some(last) if a <= last.1 + 1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Clamp interval to the half-line where `cond` holds (`want = true`) or fails (`want = false`).
fn clamp(a: i128, b: i128, cond: Cond, want: bool) -> Option<(i128, i128)> {
    let (a, b) = match (cond, want) {
        (Cond::None, true) => (a, b),
        (Cond::None, false) => return None,
        (Cond::Lt(y), true) => (a, b.min(y - 1)),
        (Cond::Lt(y), false) => (a.max(y), b),
        (Cond::Gt(y), true) => (a.max(y + 1), b),
        (Cond::Gt(y), false) => (a, b.min(y)),
    };
    (a <= b).then_some((a, b))
}

pub fn preimage(program: &[Instr], target: i128) -> Vec<(i128, i128)> {
    let mut set = vec![(target, target)];
    for ins in program.iter().rev() {
        let mut next = Vec::with_capacity(set.len() * 2);
        for &(a, b) in &set {
            next.extend(clamp(a, b, ins.cond, false));
            let (pa, pb) = match ins.op {
                Op::Add(x) => (a - x, b - x),
                Op::SubFrom(x) => (x - b, x - a),
            };
            next.extend(clamp(pa, pb, ins.cond, true));
        }
        set = merge(next);
    }
    set
}
pub fn count_preimage(program: &[Instr], target: i128) -> i128 {
    preimage(program, target).iter().map(|&(a, b)| b - a + 1).sum()
}
pub fn solve2(text: &str) -> Result<i128, String> { Ok(count_preimage(&parse(text)?, 2026)) }
