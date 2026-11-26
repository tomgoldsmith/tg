use std::collections::BTreeMap;
use std::fmt;

use regex::Regex;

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

/// Where a copy text occurs in a file: byte offsets, and the 1-based line its core starts on.
/// The core is the match from the first wording after any leading placeholders to the end; a
/// leading placeholder matches as far left on its line as it can, so the core is what pins the
/// text in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub start: usize,
    pub end: usize,
    pub core_start: usize,
    pub core_end: usize,
    pub line: usize,
}

impl Match {
    /// Whether the core of `other` lies wholly inside this match.
    pub fn contains(&self, other: &Match) -> bool {
        self.start <= other.core_start && other.core_end <= self.end
    }
}

/// Finds a copy text in a file. Literal wording matches as written, except that any run of
/// whitespace matches any run of whitespace, line breaks included, so wording a formatter has
/// wrapped across indented lines is still found. Each placeholder matches a run of one or more
/// characters within one line.
#[derive(Debug, Clone)]
pub struct Matcher {
    /// `None` for a text with nothing in it, which matches nowhere.
    regex: Option<Regex>,
}

impl Matcher {
    pub fn new(text: &str) -> Result<Self, String> {
        let segments = trimmed(parse(text));
        if segments.is_empty() {
            return Ok(Matcher { regex: None });
        }
        let mut pattern = String::new();
        let mut core_open = false;
        for segment in segments {
            match segment {
                Segment::Placeholder(_) => pattern.push_str(PLACEHOLDER),
                Segment::Literal(literal) if core_open => push_literal(&mut pattern, &literal),
                Segment::Literal(literal) => {
                    let wording = literal.trim_start();
                    if wording.len() < literal.len() {
                        pattern.push_str(r"\s+");
                    }
                    if !wording.is_empty() {
                        pattern.push('(');
                        core_open = true;
                        push_literal(&mut pattern, wording);
                    }
                }
            }
        }
        if core_open {
            pattern.push(')');
        }
        let regex = Regex::new(&pattern).map_err(|e| format!("cannot search for the text: {e}"))?;
        Ok(Matcher { regex: Some(regex) })
    }

    /// Every match in `haystack`, leftmost first and not overlapping.
    pub fn find_all(&self, haystack: &str) -> Vec<Match> {
        let Some(regex) = &self.regex else {
            return Vec::new();
        };
        let mut line = 1;
        let mut counted = 0;
        regex
            .captures_iter(haystack)
            .map(|caps| {
                let whole = caps.get(0).expect("group 0 is the whole match");
                let core = caps.get(1).unwrap_or(whole);
                line += haystack[counted..core.start()].matches('\n').count();
                counted = core.start();
                Match {
                    start: whole.start(),
                    end: whole.end(),
                    core_start: core.start(),
                    core_end: core.end(),
                    line,
                }
            })
            .collect()
    }
}

/// What a placeholder matches: a run of one or more characters within one line.
const PLACEHOLDER: &str = r"[^\r\n]+?";

/// `segments` without whitespace before the first wording or after the last, which is
/// indentation or a line ending captured with the text rather than part of it.
fn trimmed(mut segments: Vec<Segment>) -> Vec<Segment> {
    if let Some(Segment::Literal(first)) = segments.first_mut() {
        *first = first.trim_start().to_owned();
    }
    if let Some(Segment::Literal(last)) = segments.last_mut() {
        *last = last.trim_end().to_owned();
    }
    segments.retain(|s| !matches!(s, Segment::Literal(l) if l.is_empty()));
    segments
}

/// Appends `literal` to `pattern`: each run of whitespace as `\s+`, everything else escaped.
fn push_literal(pattern: &mut String, literal: &str) {
    let mut rest = literal;
    while !rest.is_empty() {
        let space = rest.len() - rest.trim_start().len();
        if space > 0 {
            pattern.push_str(r"\s+");
            rest = &rest[space..];
            continue;
        }
        let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
        pattern.push_str(&regex::escape(&rest[..word]));
        rest = &rest[word..];
    }
}

