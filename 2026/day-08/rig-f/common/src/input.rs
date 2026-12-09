use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Params {
    pub seed: String,
    pub password_start: usize,
    pub password_length: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    MissingField(&'static str),
    DuplicateField(&'static str),
    UnknownLine(String),
    InvalidValue(&'static str),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::MissingField(name) => write!(f, "missing field `{name}`"),
            ParseError::DuplicateField(name) => write!(f, "duplicate field `{name}`"),
            ParseError::UnknownLine(line) => write!(f, "unrecognised input line `{line}`"),
            ParseError::InvalidValue(name) => write!(f, "invalid value for field `{name}`"),
        }
    }
}

impl std::error::Error for ParseError {}

pub fn parse(text: &str) -> Result<Params, ParseError> {
    let mut seed: Option<String> = None;
    let mut password_start: Option<usize> = None;
    let mut password_length: Option<usize> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| ParseError::UnknownLine(line.to_string()))?;
        let key = key.trim();
        let value = value.trim();

        match key {
            "Seed" => set_once(&mut seed, "Seed", value.to_string())?,
            "Password start" => set_once(
                &mut password_start,
                "Password start",
                parse_number(value, "Password start")?,
            )?,
            "Password length" => set_once(
                &mut password_length,
                "Password length",
                parse_number(value, "Password length")?,
            )?,
            _ => return Err(ParseError::UnknownLine(line.to_string())),
        }
    }

    let seed = seed.ok_or(ParseError::MissingField("Seed"))?;
    if seed.is_empty() {
        return Err(ParseError::InvalidValue("Seed"));
    }
    let password_start = password_start.ok_or(ParseError::MissingField("Password start"))?;
    if password_start == 0 {
        return Err(ParseError::InvalidValue("Password start"));
    }

    Ok(Params {
        seed,
        password_start,
        password_length: password_length.ok_or(ParseError::MissingField("Password length"))?,
    })
}

fn set_once<T>(slot: &mut Option<T>, name: &'static str, value: T) -> Result<(), ParseError> {
    if slot.is_some() {
        return Err(ParseError::DuplicateField(name));
    }
    *slot = Some(value);
    Ok(())
}

fn parse_number(value: &str, name: &'static str) -> Result<usize, ParseError> {
    value.parse().map_err(|_| ParseError::InvalidValue(name))
}

