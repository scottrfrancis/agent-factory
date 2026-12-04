//! The puzzle cache, outside every repo: `<cache_dir>/2026/day-NN/` holds
//! `page-part1.html`, `page-part2.html` and `input.txt`. Only validated
//! pages and inputs are written, each through a temporary file and a
//! rename, so a crash never leaves half a file.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::Error;

pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(root: &Path, day: u8) -> Self {
        Cache { dir: root.join("2026").join(format!("day-{day:02}")) }
    }

    pub fn page(&self, part: u8) -> Result<Option<String>, Error> {
        read(&self.dir.join(page_name(part)))
    }

    pub fn store_page(&self, part: u8, page: &str) -> Result<(), Error> {
        self.write(&page_name(part), page)
    }

    pub fn input(&self) -> Result<Option<String>, Error> {
        read(&self.dir.join("input.txt"))
    }

    pub fn store_input(&self, input: &str) -> Result<(), Error> {
        self.write("input.txt", input)
    }

    fn write(&self, name: &str, contents: &str) -> Result<(), Error> {
        fs::create_dir_all(&self.dir).map_err(|e| cache_err(&self.dir, e))?;
        let tmp = self.dir.join(format!(".{name}.tmp"));
        let dest = self.dir.join(name);
        fs::write(&tmp, contents).map_err(|e| cache_err(&tmp, e))?;
        fs::rename(&tmp, &dest).map_err(|e| cache_err(&dest, e))
    }
}

fn page_name(part: u8) -> String {
    format!("page-part{part}.html")
}

fn read(path: &Path) -> Result<Option<String>, Error> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(cache_err(path, e)),
    }
}

fn cache_err(path: &Path, e: std::io::Error) -> Error {
    Error::Cache(format!("{}: {e}", path.display()))
}
