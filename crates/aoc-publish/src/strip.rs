//! Test items out of published Rust source (B-62). Tests built from the
//! puzzle's examples stay in the private repo (ADR-0008), so [`strip`]
//! removes every item marked `#[cfg(test)]` from a source, and lists the
//! file's `mod NAME;` declarations so the filter can leave out a file that
//! only test code declares.
//!
//! A small lexer finds the items. It skips comments, which nest, and string,
//! raw string, byte string, C string, character and byte literals, so a brace,
//! a `;` or the attribute's own text inside one counts for nothing, and it
//! tells a lifetime from a character literal. An item ends at its `;`, or at
//! the `}` that closes its first brace when it is a kind that can end in a
//! block (a function, module, `impl`, type or macro call). A `use`, `const`,
//! `static`, `type` or `let` item ends only at its `;`.

use std::ops::Range;

/// A `#[cfg(test)]` item that never closes, or closes the block around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unclosed;

/// A `mod NAME;` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModDecl {
    /// The inline modules around the declaration, then its name.
    pub path: Vec<String>,
    /// The declaration lies under `#[cfg(test)]`, its own or an enclosing item's.
    pub test: bool,
}

/// A source with its test items removed, and its module declarations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stripped {
    pub text: String,
    pub mods: Vec<ModDecl>,
}

/// Removes every `#[cfg(test)]` item from `src`: from the start of the
/// attribute's line (or the attribute itself, after other code on its line)
/// to the item's last token and the line terminator after it. Every other
/// byte is kept.
pub fn strip(src: &str) -> Result<Stripped, Unclosed> {
    let toks = lex(src);
    let items = test_items(src, &toks)?;
    let mut text = String::with_capacity(src.len());
    let mut at = 0;
    for r in &items {
        text.push_str(&src[at..r.start]);
        at = r.end;
    }
    text.push_str(&src[at..]);
    Ok(Stripped { text, mods: mod_decls(src, &toks, &items) })
}

/// A token's kind. Whitespace and comments make no token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// An identifier, keyword or number.
    Word,
    Literal,
    Lifetime,
    Open(u8),
    Close(u8),
    Punct(u8),
}

#[derive(Debug, Clone, Copy)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
}

/// The tokens of `src`. Unterminated comments and literals run to the end.
fn lex(src: &str) -> Vec<Token> {
    let b = src.as_bytes();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let kind = match b[i] {
            c if c.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                i = b[i..].iter().position(|&c| c == b'\n').map_or(b.len(), |n| i + n);
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = block_comment_end(b, i);
                continue;
            }
            b'"' => {
                i = string_end(b, i + 1);
                Kind::Literal
            }
            b'\'' => match char_end(src, i) {
                Some(end) => {
                    i = end;
                    Kind::Literal
                }
                None => {
                    i = word_end(b, i + 1);
                    Kind::Lifetime
                }
            },
            c if is_word(c) => match prefixed_literal_end(src, i) {
                Some(end) => {
                    i = end;
                    Kind::Literal
                }
                None => {
                    i = word_end(b, i);
                    Kind::Word
                }
            },
            c @ (b'(' | b'[' | b'{') => {
                i += 1;
                Kind::Open(c)
            }
            c @ (b')' | b']' | b'}') => {
                i += 1;
                Kind::Close(c)
            }
            c => {
                i += 1;
                Kind::Punct(c)
            }
        };
        toks.push(Token { kind, start, end: i });
    }
    toks
}

/// A byte of an identifier or number. Bytes of non-ASCII characters count, so
/// a token never splits a character.
fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || !c.is_ascii()
}

fn word_end(b: &[u8], i: usize) -> usize {
    i + b[i..].iter().take_while(|&&c| is_word(c)).count()
}

