//! The lines whose code and design files are published: `config/publish.toml`,
//! which holds `lines = ["rig-a", ...]`.

use serde::Deserialize;

use crate::Error;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LinesFile {
    lines: Vec<String>,
}

/// The rigs `text` names, in its order. Any other key, a name that is not a
/// rig name, or text that is not TOML is an error.
pub fn parse_lines(text: &str) -> Result<Vec<String>, Error> {
    let file: LinesFile = toml::from_str(text).map_err(|e| Error::Config(e.to_string()))?;
    if let Some(bad) = file.lines.iter().find(|l| !factory_core::thread::is_rig_name(l)) {
        return Err(Error::Config(format!("{bad:?} is not a rig name")));
    }
    Ok(file.lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_names_every_line_a_to_i() {
        let text = include_str!("../../../config/publish.toml");
        assert_eq!(parse_lines(text).unwrap(), ["rig-a", "rig-b", "rig-c", "rig-d", "rig-e", "rig-f", "rig-g", "rig-h", "rig-i"]);
    }

    #[test]
    fn an_empty_list_names_no_line() {
        assert!(parse_lines("lines = []\n").unwrap().is_empty());
    }

    #[test]
    fn anything_but_a_list_of_rig_names_is_refused() {
        for bad in [
            "",
            "lines = \"rig-a\"\n",
            "lines = [\"rig-a\"]\nextra = 1\n",
            "lines = [\"Rig-A\"]\n",
            "lines = [\"../rig-a\"]\n",
            "lines = [\"\"]\n",
            "lines = [1]\n",
            "lines = [\"rig-a\"\n",
        ] {
            assert!(matches!(parse_lines(bad), Err(Error::Config(_))), "{bad:?}");
        }
    }
}
