use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::{Color, Modifier};

use crate::copy::BookStore;
use crate::copy::model::{Audience, Book, Entry, Kind, NewEntry, Proposal, Status};
use crate::model::{Graph, Note};
use crate::tui::app::{App, Tab};
use crate::tui::copybook::{CheckRun, STATUS_ORDER};
use crate::tui::source::Source;
use crate::tui::tests::{HEIGHT, press, screen, terminal};
use crate::tui::ui;

/// Where the Copy tab's list pane ends at 120 columns: half the width.
const LIST_WIDTH: usize = 60;
/// The status column: after the border, the longest ID (toast-saved) and two spaces.
const STATUS_X: u16 = 14;
const IDS: [&str; 4] = ["cta-upload", "err-size", "staff-note", "toast-saved"];

fn entry(id: &str, text: &str, kind: Kind, audience: Audience) -> Entry {
    Entry::new(NewEntry {
        id: id.into(),
        text: text.into(),
        file: "src/upload.tsx".into(),
        kind,
        audience,
    })
}

fn proposal(n: u32, by: &str, text: &str) -> Proposal {
    Proposal {
        n,
        at: format!("2026-11-26T1{n}:00:00Z"),
        by: by.into(),
        text: text.into(),
        note: None,
    }
}

/// Four entries: a draft, an approved error with a placeholder and two proposals of which the
/// first is approved, a kept label and a proposed toast.
fn book(root: &str) -> Book {
    let mut book = Book::new("web", root);
    let draft = entry("cta-upload", "Upload", Kind::Button, Audience::Customer);
    let mut approved = entry(
        "err-size",
        "This email would carry {size} of attachments",
        Kind::Error,
        Audience::Customer,
    );
    approved.proposals = vec![
        proposal(1, "cd", "This email carries {size}, over the limit"),
        proposal(2, "pm", "Your attachments add up to {size}"),
    ];
    approved.status = Status::Approved;
    approved.approved = Some(1);
    approved.approved_by = Some("tom".into());
    approved.task = Some("CP-1".into());
    let mut kept = entry("staff-note", "Internal note", Kind::Label, Audience::Staff);
    kept.status = Status::Kept;
    kept.kept_by = Some("tom".into());
    let mut proposed = entry("toast-saved", "Saved", Kind::Toast, Audience::Staff);
    proposed.proposals = vec![proposal(1, "cd", "Changes saved")];
    proposed.status = Status::Proposed;
    book.entries = vec![draft, approved, kept, proposed];
    book
}

fn list_pane(screen: &[String]) -> Vec<String> {
    screen
        .iter()
        .map(|l| l.chars().take(LIST_WIDTH).collect())
        .collect()
}

fn detail_pane(screen: &[String]) -> Vec<String> {
    screen
        .iter()
        .map(|l| l.chars().skip(LIST_WIDTH).collect())
        .collect()
}

fn listed(app: &App) -> Vec<String> {
    let list = list_pane(&screen(app));
    IDS.into_iter()
        .filter(|id| {
            list.iter()
                .any(|l| l.replace('│', " ").split_whitespace().any(|w| w == *id))
        })
        .map(String::from)
        .collect()
}

fn row(pane: &[String], text: &str) -> Option<usize> {
    pane.iter().position(|l| l.contains(text))
}

fn check_line(app: &App) -> String {
    let detail = detail_pane(&screen(app));
    detail
        .iter()
        .find(|l| l.trim_start_matches('│').trim_start().starts_with("check"))
        .unwrap_or_else(|| panic!("no check line:\n{}", detail.join("\n")))
        .clone()
}

fn select(app: &mut App, id: &str) {
    app.copybook_mut().unwrap().select(id);
}

fn tab_row(app: &App) -> String {
    screen(app)[1].clone()
}

#[test]
fn a_graph_alone_has_no_copy_tab_and_tab_steps_through_its_four() {
    let mut app = App::new(Graph::new("g"), "t".into());
    let row = tab_row(&app);
    assert!(row.contains(" Tasks ") && row.contains(" Decisions (0) "));
    assert!(!row.contains("Copy"), "{row}");
    let mut seen = Vec::new();
    for _ in 0..4 {
        press(&mut app, &[KeyCode::Tab]);
        seen.push(app.tab);
    }
    assert_eq!(
        seen,
        [Tab::Chart, Tab::Decisions, Tab::Objective, Tab::Tasks]
    );
}

