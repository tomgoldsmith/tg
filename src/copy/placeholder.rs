use std::collections::{BTreeMap, HashSet};
use std::fmt;

/// A piece of copy text: wording to match as written, or a `{name}` token that stands for
/// whatever the code puts there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Literal(String),
    Placeholder(String),
}

/// Splits `text` into literals and `{name}` placeholders. `{{` and `}}` are literal braces, and
/// a brace that opens or closes no placeholder is kept as written.
pub fn parse(text: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut literal = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("{{") || rest.starts_with("}}") {
            literal.push(c);
            rest = &rest[2..];
            continue;
        }
        if c == '{'
            && let Some(close) = rest[1..].find(['{', '}'])
            && close > 0
            && rest[1 + close..].starts_with('}')
        {
            if !literal.is_empty() {
                segments.push(Segment::Literal(std::mem::take(&mut literal)));
            }
            segments.push(Segment::Placeholder(rest[1..1 + close].to_owned()));
            rest = &rest[close + 2..];
            continue;
        }
        literal.push(c);
        rest = &rest[c.len_utf8()..];
    }
    if !literal.is_empty() {
        segments.push(Segment::Literal(literal));
    }
    segments
}

fn counts(text: &str) -> BTreeMap<String, i64> {
    let mut counts = BTreeMap::new();
    for segment in parse(text) {
        if let Segment::Placeholder(name) = segment {
            *counts.entry(name).or_insert(0) += 1;
        }
    }
    counts
}

/// How a candidate's placeholders differ from a reference text's, each token once per
/// occurrence and sorted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderDiff {
    /// In the reference but not the candidate.
    pub missing: Vec<String>,
    /// In the candidate but not the reference.
    pub extra: Vec<String>,
}

/// `None` when `candidate` holds the same multiset of placeholders as `reference`.
pub fn diff(reference: &str, candidate: &str) -> Option<PlaceholderDiff> {
    let mut balance = counts(reference);
    for (name, n) in counts(candidate) {
        *balance.entry(name).or_insert(0) -= n;
    }
    let mut missing = Vec::new();
    let mut extra = Vec::new();
    for (name, n) in balance {
        let side = if n > 0 { &mut missing } else { &mut extra };
        side.extend(std::iter::repeat_n(name, n.unsigned_abs() as usize));
    }
    (!missing.is_empty() || !extra.is_empty()).then_some(PlaceholderDiff { missing, extra })
}

impl fmt::Display for PlaceholderDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tokens = |names: &[String]| {
            names
                .iter()
                .map(|n| format!("{{{n}}}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut parts = Vec::new();
        if !self.missing.is_empty() {
            parts.push(format!("missing {}", tokens(&self.missing)));
        }
        if !self.extra.is_empty() {
            parts.push(format!("extra {}", tokens(&self.extra)));
        }
        f.write_str(&parts.join("; "))
    }
}

/// Where a copy text occurs in a file: byte offsets and the 1-based line it starts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub start: usize,
    pub end: usize,
    pub line: usize,
}

impl Match {
    /// Whether `other` lies wholly inside this match.
    pub fn contains(&self, other: &Match) -> bool {
        self.start <= other.start && other.end <= self.end
    }
}

/// Every place `text` occurs in `haystack`, leftmost first and not overlapping. Literal wording
/// must match exactly, line breaks included; each placeholder matches a run of one or more
/// characters within one line.
pub fn find_all(haystack: &str, text: &str) -> Vec<Match> {
    let segments = parse(text);
    if segments.is_empty() {
        return Vec::new();
    }
    let mut matches = Vec::new();
    let mut pos = 0;
    while pos < haystack.len() {
        let start = match &segments[0] {
            Segment::Literal(first) => match haystack[pos..].find(first.as_str()) {
                Some(offset) => pos + offset,
                None => break,
            },
            Segment::Placeholder(_) => pos,
        };
        let mut failed = HashSet::new();
        match match_at(haystack, start, &segments, &mut failed) {
            Some(end) => {
                let line = haystack[..start].matches('\n').count() + 1;
                matches.push(Match { start, end, line });
                pos = end;
            }
            None => {
                let step = haystack[start..].chars().next().map_or(1, char::len_utf8);
                pos = start + step;
            }
        }
    }
    matches
}

/// The end of the shortest match of `segments` starting at `pos`. `failed` remembers the
/// (segments left, position) pairs already ruled out, which keeps several placeholders on a
/// long line from retrying the same split over and over.
fn match_at(
    haystack: &str,
    pos: usize,
    segments: &[Segment],
    failed: &mut HashSet<(usize, usize)>,
) -> Option<usize> {
    let Some((first, rest)) = segments.split_first() else {
        return Some(pos);
    };
    if failed.contains(&(segments.len(), pos)) {
        return None;
    }
    let found = match first {
        Segment::Literal(literal) => {
            if haystack[pos..].starts_with(literal.as_str()) {
                match_at(haystack, pos + literal.len(), rest, failed)
            } else {
                None
            }
        }
        Segment::Placeholder(_) => haystack[pos..]
            .char_indices()
            .take_while(|(_, c)| !matches!(c, '\n' | '\r'))
            .find_map(|(i, c)| match_at(haystack, pos + i + c.len_utf8(), rest, failed)),
    };
    if found.is_none() {
        failed.insert((segments.len(), pos));
    }
    found
}

