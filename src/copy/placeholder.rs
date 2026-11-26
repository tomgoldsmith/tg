use std::collections::BTreeMap;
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
}
