use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid button list: {}", self.0)
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Button {
    Append(String),
    Multiply(u64),
    Divide(u64),
    Replace(String, String),
    Octal,
    Backspace,
}

pub fn parse_buttons(input: &str) -> Result<Vec<Button>, ParseError> {
    input
        .split_whitespace()
        .map(|token| parse_button(token))
        .collect()
}

fn parse_button(token: &str) -> Result<Button, ParseError> {
    let body = token
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .ok_or_else(|| ParseError(format!("`{token}` is not of the form `[...]`")))?;
    parse_body(body)
}

fn parse_body(body: &str) -> Result<Button, ParseError> {
    if body == "oct" {
        return Ok(Button::Octal);
    }
    if body == "bksp" {
        return Ok(Button::Backspace);
    }
    if let Some(operand) = body.strip_prefix('*') {
        return Ok(Button::Multiply(parse_number(operand)?));
    }
    if let Some(operand) = body.strip_prefix('/') {
        let divisor = parse_number(operand)?;
        if divisor == 0 {
            return Err(ParseError("[/0] would divide by zero".to_string()));
        }
        return Ok(Button::Divide(divisor));
    }
    if let Some((from, to)) = body.split_once("->") {
        return Ok(Button::Replace(parse_digits(from)?, parse_digits(to)?));
    }
    Ok(Button::Append(parse_digits(body)?))
}

fn parse_number(text: &str) -> Result<u64, ParseError> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ParseError(format!("`{text}` is not a non-negative integer")));
    }
    text.parse::<u64>()
        .map_err(|_| ParseError(format!("`{text}` does not fit in a u64")))
}

fn parse_digits(text: &str) -> Result<String, ParseError> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ParseError(format!(
            "`{text}` is not a non-empty digit string"
        )));
    }
    Ok(text.to_string())
}