/// The longest run of literal wording in `text` that stays on one line: what a fixed-string
/// search can look for before the full match confirms it. `None` when the text is all
/// placeholders.
pub fn longest_fragment(text: &str) -> Option<String> {
    parse(text)
        .into_iter()
        .filter_map(|segment| match segment {
            Segment::Literal(literal) => Some(literal),
            Segment::Placeholder(_) => None,
        })
        .flat_map(|literal| literal.lines().map(str::to_owned).collect::<Vec<_>>())
        .filter(|fragment| !fragment.trim().is_empty())
        .max_by_key(|fragment| fragment.chars().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(s: &str) -> Segment {
        Segment::Literal(s.to_owned())
    }

    fn ph(s: &str) -> Segment {
        Segment::Placeholder(s.to_owned())
    }

    #[test]
    fn parse_splits_literals_and_placeholders() {
        assert_eq!(
            parse("This email would carry {size} of attachments"),
            [
                lit("This email would carry "),
                ph("size"),
                lit(" of attachments")
            ]
        );
        assert_eq!(parse("{a}{b}"), [ph("a"), ph("b")]);
    }

    #[test]
    fn doubled_braces_are_literal() {
        assert_eq!(parse("{{size}}"), [lit("{size}")]);
        assert_eq!(parse("{{{size}}}"), [lit("{"), ph("size"), lit("}")]);
    }

    #[test]
    fn a_brace_that_closes_nothing_is_literal() {
        assert_eq!(parse("a { b"), [lit("a { b")]);
        assert_eq!(parse("a {} b }"), [lit("a {} b }")]);
        assert_eq!(parse("{a {b}"), [lit("{a "), ph("b")]);
    }

    #[test]
    fn the_same_placeholders_in_another_order_match() {
        assert_eq!(diff("{a} of {b}", "{b}, then {a}"), None);
    }

    #[test]
    fn a_missing_or_extra_placeholder_is_named() {
        let d = diff("carry {size} of {count}", "carry {limit} of {count}").unwrap();
        assert_eq!(d.missing, ["size"]);
        assert_eq!(d.extra, ["limit"]);
        assert_eq!(d.to_string(), "missing {size}; extra {limit}");
    }

    #[test]
    fn placeholders_are_counted_as_a_multiset() {
        let d = diff("{n} and {n}", "{n} only").unwrap();
        assert_eq!(d.missing, ["n"]);
        assert!(d.extra.is_empty());
        assert_eq!(d.to_string(), "missing {n}");
    }

    #[test]
    fn escaped_braces_are_not_placeholders() {
        let d = diff("{size}", "{{size}}").unwrap();
        assert_eq!(d.missing, ["size"]);
        assert_eq!(diff("{{x}} {y}", "{y}"), None);
    }

    fn lines(haystack: &str, text: &str) -> Vec<usize> {
        find_all(haystack, text).iter().map(|m| m.line).collect()
    }

    #[test]
    fn literal_text_is_found_on_its_lines() {
        let file = "a\n<b>Save</b>\nc\nSave\n";
        assert_eq!(lines(file, "Save"), [2, 4]);
        assert_eq!(lines(file, "Cancel"), Vec::<usize>::new());
    }

    #[test]
    fn a_placeholder_matches_any_run_on_the_same_line() {
        let file = "msg(`This email would carry ${format(size)} of attachments`)\n";
        assert_eq!(
            lines(file, "This email would carry {size} of attachments"),
            [1]
        );
        let split = "This email would carry ${\nsize} of attachments";
        assert!(find_all(split, "This email would carry {size} of attachments").is_empty());
        assert!(find_all("carry of", "carry {size} of").is_empty());
    }

    #[test]
    fn escaped_braces_match_literal_braces() {
        assert_eq!(lines("x\nuse {name} here", "use {{name}} here"), [2]);
        assert!(find_all("use Tom here", "use {{name}} here").is_empty());
    }

    #[test]
    fn literal_text_keeps_its_line_breaks() {
        let file = "a\nDear {name},\nThanks\n";
        assert_eq!(lines(file, "Dear {{name}},\nThanks"), [2]);
        assert!(find_all(file, "Dear {{name}}, Thanks").is_empty());
    }

    #[test]
    fn matches_do_not_overlap() {
        assert_eq!(find_all("aaaa", "aa").len(), 2);
        assert_eq!(lines("1 file\n2 files\n", "{n} file"), [1, 2]);
    }

    #[test]
    fn the_longest_fragment_stays_on_one_line() {
        assert_eq!(
            longest_fragment("Carry {size} of attachments").as_deref(),
            Some(" of attachments")
        );
        assert_eq!(
            longest_fragment("Hi {name},\nyour case moved").as_deref(),
            Some("your case moved")
        );
        assert_eq!(longest_fragment("{a}{b}"), None);
    }
}
