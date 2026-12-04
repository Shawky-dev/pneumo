//! Glob matching with opencode's semantics: `*` matches any run of characters,
//! `/` included, and `?` matches one character. The Claude-side hook and the
//! generated opencode permissions share this matcher, so a pattern means the
//! same thing on both sides of the tube.

pub fn matches(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let mut backtrack: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            backtrack = Some((pi, ti));
            pi += 1;
        } else if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if let Some((star, mark)) = backtrack {
            pi = star + 1;
            ti = mark + 1;
            backtrack = Some((star, mark + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// Whether two patterns can match a common path. Conservative: it may answer
/// yes when no such path exists (overlapping tickets then wait their turn),
/// and it never answers no when one does.
pub fn may_overlap(a: &str, b: &str) -> bool {
    let (pa, pb) = (literal_prefix(a), literal_prefix(b));
    match (pa.len() == a.len(), pb.len() == b.len()) {
        (true, true) => a == b,
        (true, false) => matches(b, a),
        (false, true) => matches(a, b),
        (false, false) => pa.starts_with(pb) || pb.starts_with(pa),
    }
}

fn literal_prefix(pattern: &str) -> &str {
    &pattern[..pattern.find(['*', '?']).unwrap_or(pattern.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn star_crosses_slashes() {
        assert!(matches(
            ".scratch/*/issues/*",
            ".scratch/auth/issues/01-login.md"
        ));
        assert!(matches("*", "src/deep/file.rs"));
        assert!(matches("docs/adr/*", "docs/adr/0001-x.md"));
        assert!(!matches("docs/adr/*", "docs/other.md"));
    }

    #[test]
    fn literal_and_question_mark() {
        assert!(matches("GLOSSARY.md", "GLOSSARY.md"));
        assert!(!matches("GLOSSARY.md", "src/GLOSSARY.md"));
        assert!(matches("*GLOSSARY.md", "src/GLOSSARY.md"));
        assert!(matches("a?c", "abc"));
        assert!(!matches("a?c", "ac"));
    }

    #[test]
    fn backtracks_across_repeated_text() {
        assert!(matches("find *-exec*", "find . -name x -exec rm {} ;"));
        assert!(matches("*a*b", "aaab"));
        assert!(!matches("*a*b", "aaa"));
    }

    #[test]
    fn overlap_is_exact_for_literals() {
        assert!(may_overlap("src/a.rs", "src/a.rs"));
        assert!(!may_overlap("src/a.rs", "src/a.rs.bak"));
    }

    #[test]
    fn overlap_glob_against_literal() {
        assert!(may_overlap("src/auth/*", "src/auth/login.rs"));
        assert!(!may_overlap("src/auth/*", "src/billing/invoice.rs"));
    }

    #[test]
    fn overlap_glob_against_glob_uses_prefixes() {
        assert!(may_overlap("src/*", "src/auth/*"));
        assert!(!may_overlap("src/auth/*", "src/billing/*"));
    }
}