#[test]
fn a_book_alone_shows_only_the_copy_tab() {
    let mut app = App::book_only(book("/r"), "t".into());
    assert_eq!(app.tab, Tab::Copy);
    let row = tab_row(&app);
    assert!(row.contains(" Copy (4) "), "{row}");
    for graph_tab in ["Tasks", "Chart", "Decisions", "Objective"] {
        assert!(!row.contains(graph_tab), "{row}");
    }
    press(&mut app, &[KeyCode::Tab]);
    assert_eq!(app.tab, Tab::Copy);
    press(&mut app, &[KeyCode::BackTab]);
    assert_eq!(app.tab, Tab::Copy);
    let header = &screen(&app)[0];
    assert!(header.contains(" web "), "{header}");
    assert!(header.contains("approved 1"), "{header}");
    assert!(header.contains("pending apply 1"), "{header}");
}

#[test]
fn a_graph_and_a_book_show_all_five_tabs_with_copy_last() {
    let mut app = App::new(Graph::new("g"), "t".into()).with_book(book("/r"));
    let row = tab_row(&app);
    let at = |label: &str| {
        row.find(label)
            .unwrap_or_else(|| panic!("{label} not in {row}"))
    };
    assert!(at(" Tasks ") < at(" Chart ") && at(" Chart ") < at(" Decisions (0) "));
    assert!(at(" Decisions (0) ") < at(" Objective ") && at(" Objective ") < at(" Copy (4) "));
    press(&mut app, &[KeyCode::BackTab]);
    assert_eq!(app.tab, Tab::Copy);
    assert!(screen(&app)[0].contains("pending apply 1"));
    press(&mut app, &[KeyCode::Tab]);
    assert_eq!(app.tab, Tab::Tasks);
    assert!(screen(&app)[0].contains(" g "));
}

#[test]
fn the_selection_stays_on_its_entry_when_a_reload_adds_one_above_it() {
    let dir = tempfile::tempdir().unwrap();
    let store = BookStore::new(dir.path());
    store.create_new(book("/r")).unwrap();
    let (mut source, book) = Source::open(&store, "web").unwrap();
    let mut app = App::book_only(book, "t".into());
    press(&mut app, &[KeyCode::Char('j'), KeyCode::Char('j')]);
    let copybook = app.copybook().unwrap();
    assert_eq!(copybook.selected_entry().unwrap().id, "staff-note");
    assert_eq!(copybook.selected_index(), Some(2));
    assert!(source.poll().is_none(), "nothing changed yet");

    store
        .update("web", |book| {
            book.entries
                .push(entry("aaa", "Comes first", Kind::Label, Audience::Staff));
            Ok(())
        })
        .unwrap();
    let book = source.poll().expect("the file changed").unwrap();
    app.book_reloaded(book, "12:00:00".into());

    let copybook = app.copybook().unwrap();
    assert_eq!(copybook.selected_entry().unwrap().id, "staff-note");
    assert_eq!(copybook.selected_index(), Some(3));
    let screen = screen(&app);
    assert!(screen[0].contains("reloaded 12:00:00"));
    assert!(row(&detail_pane(&screen), "Internal note").is_some());
}

#[test]
fn a_failed_book_reload_keeps_the_last_good_book_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let store = BookStore::new(dir.path());
    store.create_new(book("/r")).unwrap();
    let (mut source, book) = Source::open(&store, "web").unwrap();
    let mut app = App::book_only(book, "t".into());

    std::fs::write(store.path("web"), "{ not json").unwrap();
    let error = source.poll().expect("the file changed").unwrap_err();
    app.book_reload_failed(&error);

    assert_eq!(listed(&app), IDS);
    assert!(screen(&app)[HEIGHT as usize - 1].contains("book reload failed"));
}