/// The longest run of literal wording in `text` without whitespace: what a fixed-string search
/// can look for before the full match confirms it. `None` when the text is all placeholders and
/// whitespace.
pub fn longest_fragment(text: &str) -> Option<String> {
    parse(text)
        .into_iter()
        .filter_map(|segment| match segment {
            Segment::Literal(literal) => Some(literal),
            Segment::Placeholder(_) => None,
        })
        .flat_map(|literal| {
            literal
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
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

    fn find_all(haystack: &str, text: &str) -> Vec<Match> {
        Matcher::new(text).unwrap().find_all(haystack)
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
    fn any_run_of_whitespace_matches_any_other() {
        let file = "a\nDear {name},\nThanks\n";
        assert_eq!(lines(file, "Dear {{name}},\nThanks"), [2]);
        assert_eq!(lines(file, "Dear {{name}}, Thanks"), [2]);
        assert_eq!(lines(file, "Dear   {{name}},\t\tThanks"), [2]);
        assert!(find_all(file, "Dear {{name}},Thanks").is_empty());
        assert!(find_all("Dear{name}, Thanks", "Dear {{name}}, Thanks").is_empty());
    }

    #[test]
    fn text_wrapped_over_indented_lines_is_found_on_its_first_line() {
        let file = "<p>\n  <Trans>\n    This email would carry {size} of\n    attachments, over the limit\n  </Trans>\n</p>\n";
        assert_eq!(
            lines(
                file,
                "This email would carry {{size}} of attachments, over the limit"
            ),
            [3]
        );
    }

    #[test]
    fn a_placeholder_stays_within_a_line_while_whitespace_around_it_may_not() {
        assert_eq!(lines("carry\n  ${size} of", "carry {size} of"), [1]);
        assert!(find_all("carry ${\nsize} now", "carry {size} now").is_empty());
    }

    #[test]
    fn straight_and_curly_quotes_differ() {
        assert!(find_all("You\u{2019}re done", "You're done").is_empty());
        assert!(find_all("You're done", "You\u{2019}re done").is_empty());
        assert_eq!(lines("You\u{2019}re done", "You\u{2019}re done"), [1]);
    }

    #[test]
    fn regex_syntax_in_the_text_is_literal() {
        assert_eq!(
            lines("Cost: $5 (approx.) [*]", "Cost: $5 (approx.) [*]"),
            [1]
        );
        assert!(find_all("Cost: $5 (approxx) [*]", "Cost: $5 (approx.) [*]").is_empty());
    }

    #[test]
    fn line_numbers_count_every_line_before_each_match() {
        let file = "1 file\n\nx\n2 files and 3 files\n\n4 files\n";
        assert_eq!(lines(file, "{n} files"), [4, 4, 6]);
    }

    #[test]
    fn a_long_line_starting_with_a_placeholder_is_matched_quickly() {
        let line = format!("{}9 files", "a".repeat(1 << 20));
        let started = std::time::Instant::now();
        assert_eq!(lines(&line, "{n} files"), [1]);
        assert!(find_all(&"a".repeat(1 << 20), "{n} files").is_empty());
        let elapsed = started.elapsed();
        assert!(elapsed.as_secs_f64() < 1.0, "{elapsed:?}");
    }

    #[test]
    fn a_leading_placeholder_matches_multibyte_text_on_char_boundaries() {
        let file = "ü\n日本 3 fichiers supprimés — ok\n";
        let found = find_all(file, "{n} fichiers supprimés");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 2);
        assert_eq!(
            &file[found[0].start..found[0].end],
            "日本 3 fichiers supprimés"
        );
    }

    #[test]
    fn a_trailing_placeholder_needs_at_least_one_character() {
        assert_eq!(lines("x\nTotal: 5 items\n", "Total: {n}"), [2]);
        let found = find_all("Total: 5 items", "Total: {n}");
        assert_eq!((found[0].start, found[0].end), (0, 8));
        assert!(find_all("Total: ", "Total: {n}").is_empty());
    }

    #[test]
    fn placeholders_side_by_side_each_need_a_character() {
        assert_eq!(lines("xy left", "{a}{b} left"), [1]);
        assert!(find_all("x left", "{a}{b} left").is_empty());
        assert!(find_all("x\ny left", "{a}{b} left").is_empty());
    }

    #[test]
    fn matches_do_not_overlap() {
        assert_eq!(find_all("aaaa", "aa").len(), 2);
        assert_eq!(lines("1 file\n2 files\n", "{n} file"), [1, 2]);
    }

    #[test]
    fn the_line_is_where_the_wording_starts_not_the_leading_placeholder() {
        let found = find_all("x 5\n  files\n", "{n} files");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 2);
        assert_eq!(found[0].start, 0);
    }

    #[test]
    fn a_new_text_that_adds_words_before_a_leading_placeholder_contains_the_old() {
        let file = "  t(`Removed ${n} files`)\n";
        let old = find_all(file, "{n} files");
        let new = find_all(file, "Removed {n} files");
        assert_eq!((old.len(), new.len()), (1, 1));
        assert!(
            old[0].start < new[0].start,
            "the old match starts further left"
        );
        assert!(new[0].contains(&old[0]));
    }

    #[test]
    fn indentation_and_line_endings_around_the_text_are_not_matched() {
        let file = "<div>\n    Upload a file\n</div>\n<p>Upload a file</p>\n";
        assert_eq!(lines(file, "    Upload a file"), [2, 4]);
        assert_eq!(lines(file, "Upload a file\n"), [2, 4]);
        assert_eq!(lines(file, "\t{n} a file "), [2, 4]);
        assert!(find_all(file, "  \n ").is_empty());
    }

    #[test]
    fn the_longest_fragment_has_no_whitespace() {
        assert_eq!(
            longest_fragment("Carry {size} of attachments").as_deref(),
            Some("attachments")
        );
        assert_eq!(
            longest_fragment("Hi {name},\nyour case moved").as_deref(),
            Some("moved")
        );
        assert_eq!(longest_fragment("{a} {b}"), None);
        assert_eq!(longest_fragment("{a}{b}"), None);
    }
}
