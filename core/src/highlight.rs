//! Produce non-overlapping byte ranges. Source is never interpreted as HTML.
use regex::Regex;
use std::sync::LazyLock;

// Lex incomplete buffers too. A full syntax tree is only needed for API analysis.
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?x)
      (?P<comment>//[^\r\n]*|/\*(?:[^*]|\*+[^*/])*\**(?:\*/|\z))
    | (?P<string>"(?:[^"\\\r\n]|\\.)*"?|'(?:[^'\\\r\n]|\\.)*'?|`(?:[^`\\]|\\(?s:.))*`?)
    | (?P<literal>\b(?:true|false|null|undefined|NaN|Infinity|0[xX][\da-fA-F]+|\d+(?:\.\d+)?(?:[Ee][+-]?\d+)?)\b)
    | (?P<keyword>\b(?:as|async|await|break|case|catch|class|const|continue|debugger|default|delete|do|else|export|extends|finally|for|from|function|if|import|in|instanceof|let|new|of|return|static|super|switch|this|throw|try|typeof|var|void|while|with|yield)\b)
    "#).unwrap()
});

pub fn spans(source: &str) -> Vec<(usize, usize, &'static str)> {
    if source.len() > 512 * 1024 {
        return vec![];
    }
    let mut ranges = vec![];
    for capture in TOKENS.captures_iter(source) {
        if ranges.len() >= 5000 {
            return vec![];
        }
        for style in ["comment", "string", "literal", "keyword"] {
            if let Some(token) = capture.name(style) {
                ranges.push((token.start(), token.end(), style));
                break;
            }
        }
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn javascript_is_never_executed() {
        let code = "/* č */ const str = '<script>alert(1)</script>'; // 🍎\nthrow Error(123)";
        let tokens: Vec<_> = spans(code)
            .into_iter()
            .map(|(a, b, k)| (&code[a..b], k))
            .collect();
        assert_eq!(tokens[0], ("/* č */", "comment"));
        assert!(tokens.contains(&("const", "keyword")));
        assert!(tokens.contains(&("'<script>alert(1)</script>'", "string")));
        assert!(tokens.contains(&("123", "literal")));
    }
    #[test]
    fn invalid_or_long_input_is_editable() {
        for code in ["/*", "const x = '", "💡", "const f=()=>{"] {
            for (a, b, _) in spans(code) {
                assert!(code.get(a..b).is_some());
            }
        }
        assert!(spans(&"let x;".repeat(100000)).is_empty());
    }
}