/// The end of the block comment opening at `i`. Block comments nest.
fn block_comment_end(b: &[u8], mut i: usize) -> usize {
    let mut depth = 0usize;
    while let Some(pair) = b.get(i..i + 2) {
        match pair {
            b"/*" => {
                depth += 1;
                i += 2;
            }
            b"*/" => {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    b.len()
}

/// The end of a string whose body starts at `i`: just after the closing `"`.
/// A `\` escapes the byte after it.
fn string_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    b.len()
}

/// For the `'` at `i`, the end of its character literal, such as `'}'`,
/// `'é'`, `'\''` or `'\u{7d}'`; `None` for a lifetime or a label.
fn char_end(src: &str, i: usize) -> Option<usize> {
    let b = src.as_bytes();
    let first = src[i + 1..].chars().next()?;
    if first == '\\' {
        // The escaped byte, then anything up to the closing quote.
        let after = i + 3;
        let close = b.get(after..)?.iter().position(|&c| c == b'\'')?;
        return Some(after + close + 1);
    }
    let next = i + 1 + first.len_utf8();
    (b.get(next) == Some(&b'\'')).then_some(next + 1)
}

/// For a word starting at `i`, the end of the literal it prefixes: `b"…"`,
/// `b'…'`, `c"…"` (or `c'…'`, which Rust lacks), or a raw string `r"…"`, `r#"…"#`, `br#"…"#` or `cr#"…"#`
/// with any number of `#`. `None` when the word is only a word.
fn prefixed_literal_end(src: &str, i: usize) -> Option<usize> {
    let b = src.as_bytes();
    let (raw, at) = match (b[i], b.get(i + 1)) {
        (b'r', _) => (true, i + 1),
        (b'b' | b'c', Some(b'r')) => (true, i + 2),
        (b'b' | b'c', _) => (false, i + 1),
        _ => return None,
    };
    if raw {
        let hashes = b[at..].iter().take_while(|&&c| c == b'#').count();
        let open = at + hashes;
        if b.get(open) != Some(&b'"') {
            return None;
        }
        let close = format!("\"{}", "#".repeat(hashes));
        let body = open + 1;
        return Some(src[body..].find(&close).map_or(b.len(), |n| body + n + close.len()));
    }
    match b.get(at) {
        Some(b'"') => Some(string_end(b, at + 1)),
        Some(b'\'') => char_end(src, at),
        _ => None,
    }
}

/// True when `toks` starts with the attribute `#[cfg(test)]`.
fn is_cfg_test(src: &str, toks: &[Token]) -> bool {
    const SHAPE: [Kind; 7] = [
        Kind::Punct(b'#'),
        Kind::Open(b'['),
        Kind::Word,
        Kind::Open(b'('),
        Kind::Word,
        Kind::Close(b')'),
        Kind::Close(b']'),
    ];
    toks.len() >= SHAPE.len()
        && toks.iter().zip(SHAPE).all(|(t, k)| t.kind == k)
        && &src[toks[2].start..toks[2].end] == "cfg"
        && &src[toks[4].start..toks[4].end] == "test"
}

/// The index just past the bracket group opening at `k`, or `k` when no group
/// opens there.
fn skip_group(toks: &[Token], k: usize) -> usize {
    if !matches!(toks.get(k).map(|t| t.kind), Some(Kind::Open(_))) {
        return k;
    }
    let mut depth = 0usize;
    for (j, t) in toks.iter().enumerate().skip(k) {
        match t.kind {
            Kind::Open(_) => depth += 1,
            Kind::Close(_) => {
                depth -= 1;
                if depth == 0 {
                    return j + 1;
                }
            }
            _ => {}
        }
    }
    toks.len()
}

/// False for an item that ends only at its `;` though it may hold braces:
/// `use`, `const` and `static` items, type aliases and `let` statements.
/// `k` is the item's first token, after its `#[cfg(test)]`.
fn ends_in_block(src: &str, toks: &[Token], mut k: usize) -> bool {
    let word = |k: usize| toks.get(k).filter(|t| t.kind == Kind::Word).map(|t| &src[t.start..t.end]);
    loop {
        if toks.get(k).map(|t| t.kind) == Some(Kind::Punct(b'#')) {
            k = skip_group(toks, k + 1);
        } else if word(k) == Some("pub") {
            k = skip_group(toks, k + 1);
        } else {
            break;
        }
    }
    match word(k) {
        Some("use" | "static" | "type" | "let") => false,
        Some("const") => matches!(word(k + 1), Some("fn" | "unsafe" | "async" | "extern")),
        _ => true,
    }
}

/// The index of the last token of the item whose first token is `k`.
fn item_end(src: &str, toks: &[Token], k: usize) -> Result<usize, Unclosed> {
    let block = ends_in_block(src, toks, k);
    let mut depth = 0usize;
    for (j, t) in toks.iter().enumerate().skip(k) {
        match t.kind {
            Kind::Open(_) => depth += 1,
            Kind::Close(c) => {
                depth = depth.checked_sub(1).ok_or(Unclosed)?;
                if depth == 0 && c == b'}' && block {
                    return Ok(j);
                }
            }
            Kind::Punct(b';') if depth == 0 => return Ok(j),
            _ => {}
        }
    }
    Err(Unclosed)
}

/// The bytes an item from `start` to `end` takes: from the start of its line
/// when only blanks precede it there, and then through the line terminator
/// when only blanks follow it.
fn removal(src: &str, start: usize, end: usize) -> Range<usize> {
    let line = src[..start].rfind('\n').map_or(0, |n| n + 1);
    if !src[line..start].bytes().all(|c| c == b' ' || c == b'\t') {
        return start..end;
    }
    let line_end = src[end..].find('\n').map_or(src.len(), |n| end + n + 1);
    if src[end..line_end].trim().is_empty() { line..line_end } else { line..end }
}

/// The byte ranges of the `#[cfg(test)]` items of `src`, in order. An item
/// inside another is part of it.
fn test_items(src: &str, toks: &[Token]) -> Result<Vec<Range<usize>>, Unclosed> {
    let mut items = Vec::new();
    let mut k = 0;
    while let Some(rest) = toks.get(k..) {
        if is_cfg_test(src, rest) {
            let start = toks[k].start;
            k = item_end(src, toks, k + 7)?;
            items.push(removal(src, start, toks[k].end));
        }
        k += 1;
    }
    Ok(items)
}

/// The `mod NAME;` declarations of `src`, each marked test when it lies in
/// one of `items`.
fn mod_decls(src: &str, toks: &[Token], items: &[Range<usize>]) -> Vec<ModDecl> {
    let word = |k: usize| toks.get(k).filter(|t| t.kind == Kind::Word).map(|t| &src[t.start..t.end]);
    let mut decls = Vec::new();
    // The inline modules open around the current token, each with the brace
    // depth inside it.
    let mut inline: Vec<(&str, usize)> = Vec::new();
    let mut depth = 0usize;
    for (k, t) in toks.iter().enumerate() {
        match t.kind {
            Kind::Open(b'{') => depth += 1,
            Kind::Close(b'}') => {
                if inline.last().is_some_and(|&(_, d)| d == depth) {
                    inline.pop();
                }
                depth = depth.saturating_sub(1);
            }
            Kind::Word if word(k) == Some("mod") => {
                let Some(name) = word(k + 1) else { continue };
                match toks.get(k + 2).map(|t| t.kind) {
                    Some(Kind::Punct(b';')) => {
                        let mut path: Vec<String> = inline.iter().map(|&(n, _)| n.to_string()).collect();
                        path.push(name.to_string());
                        let test = items.iter().any(|r| r.contains(&t.start));
                        decls.push(ModDecl { path, test });
                    }
                    Some(Kind::Open(b'{')) => inline.push((name, depth + 1)),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    decls
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stripped(src: &str) -> String {
        strip(src).unwrap().text
    }

    fn tokens(src: &str) -> Vec<(Kind, &str)> {
        lex(src).iter().map(|t| (t.kind, &src[t.start..t.end])).collect()
    }

    #[test]
    fn the_lexer_takes_each_literal_whole_and_tells_a_lifetime_from_a_character() {
        let src = r##"'\'' 'é' '\u{7d}' '\\' 'a "\"}" b"\\" b'\'' br#"}"# c"}" cr"}" r"\" x /* /* */ */ é_y / w // z"##;
        let want = [
            (Kind::Literal, r"'\''"),
            (Kind::Literal, "'é'"),
            (Kind::Literal, r"'\u{7d}'"),
            (Kind::Literal, r"'\\'"),
            (Kind::Lifetime, "'a"),
            (Kind::Literal, r#""\"}""#),
            (Kind::Literal, r#"b"\\""#),
            (Kind::Literal, r"b'\''"),
            (Kind::Literal, r##"br#"}"#"##),
            (Kind::Literal, r#"c"}""#),
            (Kind::Literal, r#"cr"}""#),
            (Kind::Literal, r#"r"\""#),
            (Kind::Word, "x"),
            (Kind::Word, "é_y"),
            (Kind::Punct(b'/'), "/"),
            (Kind::Word, "w"),
        ];
        assert_eq!(tokens(src), want);
        let want = [(Kind::Punct(b'#'), "#"), (Kind::Open(b'['), "["), (Kind::Close(b']'), "]"), (Kind::Punct(b';'), ";")];
        assert_eq!(tokens("#[];"), want);
    }

    #[test]
    fn a_source_without_test_items_is_kept_byte_for_byte() {
        let src = "//! doc\nfn a() -> &'static str { \"}\" }\r\nconst C: char = '{';\n#[cfg(not(test))]\nfn b() {}";
        assert_eq!(stripped(src), src);
        assert!(strip(src).unwrap().mods.is_empty());
    }

    #[test]
    fn items_that_end_at_their_semicolon_keep_the_braces_inside_them() {
        let src = "#[cfg(test)]\nuse super::{a, b};\n\
                   #[cfg(test)]\nconst C: S = S { a: 1 };\n\
                   #[cfg(test)]\npub static T: [u8; 2] = [1, 2];\n\
                   #[cfg(test)]\ntype X = Y<{ 1 }>;\n\
                   #[cfg(test)]\nextern crate alloc;\n\
                   #[cfg(test)]\nconst _: () = { };\n\
                   #[cfg(test)]\nmod tests;\n\
                   #[cfg(test)]\n#[allow(unused)]\npub(crate) const D: S = S { a: 1 };\n\
                   fn k() {\n    #[cfg(test)]\n    let x = S { a: 1 };\n    g();\n}\n";
        assert_eq!(stripped(src), "fn k() {\n    g();\n}\n");
    }

    #[test]
    fn an_item_with_a_body_ends_at_its_body_not_at_a_semicolon_in_its_signature() {
        let src = "#[cfg(test)]\nfn f() -> [u8; 2] { [1, 2] }\n\
                   #[cfg(test)]\nconst fn g() -> u8 { 1 }\n\
                   #[cfg(test)]\nextern \"C\" { fn h(); }\n\
                   #[cfg(test)]\nmacro_rules! m { () => {}; }\n\
                   #[cfg(test)]\nstruct T(u8);\n\
                   #[cfg(test)]\nimpl T { fn i(&self) {} }\n\
                   fn k() {}\n";
        assert_eq!(stripped(src), "fn k() {}\n");
    }

    #[test]
    fn the_attribute_may_hold_spaces_and_more_attributes_may_follow_it() {
        let src = "#[ cfg ( test ) ]\n#[allow(dead_code)]\npub(crate) fn t() {}\n\
                   #[cfg(test)] #[test] fn u() {}\n\
                   #[cfg(test)]\n#[derive(Debug)]\npub(in crate::x) struct V { a: u8 }\n\
                   fn k() {}\n";
        assert_eq!(stripped(src), "fn k() {}\n");
    }

    #[test]
    fn an_indented_item_goes_with_its_indent_and_code_before_it_on_its_line_stays() {
        let src = "mod m {\n    #[cfg(test)]\n    fn t() {}\n    fn k() {}\n}\nfn a() {} #[cfg(test)] fn u() {}\nfn b() {}\n";
        assert_eq!(stripped(src), "mod m {\n    fn k() {}\n}\nfn a() {} \nfn b() {}\n");
    }

    #[test]
    fn code_after_the_closing_brace_stays_on_its_line() {
        assert_eq!(stripped("#[cfg(test)]\nfn t() {} fn k() {}\n"), " fn k() {}\n");
    }

    #[test]
    fn crlf_line_ends_trailing_blanks_and_a_last_line_without_an_end_are_removed_with_the_item() {
        assert_eq!(stripped("fn a() {}\r\n#[cfg(test)]\r\nmod t {\r\n}\r\nfn b() {}\r\n"), "fn a() {}\r\nfn b() {}\r\n");
        assert_eq!(stripped("fn a() {}\n#[cfg(test)]\nmod t {}  \t\nfn b() {}\n"), "fn a() {}\nfn b() {}\n");
        assert_eq!(stripped("fn a() {}\n#[cfg(test)]\nmod t {}"), "fn a() {}\n");
        assert_eq!(stripped("fn a() {}\n\t#[cfg(test)]\nmod t {}  "), "fn a() {}\n");
    }

    #[test]
    fn literals_beyond_the_acceptance_tests_do_not_end_the_match() {
        let src = r####"#[cfg(test)]
mod t {
    const A: char = '\u{7d}';
    const B: char = 'é';
    const C: char = '\\';
    const D: &[u8] = b"\"}";
    const E: u8 = b'\'';
    const F: u8 = b'\\';
    const G: &core::ffi::CStr = c"}";
    const H: &core::ffi::CStr = cr#"}"#;
    const I: &[u8] = br"}";
    const J: &str = "\\";
    fn k() { 'outer: loop { break 'outer; } }
    fn r#match() {}
    /** } */
    /*/ } */
}
fn after() {}
"####;
        assert_eq!(stripped(src), "fn after() {}\n");
    }

    #[test]
    fn a_word_that_starts_like_a_literal_prefix_is_a_word() {
        let src = "#[cfg(test)]\nfn t() { let bread = 1; let crate_ = 2; let r = 3; let b = r; let c = b; }\nfn k() {}\n";
        assert_eq!(stripped(src), "fn k() {}\n");
    }

    #[test]
    fn a_test_item_that_never_closes_or_closes_its_enclosing_block_fails() {
        for src in [
            "#[cfg(test)]\nmod t {\n",
            "#[cfg(test)]\nfn t() { let s = \"}\n",
            "#[cfg(test)]\nfn t() { let s = r#\"}\"; }\n",
            "#[cfg(test)]\nfn t() { /* /* } */ } \n",
            "#[cfg(test)]\nfn t() { let c = '\\\n",
            "#[cfg(test)]\n",
            "#[cfg(test)]\nconst C: u8 = 1\n",
            "#[cfg(test)]\nuse a::{b, c}\n",
            "struct S {\n    #[cfg(test)]\n    f: u8,\n}\n",
        ] {
            assert_eq!(strip(src), Err(Unclosed), "{src:?}");
        }
    }

    #[test]
    fn module_declarations_carry_their_inline_path_and_whether_they_are_under_cfg_test() {
        let src = "mod a;\n#[cfg(test)]\nmod tests;\npub(crate) mod b {\n    mod c;\n    #[cfg(test)]\n    mod d;\n}\n\
                   #[cfg(test)]\nmod t {\n    mod fixtures;\n}\nmod e { fn x() { if true {} } }\nmod f;\n\
                   // mod g;\nconst S: &str = \"mod h;\";\nmod i { mod j { } mod k; }\nextern crate alloc;\n";
        let got: Vec<(String, bool)> = strip(src).unwrap().mods.iter().map(|m| (m.path.join("/"), m.test)).collect();
        let want = [
            ("a", false),
            ("tests", true),
            ("b/c", false),
            ("b/d", true),
            ("t/fixtures", true),
            ("f", false),
            ("i/k", false),
        ];
        assert_eq!(got, want.map(|(p, t)| (p.to_string(), t)));
    }
}
