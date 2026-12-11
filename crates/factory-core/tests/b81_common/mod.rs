//! Helpers shared by the B-81 acceptance tests: a fresh directory and a small item.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use factory_core::line::Item;

static N: AtomicUsize = AtomicUsize::new(0);

/// A fresh, empty directory, to stand for `<home>/lines/G/`.
pub fn line_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("af-b81-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// An item `id`, a part 1 of day 3.
pub fn item(id: &str) -> Item {
    Item::new(id, 101, 2026, 3, 1)
}

/// A part 2 item `id` that starts from the crate of item `after`.
pub fn part2(id: &str, after: &str) -> Item {
    let mut i = Item::new(id, 102, 2026, 3, 2);
    i.after = after.into();
    i.start = "after".into();
    i
}
