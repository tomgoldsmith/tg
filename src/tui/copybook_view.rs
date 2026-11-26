use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph, Wrap};

use crate::copy::check::Outcome;
use crate::copy::model::{Entry, Status};
use crate::copy::render::check_summary;
use crate::tui::chart_view::cut;
use crate::tui::copybook::{CheckRun, Copybook, STATUS_ORDER, compared_proposal};
use crate::tui::ui::{field, first_line, note_lines, split_body_at, text_or_dash};

/// The list's share of the width when the panes sit side by side: the list has five columns.
const LIST_PERCENT: u16 = 50;
const STATUS_WIDTH: usize = 8;
const AUDIENCE_WIDTH: usize = 8;
/// Above this many token pairs the word diff is skipped, so a long email cannot stall a draw.
const DIFF_LIMIT: usize = 250_000;

pub fn status_style(status: Status) -> Style {
    match status {
        Status::Draft => Style::new().add_modifier(Modifier::DIM),
        Status::Proposed => Style::new().fg(Color::Yellow),
        Status::Approved => Style::new().fg(Color::Green),
        Status::Kept => Style::new().fg(Color::Blue),
        Status::Applied => Style::new().fg(Color::DarkGray),
    }
}

fn status_span(status: Status) -> Span<'static> {
    Span::styled(status.as_str(), status_style(status))
}

/// The header's left side: the book's name, its entries per status and how many wait to be
/// applied.
pub fn counts(copybook: &Copybook) -> Vec<Span<'_>> {
    let book = copybook.book();
    let mut spans = vec![Span::from(" "), book.name.as_str().bold(), Span::from("  ")];
    for status in STATUS_ORDER {
        spans.push(status_span(status));
        spans.push(Span::from(format!(" {}  ", copybook.count(status))));
    }
    spans.push(Span::styled(
        format!("pending apply {}", copybook.count(Status::Approved)),
        Style::new().fg(Color::Cyan),
    ));
    spans
}

/// The filters in force, for the right of the tab row.
pub fn filters(copybook: &Copybook) -> String {
    let mut view = vec![
        format!(
            "status: {}",
            copybook.status_filter.map_or("all", Status::as_str)
        ),
        format!(
            "audience: {}",
            copybook.audience_filter.map_or("all", |a| a.as_str())
        ),
    ];
    if copybook.pending_only {
        view.push("pending only".to_owned());
    }
    if !copybook.text_filter.is_empty() {
        view.push(format!("filter: {}", copybook.text_filter));
    }
    view.join(" · ")
}

pub fn draw(frame: &mut Frame, area: Rect, copybook: &Copybook) {
    let [list, detail] = split_body_at(area, LIST_PERCENT);
    draw_list(frame, list, copybook);
    draw_detail(frame, detail, copybook);
}

fn draw_list(frame: &mut Frame, area: Rect, copybook: &Copybook) {
    let entries = copybook.visible();
    let block = Block::bordered().title(format!(" Copy ({}) ", entries.len()));
    if entries.is_empty() {
        frame.render_widget(Paragraph::new(" no entries to show").block(block), area);
        return;
    }
    let id_width = entries
        .iter()
        .map(|e| e.id.chars().count())
        .max()
        .unwrap_or(0);
    let kind_width = entries
        .iter()
        .map(|e| e.kind.as_str().len())
        .max()
        .unwrap_or(0);
    let before_text = id_width + 2 + STATUS_WIDTH + 1 + AUDIENCE_WIDTH + 1 + kind_width + 1;
    let text_width = usize::from(area.width.saturating_sub(2)).saturating_sub(before_text);
    let items: Vec<ListItem> = entries
        .iter()
        .map(|e| {
            ListItem::new(Line::from(vec![
                Span::from(format!("{:<id_width$}  ", e.id)),
                Span::styled(
                    format!("{:<STATUS_WIDTH$} ", e.status.as_str()),
                    status_style(e.status),
                ),
                Span::from(format!("{:<AUDIENCE_WIDTH$} ", e.audience.as_str())),
                Span::from(format!("{:<kind_width$} ", e.kind.as_str())),
                Span::from(cut(&first_line(&e.text), text_width)),
            ]))
        })
        .collect();
    let list = List::new(items)
        .block(block)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(copybook.selected_index());
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_detail(frame: &mut Frame, area: Rect, copybook: &Copybook) {
    let block = Block::bordered().title(" Detail ");
    let Some(entry) = copybook.selected_entry() else {
        frame.render_widget(block, area);
        return;
    };
    let lines = detail_lines(entry, copybook.check_of(&entry.id));
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn check_spans(run: Option<&CheckRun>) -> Vec<Span<'static>> {
    let (check, root) = match run {
        None => return vec![Span::from("not run; c looks for the text in the file").dim()],
        Some(CheckRun::NoRoot(error)) => {
            return vec![Span::from(format!("not run: {error}")).fg(Color::Red)];
        }
        Some(CheckRun::Done { check, root }) => (check, root),
    };
    let colour = match check.result {
        Outcome::Found => Color::Green,
        Outcome::Multiple => Color::Yellow,
        Outcome::Missing => Color::Red,
    };
    vec![
        Span::from(check_summary(check)).fg(colour),
        Span::from(format!(" in {}", root.display())),
    ]
}

fn detail_lines<'a>(entry: &'a Entry, check: Option<&CheckRun>) -> Vec<Line<'a>> {
    let mut lines = vec![
        Line::from(vec![
            entry.id.as_str().bold(),
            Span::from("  "),
            status_span(entry.status),
        ]),
        Line::default(),
        field("file", text_or_dash(Some(&entry.file))),
        field("kind", text_or_dash(Some(entry.kind.as_str()))),
        field("audience", text_or_dash(Some(entry.audience.as_str()))),
        field("task", text_or_dash(entry.task.as_deref())),
    ];
    if let Some(by) = &entry.approved_by {
        lines.push(field("approved by", text_or_dash(Some(by))));
    }
    if let Some(by) = &entry.kept_by {
        lines.push(field("kept by", text_or_dash(Some(by))));
    }
    if let Some(sha) = &entry.applied_sha {
        lines.push(field("applied in", text_or_dash(Some(sha))));
    }
    lines.push(field("check", check_spans(check)));
    lines.push(Line::default());

    let compared = compared_proposal(entry);
    let (current, proposed) = match compared {
        Some((proposal, _)) => word_diff(&entry.text, &proposal.text),
        None => (Text::from(entry.text.as_str()).lines, Vec::new()),
    };
    lines.push(Line::from("current").dim());
    lines.extend(current);
    if let Some((proposal, approved)) = compared {
        let which = if approved { "approved" } else { "latest" };
        lines.push(Line::default());
        lines.push(
            Line::from(format!(
                "{which}: proposal {} by {}",
                proposal.n, proposal.by
            ))
            .dim(),
        );
        lines.extend(proposed);
    }
    lines.push(Line::default());

    if entry.proposals.is_empty() {
        lines.push(Line::from("no proposals").dim());
    } else {
        lines.push(Line::from("proposals, newest first").dim());
        for p in entry.proposals.iter().rev() {
            let mut head = vec![
                Span::from(format!("{} ", p.n)).bold(),
                Span::from(p.at.as_str()).dim(),
                Span::from(format!(" {}", p.by)).fg(Color::Cyan),
            ];
            if entry.status == Status::Approved && entry.approved == Some(p.n) {
                head.push(Span::from(" approved").fg(Color::Green));
            }
            lines.push(Line::from(head));
            lines.extend(Text::from(p.text.as_str()).lines);
            if let Some(note) = &p.note {
                lines.push(Line::from(format!("note: {note}")).dim());
            }
        }
    }
    lines.push(Line::default());
    lines.extend(note_lines(&entry.notes));
    lines
}

