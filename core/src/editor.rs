//! Source ranges use UTF-8 bytes. Textarea selections count UTF-16 code units.
use std::ops::Range;

/// Preserve the spelling of script titles, including spaces and Unicode.
/// The native library validates the final name and requires a lowercase suffix.
pub fn script_filename(input: &str) -> Option<String> {
    let name = input.trim();
    if name.is_empty() {
        return None;
    }
    let base = match name.rsplit_once('.') {
        Some((base, suffix)) if suffix.eq_ignore_ascii_case("js") => base,
        _ => name,
    };
    Some(format!("{base}.js"))
}

/// Keep the exact disk bytes for optimistic writes. The textarea reports LF
/// even for files loaded with CRLF or legacy Mac line endings.
#[derive(Clone, Default)]
pub struct Saved {
    pub filename: String,
    raw: String,
    pub disk: bool,
}

impl Saved {
    pub fn new(filename: String, raw: String, disk: bool) -> Self {
        Self {
            filename,
            raw,
            disk,
        }
    }
    pub fn differs(&self, filename: &str, text: &str) -> bool {
        self.filename != filename
            || (self.raw != text && (!self.raw.contains('\r') || normalize(&self.raw) != text))
    }
    pub fn original(&self, filename: &str) -> Option<String> {
        (self.disk && self.filename == filename).then(|| self.raw.clone())
    }
    pub fn encode(&self, text: String) -> String {
        if self.raw == text || !self.raw.contains('\r') {
            return text;
        }
        if normalize(&self.raw) == text {
            return self.raw.clone();
        }
        if self.raw.contains("\r\n") {
            text.replace('\n', "\r\n")
        } else if !self.raw.contains('\n') {
            text.replace('\n', "\r")
        } else {
            text
        }
    }
}
pub fn normalize(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_owned();
    }
    let mut normalized = String::with_capacity(text.len());
    let mut segments = text.split('\r');
    normalized.push_str(segments.next().unwrap_or_default());
    for segment in segments {
        normalized.push('\n');
        normalized.push_str(segment.strip_prefix('\n').unwrap_or(segment));
    }
    normalized
}

pub fn find(source: &str, query: &str) -> Vec<Range<usize>> {
    if query.is_empty() || source.is_empty() {
        return vec![];
    }
    let Ok(search) = regex::RegexBuilder::new(&regex::escape(query))
        .case_insensitive(true)
        .build()
    else {
        return vec![];
    };
    search.find_iter(source).map(|m| m.range()).collect()
}

pub fn selection(source: &str, hit: Range<usize>) -> (u32, u32) {
    let a = source[..hit.start].encode_utf16().count() as u32;
    (a, a + source[hit].encode_utf16().count() as u32)
}

fn byte_at(source: &str, offset: u32) -> Option<usize> {
    let mut left = offset as usize;
    for (i, c) in source.char_indices() {
        if left == 0 {
            return Some(i);
        }
        left = left.checked_sub(c.len_utf16())?;
    }
    (left == 0).then_some(source.len())
}

pub fn selected(source: &str, a: u32, b: u32) -> Option<&str> {
    source.get(byte_at(source, a)?..byte_at(source, b)?)
}

#[derive(Debug, PartialEq)]
pub struct Edit {
    pub start: u32,
    pub end: u32,
    pub replacement: String,
    pub selection: (u32, u32),
}

/// Preserve leading whitespace on Enter. Leave plain newlines to the WebView.
pub fn newline(source: &str, a: u32, b: u32, unit: &str) -> Option<Edit> {
    let start = byte_at(source, a)?;
    let end = byte_at(source, b)?;
    source.get(start..end)?;
    let line = source[..start].rsplit('\n').next()?;
    let prefix = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
    let closing = match line.trim_end().chars().next_back() {
        Some('{') => Some('}'),
        Some('[') => Some(']'),
        Some('(') => Some(')'),
        _ => None,
    };
    if prefix.is_empty() && closing.is_none() {
        return None;
    }
    let mut replacement = format!("\n{prefix}");
    if closing.is_some() {
        replacement.push_str(unit);
    }
    let cursor = a + replacement.encode_utf16().count() as u32;
    if closing.is_some_and(|c| source[end..].starts_with(c)) {
        replacement.push('\n');
        replacement.push_str(prefix);
    }
    Some(Edit {
        start: a,
        end: b,
        replacement,
        selection: (cursor, cursor),
    })
}