#[test]
fn f_steps_through_statuses_and_a_through_audiences() {
    let mut app = App::book_only(book("/r"), "t".into());
    let mut seen = Vec::new();
    for _ in 0..6 {
        press(&mut app, &[KeyCode::Char('f')]);
        seen.push(app.copybook().unwrap().status_filter);
    }
    let mut expected: Vec<Option<Status>> = STATUS_ORDER.iter().copied().map(Some).collect();
    expected.push(None);
    assert_eq!(seen, expected);

    press(&mut app, &[KeyCode::Char('f')]);
    assert_eq!(listed(&app), ["cta-upload"], "draft only");
    press(&mut app, &[KeyCode::Char('f')]);
    assert_eq!(listed(&app), ["toast-saved"], "proposed only");
    press(&mut app, &[KeyCode::Esc]);

    press(&mut app, &[KeyCode::Char('a')]);
    assert_eq!(listed(&app), ["cta-upload", "err-size"], "customer");
    press(&mut app, &[KeyCode::Char('a')]);
    assert_eq!(listed(&app), ["staff-note", "toast-saved"], "staff");
    press(&mut app, &[KeyCode::Char('a')]);
    assert_eq!(listed(&app), IDS, "all audiences");
}

#[test]
fn p_shows_only_approved_entries_and_esc_clears_every_filter() {
    let mut app = App::book_only(book("/r"), "t".into());
    press(&mut app, &[KeyCode::Char('p')]);
    assert_eq!(listed(&app), ["err-size"]);
    assert!(tab_row(&app).contains("pending only"));
    press(&mut app, &[KeyCode::Char('p')]);
    assert_eq!(listed(&app), IDS);

    press(
        &mut app,
        &[KeyCode::Char('p'), KeyCode::Char('a'), KeyCode::Char('f')],
    );
    press(
        &mut app,
        &[KeyCode::Char('/'), KeyCode::Char('x'), KeyCode::Enter],
    );
    press(&mut app, &[KeyCode::Esc]);
    let copybook = app.copybook().unwrap();
    assert_eq!(copybook.status_filter, None);
    assert_eq!(copybook.audience_filter, None);
    assert!(!copybook.pending_only);
    assert_eq!(copybook.text_filter, "");
    assert_eq!(listed(&app), IDS);
}

#[test]
fn the_text_filter_searches_ids_current_text_and_proposals() {
    let mut app = App::new(Graph::new("g"), "t".into()).with_book(book("/r"));
    press(&mut app, &[KeyCode::BackTab, KeyCode::Char('/')]);
    let typed = |text: &str| text.chars().map(KeyCode::Char).collect::<Vec<_>>();
    press(&mut app, &typed("STAFF"));
    assert_eq!(listed(&app), ["staff-note"], "by ID, ignoring case");
    assert_eq!(app.text_filter, "", "the Tasks filter is separate");
    press(&mut app, &[KeyCode::Esc, KeyCode::Char('/')]);
    press(&mut app, &typed("upload"));
    assert_eq!(listed(&app), ["cta-upload"], "by current text");
    press(&mut app, &[KeyCode::Esc, KeyCode::Char('/')]);
    press(&mut app, &typed("add up"));
    assert_eq!(listed(&app), ["err-size"], "by a proposal");
}

#[test]
fn the_detail_compares_the_approved_proposal_ahead_of_the_latest() {
    let mut app = App::book_only(book("/r"), "t".into());
    select(&mut app, "err-size");
    let detail = detail_pane(&screen(&app));
    let label = row(&detail, "approved: proposal 1 by cd").expect("the approved one is compared");
    assert!(row(&detail, "latest: proposal").is_none());
    assert!(
        detail[label + 1].contains("This email carries {size}, over"),
        "{}",
        detail.join("\n")
    );
    let current = row(&detail, "current").unwrap();
    assert!(detail[current + 1].contains("This email would carry {size}"));
    let history = row(&detail, "proposals, newest first").unwrap();
    assert!(current < label && label < history);
    let newest = row(&detail, "2 2026-11-26T12:00:00Z pm").unwrap();
    let oldest = row(&detail, "1 2026-11-26T11:00:00Z cd approved").unwrap();
    assert!(history < newest && newest < oldest);

    let mut reopened = book("/r");
    reopened.entries[1].status = Status::Proposed;
    reopened.entries[1].approved = None;
    app.book_reloaded(reopened, "t".into());
    let detail = detail_pane(&screen(&app));
    let label = row(&detail, "latest: proposal 2 by pm").expect("the latest is compared");
    assert!(detail[label + 1].contains("Your attachments add up to {size}"));
}

fn project(lines: &[&str]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("src")).unwrap();
    std::fs::write(root.path().join("src/upload.tsx"), lines.join("\n")).unwrap();
    root
}

fn root_of(dir: &tempfile::TempDir) -> &str {
    dir.path().to_str().unwrap()
}

