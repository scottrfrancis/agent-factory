#[derive(Debug, PartialEq, Eq)]
pub struct Params {
    pub seed: Vec<u8>,
    pub start: usize,
    pub len: usize,
}

pub fn parse(text: &str) -> Params {
    let (mut seed, mut start, mut len) = (None, None, None);
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (key, val) = line.split_once(':').expect("line must be `Key: value`");
        let val = val.trim();
        match key.trim() {
            "Seed" => seed = Some(val.as_bytes().to_vec()),
            "Password start" => start = Some(val.parse().expect("start")),
            "Password length" => len = Some(val.parse().expect("length")),
            k => panic!("unknown key {k:?}"),
        }
    }
    Params {
        seed: seed.expect("missing Seed"),
        start: start.expect("missing Password start"),
        len: len.expect("missing Password length"),
    }
}

fn step(s: &mut Vec<u8>, n: usize) {
    assert!(2 * n - 1 <= s.len(), "step {n} reads past end of string (len {})", s.len());
    let chunk: Vec<u8> = s[n - 1..2 * n - 1].iter().rev().copied().collect();
    s.extend_from_slice(&chunk);
}

pub fn extend_steps(seed: &[u8], steps: usize) -> Vec<u8> {
    let mut s = seed.to_vec();
    for n in 1..=steps {
        step(&mut s, n);
    }
    s
}

pub fn extend(seed: &[u8], min_len: usize) -> Vec<u8> {
    let mut s = seed.to_vec();
    let mut n = 1;
    while s.len() < min_len {
        step(&mut s, n);
        n += 1;
    }
    s
}

pub fn password(p: &Params) -> String {
    assert!(p.start >= 1, "positions are 1-based");
    let s = extend(&p.seed, p.start + p.len - 1);
    String::from_utf8(s[p.start - 1..p.start - 1 + p.len].to_vec()).unwrap()
}


pub const PART2_OFFSET: u64 = 100_000_000_000_000;

/// Letter at 0-based position `p` of the infinitely extended string.
pub fn letter_at(seed: &[u8], mut p: u64) -> u8 {
    let l = seed.len() as u64;
    let b = |n: u64| l + n * (n - 1) / 2;
    while p >= l {
        let mut n = ((2 * (p - l)) as f64).sqrt() as u64;
        n = n.max(1);
        while b(n) > p {
            n -= 1;
        }
        while b(n + 1) <= p {
            n += 1;
        }
        let o = p - b(n);
        let src = 2 * n - 2 - o;
        assert!(src < p, "position {p} copies from non-earlier {src}");
        p = src;
    }
    seed[p as usize]
}

/// Password of `len` letters starting at 1-based `start`.
pub fn password_at(seed: &[u8], start: u64, len: usize) -> String {
    assert!(start >= 1, "positions are 1-based");
    (0..len as u64).map(|i| letter_at(seed, start - 1 + i) as char).collect()
}

pub fn password2(p: &Params) -> String {
    password_at(&p.seed, p.start as u64 + PART2_OFFSET, p.len)
}