/// Toggle line comments as one edit. Browser selection offsets count UTF-16
/// units, while Rust slices use byte offsets.
pub fn toggle_comment(source: &str, a: u32, b: u32) -> Option<Edit> {
    let start = byte_at(source, a)?;
    let end = byte_at(source, b)?;
    let selected = source.get(start..end)?;
    let from = source[..start].rfind('\n').map_or(0, |i| i + 1);
    let to = if selected.ends_with('\n') {
        end - 1
    } else {
        end + source[end..].find('\n').unwrap_or(source.len() - end)
    };
    let block = &source[from..to];
    let (begin, finish) = selection(source, from..to);
    let multiline = block.contains('\n');
    let body = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let uncomment = block.split('\n').all(|line| {
        let text = &line[body(line)..];
        (multiline && text.is_empty()) || text.starts_with("//")
    });
    let mut replacement = String::new();
    let mut offsets = [a, b];
    let mut position = begin;
    for (number, line) in block.split('\n').enumerate() {
        if number > 0 {
            replacement.push('\n');
            position += 1;
        }
        let (prefix, text) = line.split_at(body(line));
        replacement.push_str(prefix);
        position += prefix.len() as u32;
        if multiline && text.is_empty() {
            continue;
        }
        let rest = if uncomment {
            let removed = if text.starts_with("// ") { 3 } else { 2 };
            for offset in &mut offsets {
                if *offset > position {
                    *offset = offset.saturating_sub(removed).max(position);
                }
            }
            &text[removed as usize..]
        } else {
            for offset in &mut offsets {
                if *offset >= position {
                    *offset += 3;
                }
            }
            replacement.push_str("// ");
            position += 3;
            text
        };
        replacement.push_str(rest);
        position += rest.encode_utf16().count() as u32;
    }
    (replacement != block).then_some(Edit {
        start: begin,
        end: finish,
        replacement,
        selection: (offsets[0], offsets[1]),
    })
}

