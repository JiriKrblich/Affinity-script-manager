//! Source ranges use UTF-8 bytes. Textarea selections count UTF-16 code units.
use std::ops::Range;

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
