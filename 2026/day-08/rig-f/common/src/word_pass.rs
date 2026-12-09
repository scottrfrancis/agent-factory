/// Apply step `step` (1-based) of the extension: copy the `step` letters that
/// start at the `step`-th letter of `s` and append them in reverse order.
pub fn extend_step(s: &mut Vec<char>, step: usize) {
    assert!(step >= 1, "step numbers start at 1");
    let start = step - 1;
    let end = start + step;
    assert!(
        end <= s.len(),
        "step {step} would copy past the end of the {}-letter string",
        s.len()
    );
    for i in (start..end).rev() {
        let letter = s[i];
        s.push(letter);
    }
}

/// Extend `seed` by successive steps until it holds at least `needed` letters,
/// and return the resulting string. Appending never changes existing letters,
/// so the first `needed` letters are final as soon as the loop stops.
pub fn extend_to_length(seed: &str, needed: usize) -> Vec<char> {
    let mut s: Vec<char> = seed.chars().collect();
    let mut step = 1;
    while s.len() < needed {
        extend_step(&mut s, step);
        step += 1;
    }
    s
}

/// Read the password of `password_length` letters starting at the 1-based
/// `password_start`-th letter of the string grown from `seed`.
pub fn password(seed: &str, password_start: usize, password_length: usize) -> String {
    assert!(password_start >= 1, "password_start is 1-based");
    let needed = password_start + password_length - 1;
    let s = extend_to_length(seed, needed);
    s[password_start - 1..password_start - 1 + password_length]
        .iter()
        .collect()
}

/// Number of letters in the string after `step` extension steps.
fn length_after(seed_len: usize, step: usize) -> usize {
    seed_len + step * (step + 1) / 2
}

/// Least step number whose appended block reaches past `t`, the 0-based
/// offset past the seed: the step that wrote that position.
fn step_for_offset(t: usize) -> usize {
    // Least n >= 1 with n*(n+1)/2 > t; it is at most t+2 because
    // (t+2)*(t+3)/2 > t, so the search range is exact.
    let mut lo = 1;
    let mut hi = t + 2;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let appended = mid as u128 * (mid as u128 + 1) / 2;
        if appended > t as u128 {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    lo
}

/// The 0-based `index`-th letter of the string extended from `seed`, found by
/// walking the letter's provenance backwards through the append history.
pub fn letter_at(seed: &str, index: usize) -> char {
    let letters: Vec<char> = seed.chars().collect();
    let seed_len = letters.len();
    assert!(!letters.is_empty(), "seed must not be empty");
    let mut q = index;
    loop {
        if q < seed_len {
            return letters[q];
        }
        let step = step_for_offset(q - seed_len);
        let previous_len = length_after(seed_len, step - 1);
        let offset = q - previous_len;
        // Step `step` appended the reverse of the window starting at the
        // step-th letter, so block offset `offset` holds the letter that was at
        // `2*step - 2 - offset` before the step.
        let back = 2 * step - 2 - offset;
        assert!(
            back < previous_len,
            "step {step} copies past the end of the {previous_len}-letter string"
        );
        q = back;
    }
}

/// Read `password_length` letters starting at the 1-based `password_start`-th
/// letter of the string grown from `seed`, without materialising it.
pub fn password_at(seed: &str, password_start: usize, password_length: usize) -> String {
    assert!(password_start >= 1, "password_start is 1-based");
    (0..password_length)
        .map(|k| letter_at(seed, password_start - 1 + k))
        .collect()
}