pub fn indent(
    source: &str,
    a: u32,
    b: u32,
    unit: &str,
    width: usize,
    outdent: bool,
) -> Option<Edit> {
    let start = byte_at(source, a)?;
    let end = byte_at(source, b)?;
    let text = source.get(start..end)?;
    if !outdent && !text.contains('\n') {
        let cursor = a + unit.encode_utf16().count() as u32;
        return Some(Edit {
            start: a,
            end: b,
            replacement: unit.into(),
            selection: (cursor, cursor),
        });
    }
    let from = source[..start].rfind('\n').map_or(0, |i| i + 1);
    let to = if text.ends_with('\n') {
        end
    } else {
        end + source[end..].find('\n').unwrap_or(source.len() - end)
    };
    let block = &source[from..to];
    let mut first = 0;
    let mut total = 0;
    let mut last_delta = 0;
    let mut replacement = String::new();
    for (i, line) in block.split_inclusive('\n').enumerate() {
        let delta = if outdent {
            let count = if line.starts_with('\t') {
                1
            } else {
                line.bytes().take(width).take_while(|b| *b == b' ').count()
            };
            replacement.push_str(&line[count..]);
            -(count as i32)
        } else {
            replacement.push_str(unit);
            replacement.push_str(line);
            unit.len() as i32
        };
        if i == 0 {
            first = delta;
        }
        last_delta = delta;
        total += delta;
    }
    if replacement == block {
        return None;
    }
    let (begin, finish) = selection(source, from..to);
    let left = a.saturating_add_signed(first).max(begin);
    // A selection ending inside removed whitespace stops at the new line start.
    let mut right = b.saturating_add_signed(total);
    if outdent && !text.ends_with('\n') {
        let line_start = source[..end].rfind('\n').map_or(0, |i| i + 1);
        let before = source[..line_start].encode_utf16().count() as u32;
        right = right.max(before.saturating_add_signed(total - last_delta));
    }
    Some(Edit {
        start: begin,
        end: finish,
        replacement,
        selection: (left, right.max(left)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_mixed_line_endings_preserve_search_and_browser_offsets() {
        let start = "č🐈\r\nα\r\r\n".repeat(60_000);
        let source = normalize(&format!("{start}Příliš 🐈\r"));
        let prefix = "č🐈\nα\n\n".repeat(60_000);
        assert_eq!(source, format!("{prefix}Příliš 🐈\n"));
        let hit = find(&source, "PŘÍLIŠ 🐈").pop().unwrap();
        let (a, b) = selection(&source, hit);
        assert_eq!(a, 7 * 60_000);
        assert_eq!(selected(&source, a, b), Some("Příliš 🐈"));
    }
    #[test]
    fn script_titles_keep_one_extension_when_opened_and_saved() {
        for name in [" Příliš č. 2 ", "Příliš č. 2.JS", "Příliš č. 2.js"] {
            let file = script_filename(name).unwrap();
            assert_eq!(file, "Příliš č. 2.js");
            assert_eq!(script_filename(&file).as_ref(), Some(&file));
        }
        assert_eq!(script_filename("  "), None);
        assert_eq!(script_filename("a.jsx").unwrap(), "a.jsx.js");
    }

    #[test]
    fn saved_state_tracks_undo_rename_and_disk_identity() {
        let saved = Saved::new("x.js".into(), "🐈\r\nconsole.log(1);\r\n".into(), true);
        let text = "🐈\nconsole.log(1);\n";
        assert!(!saved.differs("x.js", text));
        assert!(saved.differs("x.js", "changed"));
        assert!(saved.differs("y.js", text));
        assert_eq!(saved.original("y.js"), None);
        assert_eq!(saved.original("x.js"), Some(saved.encode(text.into())));
        assert_eq!(saved.encode("x\ny".into()), "x\r\ny");
        let remote = Saved::new("x.js".into(), text.into(), false);
        assert!(!remote.differs("x.js", text));
        assert_eq!(remote.original("x.js"), None);
        assert!(remote.differs("x.js", ""));
        let mixed = Saved::new("a".into(), "a\rb\r\nc\n".into(), true);
        assert_eq!(mixed.encode("a\nb\nc\n".into()), "a\rb\r\nc\n");
    }
    #[test]
    fn unicode_literal_find() {
        let src = "🐈 ŘÁD.[x] řád.[X]";
        let hits = find(src, "řád.[x]");
        assert_eq!(hits.len(), 2);
        let (a, b) = selection(src, hits[0].clone());
        assert_eq!((a, b), (3, 10));
        assert_eq!(selected(src, a, b), Some("ŘÁD.[x]"));
        assert!(selected(src, 1, 2).is_none());
        assert!(find(src, "").is_empty());
        assert_eq!(find(&"🐈".repeat(150000), "🐈").len(), 150000);
    }
    #[test]
    fn indent_selected_lines_skips_next_line_boundary() {
        let edit = indent("🐈\nx\ny", 0, 5, "  ", 2, false).unwrap();
        assert_eq!(edit.replacement, "  🐈\n  x\n");
        assert_eq!(edit.selection, (2, 9));
        let undo = indent(&edit.replacement, 2, 9, "  ", 2, true).unwrap();
        assert_eq!(undo.replacement, "🐈\nx\n");
        assert_eq!(undo.selection, (0, 5));
    }
    #[test]
    fn enter_keeps_indentation_and_splits_matching_brackets() {
        let edit = newline("🐈\n  {}", 6, 6, "  ").unwrap();
        assert_eq!(edit.replacement, "\n    \n  ");
        assert_eq!(edit.selection, (11, 11));
        assert_eq!(
            newline("\tcall(x)", 6, 7, "\t").unwrap().replacement,
            "\n\t\t\n\t"
        );
        assert_eq!(newline("  foo", 5, 5, "  ").unwrap().replacement, "\n  ");
        assert!(newline("foo", 3, 3, "  ").is_none());
        assert!(newline("🐈", 1, 1, "  ").is_none());
    }

    #[test]
    fn comment_selection_preserves_unicode_indentation_and_next_line() {
        let src = "🐈\n  x\n\n\t// y\nz";
        let edit = toggle_comment(src, 5, 14).unwrap();
        assert_eq!((edit.start, edit.end), (3, 13));
        assert_eq!(edit.replacement, "  // x\n\n\t// // y");
        assert_eq!(edit.selection, (8, 20));
        let undo = toggle_comment("🐈\n  // x\n\n\t// // y\nz", 8, 20).unwrap();
        assert_eq!(undo.replacement, "  x\n\n\t// y");
        assert_eq!(undo.selection, (5, 14));
        assert!(toggle_comment(src, 1, 2).is_none());
    }

    #[test]
    fn comment_cursor_and_compact_comments() {
        let edit = toggle_comment("  🐈", 4, 4).unwrap();
        assert_eq!(edit.replacement, "  // 🐈");
        assert_eq!(edit.selection, (7, 7));
        let edit = toggle_comment("  //x", 3, 3).unwrap();
        assert_eq!(edit.replacement, "  x");
        assert_eq!(edit.selection, (2, 2));
        assert_eq!(toggle_comment("", 0, 0).unwrap().replacement, "// ");
        assert!(toggle_comment(" \n\t", 0, 3).is_none());
    }

    #[test]
    fn tab_and_shift_tab() {
        let edit = indent("🐈a", 2, 3, "\t", 4, false).unwrap();
        assert_eq!(edit.selection, (3, 3));
        assert_eq!(
            indent("    cat", 2, 2, "\t", 4, true).unwrap().selection,
            (0, 0)
        );
        assert_eq!(
            indent("\ta\n  b", 1, 4, " ", 2, true).unwrap().selection,
            (0, 2)
        );
        assert_eq!(
            indent("    cat", 0, 1, " ", 4, true).unwrap().selection,
            (0, 0)
        );
        assert!(indent("🐈", 1, 2, " ", 2, true).is_none());
    }
}
