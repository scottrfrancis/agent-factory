//! Pulls the puzzle's statement out of the day page. Each part is one
//! `<article class="day-desc">`; part 2's appears after AoC accepts part 1.
//! The statement is rendered as plain Markdown-like text, so the issue never
//! carries the site's markup.

const ARTICLE_OPEN: &str = "<article class=\"day-desc\"";
const ARTICLE_CLOSE: &str = "</article>";

/// The inner HTML of each part's article, in page order.
pub fn articles(page: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = page;
    while let Some(start) = rest.find(ARTICLE_OPEN) {
        let after = &rest[start..];
        let Some(gt) = after.find('>') else { break };
        let inner = &after[gt + 1..];
        let Some(end) = inner.find(ARTICLE_CLOSE) else { break };
        out.push(&inner[..end]);
        rest = &inner[end + ARTICLE_CLOSE.len()..];
    }
    out
}

/// The statement for `part`: part 1's article, or both articles for part 2,
/// since part 2 builds on part 1. `None` when the page lacks the part.
pub fn statement(page: &str, part: u8) -> Option<String> {
    let arts = articles(page);
    let wanted = usize::from(part);
    if arts.len() < wanted {
        return None;
    }
    let text: Vec<String> = arts[..wanted].iter().map(|a| to_text(a)).collect();
    let text = text.join("\n\n");
    (!text.trim().is_empty()).then_some(text)
}

/// Converts the small HTML subset AoC uses to Markdown-like text.
pub fn to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_pre = false;
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(tag_start) = rest.strip_prefix('<') {
            let Some(end) = tag_start.find('>') else {
                out.push_str(&decode(rest));
                break;
            };
            let tag = &tag_start[..end];
            rest = &tag_start[end + 1..];
            let closing = tag.starts_with('/');
            let name: String = tag
                .trim_start_matches('/')
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase();
            match (name.as_str(), closing) {
                ("pre", false) => {
                    in_pre = true;
                    out.push_str("\n```\n");
                }
                ("pre", true) => {
                    in_pre = false;
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str("```\n\n");
                }
                ("code", _) if !in_pre => out.push('`'),
                ("em", _) if !in_pre => out.push('*'),
                ("h2", false) => out.push_str("\n## "),
                ("h2", true) | ("p", true) | ("ul", true) => out.push_str("\n\n"),
                ("li", false) => out.push_str("- "),
                ("li", true) | ("br", _) => out.push('\n'),
                _ => {}
            }
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            out.push_str(&decode(&rest[..end]));
            rest = &rest[end..];
        }
    }
    tidy(&out)
}

/// Drops runs of more than one blank line and trims the ends.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blanks = 0;
    for line in text.lines() {
        if line.trim().is_empty() {
            blanks += 1;
            if blanks > 1 {
                continue;
            }
            out.push('\n');
        } else {
            blanks = 0;
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    out.trim().to_string()
}

fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        let decoded = after.find(';').filter(|&semi| semi <= 10).and_then(|semi| {
            let name = &after[1..semi];
            let c = match name {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => name
                    .strip_prefix("#x")
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            c.map(|c| (c, semi))
        });
        match decoded {
            Some((c, semi)) => {
                out.push(c);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_each_part() {
        let page = "<main><article class=\"day-desc\"><p>one</p></article>\
                    <p>Your answer was right.</p>\
                    <article class=\"day-desc\"><h2 id=\"part2\">--- Part Two ---</h2><p>two</p></article></main>";
        assert_eq!(articles(page).len(), 2);
        assert_eq!(statement(page, 1).unwrap(), "one");
        let two = statement(page, 2).unwrap();
        assert!(two.starts_with("one"));
        assert!(two.ends_with("two"));
        assert!(two.contains("## --- Part Two ---"));
    }

    #[test]
    fn a_missing_part_is_none() {
        assert_eq!(statement("<article class=\"day-desc\"><p>one</p></article>", 2), None);
        assert_eq!(statement("<main>nothing</main>", 1), None);
    }

    #[test]
    fn renders_code_blocks_and_entities() {
        let html = "<p>Use <code>x &lt; 3</code> and <em>only</em> that:</p>\
                    <pre><code>1 &amp; 2\n<em>3</em>\n</code></pre><ul><li>a</li><li>b</li></ul>";
        assert_eq!(
            to_text(html),
            "Use `x < 3` and *only* that:\n\n```\n1 & 2\n3\n```\n\n- a\n- b"
        );
    }

    #[test]
    fn numeric_entities_and_stray_ampersands() {
        assert_eq!(decode("&#39;a&#x41; & b&unknown;"), "'aA & b&unknown;");
    }
}