#[test]
fn c_checks_the_selected_entry_and_the_result_stays_until_a_reload_changes_it() {
    let root = project(&[
        "<Button aria-label=\"Upload\">",
        "  Upload",
        "  {`This email would carry ${size} of attachments`}",
    ]);
    let home = tempfile::tempdir().unwrap();
    let store = BookStore::new(home.path());
    store.create_new(book(root_of(&root))).unwrap();
    let saved = std::fs::read(store.path("web")).unwrap();
    let (_, book) = Source::open(&store, "web").unwrap();
    let mut app = App::book_only(book.clone(), "t".into());
    select(&mut app, "err-size");
    assert!(check_line(&app).contains("not run"), "{}", check_line(&app));

    press(&mut app, &[KeyCode::Char('c')]);
    assert!(
        check_line(&app).contains("found (line 3)"),
        "{}",
        check_line(&app)
    );

    let mut other_changed = book.clone();
    other_changed.entries[0].text = "Upload a file".into();
    app.book_reloaded(other_changed.clone(), "t".into());
    assert!(
        check_line(&app).contains("found (line 3)"),
        "kept while the entry is unchanged"
    );
    assert!(app.copybook().unwrap().check_of("cta-upload").is_none());

    other_changed.entries[1].notes.push(Note {
        at: "2026-11-26T13:00:00Z".into(),
        by: None,
        text: "checked".into(),
    });
    app.book_reloaded(other_changed.clone(), "t".into());
    assert!(
        check_line(&app).contains("not run"),
        "a reload never checks"
    );

    other_changed.entries[1].text = "Upload".into();
    app.book_reloaded(other_changed, "t".into());
    press(&mut app, &[KeyCode::Char('c')]);
    assert!(
        check_line(&app).contains("multiple(2): lines 1, 2"),
        "{}",
        check_line(&app)
    );
    assert_eq!(
        std::fs::read(store.path("web")).unwrap(),
        saved,
        "the viewer never writes the book"
    );
}

