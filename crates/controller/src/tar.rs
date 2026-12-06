//! A small ustar writer and a strict reader, for the bundles that cross to and from line G's
//! laptop (docs/plan.md#line-g-on-bladerunner14).
//!
//! The reader is a data diode's white list: it takes regular files and directories only, under
//! relative paths with no `..` and no `.` beyond a leading `./`, and refuses a symbolic link, a
//! hard link, a device, a long-name or pax header and anything else, so nothing it extracts can
//! land outside the directory it extracts into. The writer walks a directory the same way: it
//! takes regular files and directories, leaves out symbolic links and anything else, and leaves
//! out every `target` directory, the build output that each side rebuilds for itself.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path};

/// What a tar member holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A regular file, with its bytes and whether it is executable.
    File(Vec<u8>, bool),
    Dir,
}

/// One member of a tar, with its path checked and normalized: relative, with no leading `./`
/// and no trailing `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub kind: Kind,
}

/// The build output directories a walk leaves out.
const SKIPPED_DIR: &str = "target";

/// A tar being written.
#[derive(Debug, Default)]
pub struct Writer {
    buf: Vec<u8>,
}

fn octal(n: u64, width: usize) -> Result<Vec<u8>, String> {
    let s = format!("{n:0w$o}", w = width - 1);
    if s.len() > width - 1 {
        return Err(format!("{n} does not fit a tar header"));
    }
    let mut v = s.into_bytes();
    v.push(0);
    Ok(v)
}

/// A ustar name and prefix for `path`: the whole path in the name when it fits in 100 bytes,
/// else split at a `/` so the name takes at most 100 bytes and the prefix at most 155.
fn split_name(path: &str) -> Result<(&str, &str), String> {
    if path.len() <= 100 {
        return Ok(("", path));
    }
    let too_long = || format!("{path:?} is too long for a tar header");
    let at = path
        .char_indices()
        .filter(|(i, c)| *c == '/' && *i <= 155 && path.len() - i - 1 <= 100 && path.len() - i - 1 > 0)
        .map(|(i, _)| i)
        .next()
        .ok_or_else(too_long)?;
    Ok((&path[..at], &path[at + 1..]))
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    fn header(&mut self, path: &str, flag: u8, mode: u32, size: u64) -> Result<(), String> {
        check_path(path)?;
        let (prefix, name) = split_name(path)?;
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[100..108].copy_from_slice(&octal(u64::from(mode), 8)?);
        h[108..116].copy_from_slice(&octal(0, 8)?);
        h[116..124].copy_from_slice(&octal(0, 8)?);
        h[124..136].copy_from_slice(&octal(size, 12)?);
        h[136..148].copy_from_slice(&octal(0, 12)?);
        h[148..156].copy_from_slice(b"        ");
        h[156] = flag;
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        h[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
        let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
        h[148..155].copy_from_slice(&octal(u64::from(sum), 7)?);
        h[155] = b' ';
        self.buf.extend_from_slice(&h);
        Ok(())
    }

    /// Adds a directory member.
    pub fn dir(&mut self, path: &str) -> Result<(), String> {
        let path = path.trim_end_matches('/');
        self.header(&format!("{path}/"), b'5', 0o755, 0)
    }

    /// Adds a regular file member.
    pub fn file(&mut self, path: &str, data: &[u8], executable: bool) -> Result<(), String> {
        self.header(path, b'0', if executable { 0o755 } else { 0o644 }, data.len() as u64)?;
        self.buf.extend_from_slice(data);
        self.buf.resize(self.buf.len().div_ceil(512) * 512, 0);
        Ok(())
    }

    /// Adds `dir` as the directory `prefix` with everything under it, in name order: its
    /// directories and regular files, without symbolic links, anything else, or any `target`
    /// directory.
    pub fn tree(&mut self, prefix: &str, dir: &Path) -> Result<(), String> {
        self.dir(prefix)?;
        let mut names: Vec<_> = fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .flatten()
            .map(|e| e.file_name())
            .collect();
        names.sort();
        for name in names {
            let Some(n) = name.to_str() else { continue };
            let path = dir.join(n);
            let Ok(meta) = fs::symlink_metadata(&path) else { continue };
            let member = format!("{prefix}/{n}");
            if meta.is_dir() {
                if n != SKIPPED_DIR {
                    self.tree(&member, &path)?;
                }
            } else if meta.file_type().is_file() {
                let data = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                self.file(&member, &data, meta.permissions().mode() & 0o111 != 0)?;
            }
        }
        Ok(())
    }

    /// The tar's bytes, with its end-of-archive blocks.
    pub fn finish(mut self) -> Vec<u8> {
        self.buf.extend_from_slice(&[0u8; 1024]);
        self.buf
    }
}

/// Checks a member's path: not empty, relative, with no `..`, no `.` and no empty component,
/// which an absolute path's first one is.
fn check_path(path: &str) -> Result<(), String> {
    let p = path.trim_end_matches('/');
    let bad = p.is_empty()
        || p.contains('\0')
        || p.contains('\\')
        || p.split('/').any(|c| c.is_empty() || c == "." || c == "..");
    if bad { Err(format!("{path:?} is not a plain relative path")) } else { Ok(()) }
}

fn field(h: &[u8]) -> &[u8] {
    let end = h.iter().position(|b| *b == 0).unwrap_or(h.len());
    &h[..end]
}

fn parse_octal(h: &[u8]) -> Result<u64, String> {
    let text = std::str::from_utf8(field(h)).map_err(|_| "a header number is not text".to_string())?;
    // Older tars pad a number with spaces; `field` has cut it at its first NUL.
    let text = text.trim_matches(' ');
    if text.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(text, 8).map_err(|_| format!("{text:?} is not an octal number"))
}

/// Reads every member of a tar, refusing anything but regular files and directories under
/// plain relative paths, a bad checksum, and a tar cut short.
pub fn read(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        let Some(h) = bytes.get(i..i + 512) else { return Err("the tar ends without its end blocks".into()) };
        if h.iter().all(|b| *b == 0) {
            return Ok(out);
        }
        let want = parse_octal(&h[148..156])?;
        let sum: u64 = h.iter().enumerate().map(|(k, b)| if (148..156).contains(&k) { 32 } else { u64::from(*b) }).sum();
        if sum != want {
            return Err("a tar header's checksum does not match".into());
        }
        let name = std::str::from_utf8(field(&h[..100])).map_err(|_| "a member's name is not UTF-8".to_string())?;
        let prefix = if &h[257..262] == b"ustar" {
            std::str::from_utf8(field(&h[345..500])).map_err(|_| "a member's prefix is not UTF-8".to_string())?
        } else {
            ""
        };
        let full = if prefix.is_empty() { name.to_string() } else { format!("{prefix}/{name}") };
        let full = full.strip_prefix("./").unwrap_or(&full).to_string();
        check_path(&full)?;
        let path = full.trim_end_matches('/').to_string();
        let size = usize::try_from(parse_octal(&h[124..136])?).map_err(|_| "a member is too large".to_string())?;
        let mode = parse_octal(&h[100..108])?;
        let start = i + 512;
        let end = start.checked_add(size).ok_or("a member is too large")?;
        let data = bytes.get(start..end).ok_or("the tar is cut short")?;
        let kind = match h[156] {
            b'0' | 0 if !full.ends_with('/') => Kind::File(data.to_vec(), mode & 0o111 != 0),
            b'5' => Kind::Dir,
            b'2' => return Err(format!("{path:?} is a symbolic link")),
            b'1' => return Err(format!("{path:?} is a hard link")),
            other => return Err(format!("{path:?} has member type {:?}", other as char)),
        };
        out.push(Entry { path, kind });
        i = start + size.div_ceil(512) * 512;
    }
}

