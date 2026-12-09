pub mod input;
pub mod word_pass;

pub fn solve(text: &str) -> Result<String, input::ParseError> {
    let params = input::parse(text)?;
    Ok(word_pass::password(
        &params.seed,
        params.password_start,
        params.password_length,
    ))
}

/// Part 2: the real password start is the puzzle's value plus this offset.
pub const PART2_START_OFFSET: usize = 100_000_000_000_000;

/// Solve part 2: shift the password start by `PART2_START_OFFSET` and read
/// the password window without materialising the extended string.
pub fn solve_part2(text: &str) -> Result<String, input::ParseError> {
    let params = input::parse(text)?;
    let start = params
        .password_start
        .checked_add(PART2_START_OFFSET)
        .ok_or(input::ParseError::InvalidValue("Password start"))?;
    Ok(word_pass::password_at(
        &params.seed,
        start,
        params.password_length,
    ))
}