/// Runs of whitespace and runs of everything else, in order.
fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_space = None;
    for (at, c) in text.char_indices() {
        let space = c.is_whitespace();
        if in_space.is_some_and(|was| was != space) {
            out.push(&text[start..at]);
            start = at;
        }
        in_space = Some(space);
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// For each token on either side, whether it is outside their longest common subsequence.
fn changed(old: &[&str], new: &[&str]) -> (Vec<bool>, Vec<bool>) {
    let (n, m) = (old.len(), new.len());
    let mut old_changed = vec![true; n];
    let mut new_changed = vec![true; m];
    if n.saturating_mul(m) > DIFF_LIMIT {
        return (vec![false; n], vec![false; m]);
    }
    let mut common = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            common[i][j] = if old[i] == new[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if old[i] == new[j] {
            old_changed[i] = false;
            new_changed[j] = false;
            i += 1;
            j += 1;
        } else if common[i + 1][j] >= common[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    (old_changed, new_changed)
}

/// `tokens` as lines, with each changed word in `style`; line breaks start a new line.
fn styled_lines<'a>(tokens: &[&'a str], changed: &[bool], style: Style) -> Vec<Line<'a>> {
    let mut lines = vec![Line::default()];
    for (token, changed) in tokens.iter().zip(changed) {
        let mut parts = token.split('\n');
        let first = parts.next().unwrap_or_default();
        let current = lines.last_mut().expect("starts with a line");
        let is_word = !token.chars().next().is_some_and(char::is_whitespace);
        match (is_word, changed) {
            (true, true) => current.push_span(Span::styled(*token, style)),
            _ => current.push_span(Span::from(first)),
        }
        for part in parts {
            lines.push(Line::from(part));
        }
    }
    lines
}

/// The current and proposed wording as lines, with the words one has and the other lacks
/// marked: removed words red, added words green.
fn word_diff<'a>(old: &'a str, new: &'a str) -> (Vec<Line<'a>>, Vec<Line<'a>>) {
    let (old_tokens, new_tokens) = (tokens(old), tokens(new));
    let (old_changed, new_changed) = changed(&old_tokens, &new_tokens);
    (
        styled_lines(&old_tokens, &old_changed, Style::new().fg(Color::Red)),
        styled_lines(&new_tokens, &new_changed, Style::new().fg(Color::Green)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .flat_map(|l| &l.spans)
            .filter(|s| s.style.fg.is_some())
            .map(|s| s.content.to_string())
            .collect()
    }

    #[test]
    fn the_word_diff_marks_only_the_words_that_changed_and_keeps_line_breaks() {
        let (old, new) = word_diff(
            "Upload failed. Try again\nlater",
            "Upload didn't finish. Try again\nlater",
        );
        assert_eq!(marked(&old), ["failed."]);
        assert_eq!(marked(&new), ["didn't", "finish."]);
        assert_eq!(new.len(), 2);
        assert_eq!(new[1].to_string(), "later");
        assert_eq!(new[0].to_string(), "Upload didn't finish. Try again");
    }
}