#[test]
fn c_on_an_entry_missing_from_its_file_says_so() {
    let root = project(&["nothing here"]);
    let mut app = App::book_only(book(root_of(&root)), "t".into());
    select(&mut app, "staff-note");
    press(&mut app, &[KeyCode::Char('c')]);
    assert!(check_line(&app).contains("missing"), "{}", check_line(&app));
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn checked_root(app: &App, id: &str) -> std::path::PathBuf {
    match app.copybook().unwrap().check_of(id) {
        Some(CheckRun::Done { root, .. }) => root.path.clone(),
        other => panic!("no check ran: {other:?}"),
    }
}

#[test]
fn c_reads_the_worktree_it_runs_from_and_names_the_root() {
    let main = project(&["<Button>", "  Upload", "</Button>"]);
    git(main.path(), &["init", "-q"]);
    git(main.path(), &["add", "-A"]);
    git(main.path(), &["commit", "-q", "-m", "start"]);
    let holder = tempfile::tempdir().unwrap();
    let wt = holder.path().join("wt");
    git(
        main.path(),
        &["worktree", "add", "-q", "-b", "copy", wt.to_str().unwrap()],
    );
    std::fs::write(
        wt.join("src/upload.tsx"),
        "<Button>\n  Upload\n  {`This email would carry ${size} of attachments`}\n",
    )
    .unwrap();
    let mut app = App::book_only(book(root_of(&main)), "t".into());
    select(&mut app, "err-size");

    app.copybook_mut()
        .unwrap()
        .check_from(None, Some(wt.join("src")));
    press(&mut app, &[KeyCode::Char('c')]);
    assert!(
        check_line(&app).contains("found (line 3) in"),
        "{}",
        check_line(&app)
    );
    assert_eq!(checked_root(&app, "err-size"), wt.canonicalize().unwrap());

    app.copybook_mut()
        .unwrap()
        .check_from(None, Some(holder.path().to_path_buf()));
    press(&mut app, &[KeyCode::Char('c')]);
    assert!(
        check_line(&app).contains("missing"),
        "outside the repo it reads the book's root: {}",
        check_line(&app)
    );
    assert_eq!(checked_root(&app, "err-size"), main.path());
}

#[test]
fn c_with_a_given_root_that_is_not_a_directory_says_so() {
    let root = project(&["Upload"]);
    let mut app = App::book_only(book(root_of(&root)), "t".into());
    select(&mut app, "cta-upload");
    let gone = root.path().join("gone");
    app.copybook_mut()
        .unwrap()
        .check_from(Some(gone.to_str().unwrap().into()), None);
    press(&mut app, &[KeyCode::Char('c')]);
    assert!(
        matches!(
            app.copybook().unwrap().check_of("cta-upload"),
            Some(CheckRun::NoRoot(e)) if e == &format!("the root {} is not a directory", gone.display())
        ),
        "{:?}",
        app.copybook().unwrap().check_of("cta-upload")
    );
    assert!(
        check_line(&app).contains("not run: the root"),
        "{}",
        check_line(&app)
    );
}

#[test]
fn wide_text_is_cut_by_display_width_and_keeps_the_border() {
    let mut wide = book("/r");
    wide.entries[0].text = "漢".repeat(40);
    let app = App::book_only(wide, "t".into());
    let terminal = terminal(&app);
    let buffer = terminal.backend().buffer();
    let y = (0..HEIGHT)
        .find(|y| buffer[(1, *y)].symbol() == "c" && buffer[(2, *y)].symbol() == "t")
        .expect("cta-upload is listed");
    let right = LIST_WIDTH as u16 - 1;
    assert_eq!(buffer[(right, y)].symbol(), "│");
    assert_eq!(buffer[(right + 1, y)].symbol(), "│", "the detail's border");
    let row: String = (0..right).map(|x| buffer[(x, y)].symbol()).collect();
    assert!(row.contains('漢'), "{row}");
    assert!(row.trim_end().ends_with('…'), "{row}");
}

#[test]
fn the_copy_panes_stack_below_100_columns() {
    let app = App::book_only(book("/r"), "t".into());
    let mut terminal = Terminal::new(TestBackend::new(99, HEIGHT)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let buffer = terminal.backend().buffer();
    let lines: Vec<String> = (0..HEIGHT)
        .map(|y| (0..99).map(|x| buffer[(x, y)].symbol()).collect())
        .collect();
    let list = row(&lines, " Copy (4) ").unwrap();
    let detail = row(&lines, " Detail ").unwrap();
    assert!(list < detail, "{}", lines.join("\n"));
    assert!(!lines[list].contains(" Detail "));
}

#[test]
fn the_help_lists_copy_keys_only_with_a_book_and_chart_keys_only_with_a_graph() {
    let help = |app: &mut App| {
        app.show_help = true;
        screen(app).join("\n")
    };
    let text = help(&mut App::book_only(book("/r"), "t".into()));
    assert!(text.contains("audience filter: all, customer, staff"));
    assert!(!text.contains("chart:"));
    let text = help(&mut App::new(Graph::new("g"), "t".into()));
    assert!(!text.contains("audience filter"));
    assert!(text.contains("chart: move along a row"));
    let text = help(&mut App::new(Graph::new("g"), "t".into()).with_book(book("/r")));
    assert!(text.contains("next tab: tasks, chart, decisions, objective, copy"));
}

#[test]
fn drawing_a_book_in_a_tiny_terminal_does_not_panic() {
    for (width, height) in [(1, 1), (20, 5)] {
        for help in [false, true] {
            let mut app = App::book_only(book("/r"), "t".into());
            app.show_help = help;
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        }
    }
    let empty = App::book_only(Book::new("e", "/r"), "t".into());
    assert!(
        screen(&empty)
            .iter()
            .any(|l| l.contains("no entries to show"))
    );
}

#[test]
fn the_list_shows_each_column_with_the_status_coloured() {
    let app = App::book_only(book("/r"), "t".into());
    let screen = screen(&app);
    let list = list_pane(&screen);
    let line = &list[row(&list, "err-size").unwrap()];
    for column in ["approved", "customer", "error", "This email would"] {
        assert!(line.contains(column), "{column}: {line}");
    }
    let terminal = terminal(&app);
    let buffer = terminal.backend().buffer();
    let status_cell = |id: &str| {
        let y = row(&list, id).unwrap() as u16;
        &buffer[(STATUS_X, y)]
    };
    assert_eq!(status_cell("toast-saved").fg, Color::Yellow);
    assert_eq!(status_cell("err-size").fg, Color::Green);
    assert_eq!(status_cell("staff-note").fg, Color::Blue);
    assert!(status_cell("cta-upload").modifier.contains(Modifier::DIM));
}