/// Writes `entries` under `dest`, which must exist and hold no symbolic link: each directory,
/// and each file with its parents.
pub fn extract(entries: &[Entry], dest: &Path) -> Result<(), String> {
    for e in entries {
        check_path(&e.path)?;
        let target = dest.join(&e.path);
        if target.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err(format!("{:?} leaves the directory", e.path));
        }
        match &e.kind {
            Kind::Dir => fs::create_dir_all(&target).map_err(|err| format!("{}: {err}", target.display()))?,
            Kind::File(data, exec) => {
                if let Some(p) = target.parent() {
                    fs::create_dir_all(p).map_err(|err| format!("{}: {err}", p.display()))?;
                }
                let mut f = fs::File::create(&target).map_err(|err| format!("{}: {err}", target.display()))?;
                f.write_all(data).map_err(|err| format!("{}: {err}", target.display()))?;
                let mode = if *exec { 0o755 } else { 0o644 };
                fs::set_permissions(&target, fs::Permissions::from_mode(mode))
                    .map_err(|err| format!("{}: {err}", target.display()))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("tar-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_tree_round_trips_without_links_or_target() {
        let d = tmp("tree");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::create_dir_all(d.join("target/release")).unwrap();
        fs::create_dir_all(d.join("day05/target")).unwrap();
        fs::write(d.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(d.join("run.sh"), "#!/bin/sh\n").unwrap();
        fs::set_permissions(d.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(d.join("target/release/day05"), "bin").unwrap();
        fs::write(d.join("day05/target/x"), "bin").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", d.join("leak")).unwrap();
        let mut w = Writer::new();
        w.tree("work", &d).unwrap();
        let entries = read(&w.finish()).unwrap();
        let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["work", "work/day05", "work/run.sh", "work/src", "work/src/main.rs"]);
        assert_eq!(entries[2].kind, Kind::File(b"#!/bin/sh\n".to_vec(), true));
        assert_eq!(entries[4].kind, Kind::File(b"fn main() {}\n".to_vec(), false));
        let out = tmp("tree-out");
        extract(&entries, &out).unwrap();
        assert_eq!(fs::read_to_string(out.join("work/src/main.rs")).unwrap(), "fn main() {}\n");
        assert_ne!(fs::metadata(out.join("work/run.sh")).unwrap().permissions().mode() & 0o111, 0);
        assert!(out.join("work/day05").is_dir() && !out.join("work/leak").exists());
    }

    #[test]
    fn a_long_path_goes_in_the_prefix_and_reads_back() {
        let long = format!("work/{}/{}", "d".repeat(90), "f".repeat(60));
        let mut w = Writer::new();
        w.file(&long, b"x", false).unwrap();
        let entries = read(&w.finish()).unwrap();
        assert_eq!(entries[0].path, long);
        let mut w = Writer::new();
        assert!(w.file(&"x".repeat(101), b"", false).is_err(), "a name with no slash to split at");
        let mut w = Writer::new();
        w.file(&"x".repeat(100), b"", false).unwrap();
        assert_eq!(read(&w.finish()).unwrap()[0].path, "x".repeat(100), "100 bytes fit the name alone");
        // At the limits: a name of 100 bytes after the split, and a prefix of 155.
        for path in [format!("p/{}", "n".repeat(100)), format!("{}/b", "a".repeat(155))] {
            let mut w = Writer::new();
            w.file(&path, b"", false).unwrap();
            assert_eq!(read(&w.finish()).unwrap()[0].path, path);
        }
        for path in [format!("p/{}", "n".repeat(101)), format!("{}/b", "a".repeat(156))] {
            assert!(Writer::new().file(&path, b"", false).is_err(), "{}", path.len());
        }
        assert!(Writer::new().dir(&"x".repeat(101)).is_err(), "no empty name after the split");
        for bad in ["a\0b", "/abs", "a\\b", "", "a/../b"] {
            assert!(Writer::new().file(bad, b"", false).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn links_bad_paths_and_broken_tars_are_refused() {
        let mut w = Writer::new();
        w.file("ok", b"1", false).unwrap();
        let good = w.finish();
        assert_eq!(read(&good).unwrap().len(), 1);
        let mut bad = good.clone();
        bad[0] = b'p';
        assert!(read(&bad).unwrap_err().contains("checksum"));
        assert!(read(&good[..512]).is_err(), "no end blocks");
        assert!(read(b"").is_err());
        let with = |name: &str, flag: u8| {
            let mut h = good[..512].to_vec();
            h[..100].fill(0);
            h[..name.len()].copy_from_slice(name.as_bytes());
            h[156] = flag;
            h[148..156].copy_from_slice(b"        ");
            let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
            h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
            h.extend_from_slice(&good[512..]);
            h
        };
        assert!(read(&with("ok2", b'0')).is_ok(), "the forged header itself is sound");
        assert!(read(&with("./ok2", b'0')).is_ok(), "a leading ./ is fine");
        for (name, flag) in [("l", b'2'), ("h", b'1'), ("x", b'x'), ("../e", b'0'), ("/abs", b'0'), ("a/../b", b'0'), ("a/./b", b'0'), ("a//b", b'0'), ("a\\b", b'0'), ("file-as-dir/", b'0')] {
            assert!(read(&with(name, flag)).is_err(), "{name} {}", flag as char);
        }
    }

    #[test]
    fn a_header_number_may_be_padded_with_spaces() {
        assert_eq!(parse_octal(b"  755 \0  ").unwrap(), 0o755);
        assert_eq!(parse_octal(b"0000644\0").unwrap(), 0o644);
        assert_eq!(parse_octal(b"\0\0\0").unwrap(), 0);
        assert!(parse_octal(b"9").is_err());
    }

    #[test]
    fn a_number_too_large_for_its_header_field_is_refused() {
        assert_eq!(octal(5, 8).unwrap(), b"0000005\0");
        assert_eq!(octal(0o77_777_777_777, 12).unwrap(), b"77777777777\0", "eleven digits fill a size field");
        assert!(octal(0o100_000_000_000, 12).is_err(), "twelve do not: 8 GiB and over");
    }

    #[test]
    fn extract_refuses_a_path_that_leaves() {
        let out = tmp("leave");
        let e = Entry { path: "../x".into(), kind: Kind::Dir };
        assert!(extract(&[e], &out).is_err());
        assert!(!out.parent().unwrap().join("x").exists());
    }
}
