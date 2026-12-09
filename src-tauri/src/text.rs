/// Utilities for turning scraped/HTML job descriptions into readable text.

pub fn html_to_text(input: &str) -> String {
    // Some boards (e.g. Greenhouse) deliver double-escaped markup: `&lt;p&gt;` and `&amp;amp;`.
    let once = decode_entities(input);
    let twice = decode_entities(&once);
    let decoded = if twice != once { twice } else { once };
    let stripped = strip_tags(&decoded);
    normalize_ws(&stripped)
}

pub fn decode_entities(input: &str) -> String {
    let bytes: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c != '&' {
            out.push(c);
            i += 1;
            continue;
        }
        // find closing ';' within a small window
        let mut j = i + 1;
        let mut found = None;
        while j < bytes.len() && j - i <= 12 {
            if bytes[j] == ';' {
                found = Some(j);
                break;
            }
            if bytes[j] == '&' || bytes[j].is_whitespace() {
                break;
            }
            j += 1;
        }
        let Some(end) = found else {
            out.push(c);
            i += 1;
            continue;
        };
        let entity: String = bytes[i + 1..end].iter().collect();
        let replacement = match entity.as_str() {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" | "#160" => Some(' '),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "hellip" => Some('…'),
            "lsquo" => Some('‘'),
            "rsquo" => Some('’'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            "bull" => Some('•'),
            "middot" => Some('·'),
            "copy" => Some('©'),
            "reg" => Some('®'),
            "trade" => Some('™'),
            "euro" => Some('€'),
            "pound" => Some('£'),
            "times" => Some('×'),
            "divide" => Some('÷'),
            _ => {
                if let Some(hex) = entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                } else if let Some(dec) = entity.strip_prefix('#') {
                    dec.parse::<u32>().ok().and_then(char::from_u32)
                } else {
                    None
                }
            }
        };
        match replacement {
            Some(ch) => {
                out.push(ch);
                i = end + 1;
            }
            None => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

pub fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    let mut last_was_newline = false;

    for ch in input.chars() {
        if !in_tag {
            if ch == '<' {
                in_tag = true;
                tag_buf.clear();
            } else {
                if ch == '\n' {
                    if !last_was_newline {
                        out.push('\n');
                        last_was_newline = true;
                    }
                } else {
                    out.push(ch);
                    last_was_newline = false;
                }
            }
        } else if ch == '>' {
            in_tag = false;
            let name = tag_buf
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let block = matches!(
                name.as_str(),
                "p" | "div"
                    | "br"
                    | "li"
                    | "ul"
                    | "ol"
                    | "tr"
                    | "table"
                    | "section"
                    | "article"
                    | "blockquote"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
            );
            if block && !last_was_newline {
                out.push('\n');
                last_was_newline = true;
            }
        } else {
            tag_buf.push(ch);
            if tag_buf.len() > 200 {
                in_tag = false;
            }
        }
    }
    out
}

pub fn normalize_ws(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut blank_run = 0;
    for line in input.lines() {
        let collapsed = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.is_empty() {
            blank_run += 1;
            if blank_run > 1 {
                continue;
            }
        } else {
            blank_run = 0;
        }
        out.push_str(collapsed.trim_end());
        out.push('\n');
    }
    out.trim().to_string()
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Case-insensitive phrase search that avoids matching inside longer words
/// (e.g. "rust" does not match "trust", "go" does not match "governance").
pub fn contains_phrase(haystack: &str, needle: &str) -> bool {
    contains_phrase_in(&haystack.to_lowercase(), needle)
}

/// `contains_phrase` for callers that already lowercased the haystack once and
/// search for many needles (scoring does ~30 lookups per posting).
pub fn contains_phrase_in(lower_haystack: &str, needle: &str) -> bool {
    let needle = needle.trim().to_lowercase();
    if needle.is_empty() {
        return false;
    }
    let haystack = lower_haystack;
    if needle
        .chars()
        .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
    {
        let mut start = 0;
        while let Some(pos) = haystack[start..].find(&needle) {
            let abs = start + pos;
            let before_ok = haystack[..abs]
                .chars()
                .next_back()
                .map(|c| !is_word_char(c))
                .unwrap_or(true);
            let after = abs + needle.len();
            let after_ok = haystack[after..]
                .chars()
                .next()
                .map(|c| !is_word_char(c))
                .unwrap_or(true);
            if before_ok && after_ok {
                return true;
            }
            start = abs + needle.len().max(1);
            if start >= haystack.len() {
                break;
            }
        }
        false
    } else {
        haystack.contains(&needle)
    }
}

pub fn truncate(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let mut out: String = input.chars().take(max_chars).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_double_escaped_html() {
        let raw = "&lt;div&gt;&lt;p&gt;Hello &amp;amp; welcome&lt;/p&gt;&lt;/div&gt;";
        let text = html_to_text(raw);
        assert!(text.contains("Hello & welcome"), "got: {text}");
    }

    #[test]
    fn strips_tags() {
        let raw = "<p>One</p><p>Two<br/>Three</p>";
        let text = html_to_text(raw);
        assert_eq!(text, "One\nTwo\nThree");
    }

    #[test]
    fn phrase_matching_respects_boundaries() {
        assert!(contains_phrase("We love Rust here", "rust"));
        assert!(!contains_phrase("Do not trust anyone", "rust"));
        assert!(contains_phrase("Experience with C++ required", "c++"));
        assert!(contains_phrase("Node.js and TypeScript", "node.js"));
    }
}
