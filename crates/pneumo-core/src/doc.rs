//! The structured parts of a tracker document: YAML frontmatter, and the
//! `**Status:**` / `**Blocked by:**` lines of Matt Pocock's ticket template.
//! Everything else in a document is prose, and the core never reads it.

/// Splits a document into its frontmatter (without the `---` fences) and body.
pub fn split(text: &str) -> (Option<&str>, &str) {
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return (None, text);
    };
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return (Some(&rest[..offset]), &rest[offset + line.len()..]);
        }
        offset += line.len();
    }
    (None, text)
}

/// The value of a `**Name:** value` (or plain `Name: value`) line.
pub fn field<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    body.lines().find_map(|line| field_value(line, name))
}

/// Every value of a `**Name:**` line in `text`, in order. Used to compare the
/// status lines on both sides of an edit.
pub fn fields<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    text.lines()
        .filter_map(|line| field_value(line, name))
        .collect()
}

fn field_value<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let line = line.trim();
    let rest = line
        .strip_prefix("**")
        .and_then(|l| l.strip_prefix(name))
        .and_then(|l| l.strip_prefix(":**"))
        .or_else(|| line.strip_prefix(name).and_then(|l| l.strip_prefix(':')))?;
    Some(rest.trim())
}

/// Ticket numbers from a Blocked-by value: `"01, 03"`, `"01: Title, #3"`, or
/// `"None (can start immediately)"`.
pub fn blocked_by(value: &str) -> Vec<u32> {
    if value.to_ascii_lowercase().starts_with("none") {
        return Vec::new();
    }
    value
        .split(',')
        .filter_map(|part| {
            let digits: String = part
                .trim()
                .trim_start_matches('#')
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse().ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_frontmatter() {
        let (fm, body) = split("---\nroute: floor\n---\n\n# 01: Title\n");
        assert_eq!(fm, Some("route: floor\n"));
        assert_eq!(body, "\n# 01: Title\n");
    }

    #[test]
    fn no_frontmatter_is_all_body() {
        assert_eq!(split("# Title\n"), (None, "# Title\n"));
        assert_eq!(split("---\nunterminated\n"), (None, "---\nunterminated\n"));
    }

    #[test]
    fn reads_bold_and_plain_fields() {
        let body = "**What to build:** x\n\n**Status:** ready-for-agent\n";
        assert_eq!(field(body, "Status"), Some("ready-for-agent"));
        assert_eq!(field("Status: claimed\n", "Status"), Some("claimed"));
        assert_eq!(field("Statuses: x\n", "Status"), None);
    }

    #[test]
    fn parses_blocked_by() {
        assert_eq!(
            blocked_by("None (can start immediately)"),
            Vec::<u32>::new()
        );
        assert_eq!(blocked_by("01, 03"), vec![1, 3]);
        assert_eq!(blocked_by("01: Schema, #4"), vec![1, 4]);
    }
}
