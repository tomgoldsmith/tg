use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::model::{Graph, Note, State, Task};
use crate::store::Store;
use crate::tui::app::App;
use crate::tui::source::Source;
use crate::tui::ui;

const WIDTH: u16 = 120;
const HEIGHT: u16 = 30;
/// Where the list pane ends at 120 columns: 40% of the width.
const LIST_WIDTH: usize = 48;

fn task(id: &str, title: &str, state: State, deps: &[&str]) -> Task {
    let mut task = Task::new(id, title);
    task.state = state;
    task.deps = deps.iter().map(|d| (*d).to_owned()).collect();
    task
}

/// A diamond whose ID order (api, cms, e2e, migrate) differs from its dependency order.
fn diamond() -> Graph {
    let mut graph = Graph::new("demo");
    let mut api = task("api", "Build the endpoint", State::Todo, &["migrate"]);
    api.repo = Some("backend".into());
    api.notes = vec![
        Note {
            at: "2026-11-26T10:00:00Z".into(),
            by: Some("em".into()),
            text: "first note".into(),
        },
        Note {
            at: "2026-11-26T11:00:00Z".into(),
            by: None,
            text: "second note".into(),
        },
    ];
    graph.tasks = vec![
        api,
        task("cms", "Build the screen", State::InProgress, &["migrate"]),
        task("e2e", "Check end to end", State::Todo, &["api", "cms"]),
        task("migrate", "Change the schema", State::Done, &[]),
    ];
    graph
}

fn screen(app: &App) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..HEIGHT)
        .map(|y| (0..WIDTH).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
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

fn row_of(pane: &[String], id: &str) -> usize {
    pane.iter()
        .position(|l| l.split_whitespace().any(|w| w == id))
        .unwrap_or_else(|| panic!("{id} not in the list:\n{}", pane.join("\n")))
}

fn detail_line<'a>(pane: &'a [String], label: &str) -> &'a str {
    pane.iter()
        .find(|l| l.trim_start_matches('│').trim_start().starts_with(label))
        .unwrap_or_else(|| panic!("no {label} line:\n{}", pane.join("\n")))
}

#[test]
fn the_list_puts_deps_before_their_dependents() {
    let list = list_pane(&screen(&App::new(diamond(), "t".into())));
    let rows: Vec<usize> = ["migrate", "api", "cms", "e2e"]
        .iter()
        .map(|id| row_of(&list, id))
        .collect();
    assert!(rows.is_sorted(), "{rows:?}\n{}", list.join("\n"));
}

#[test]
fn only_tasks_that_tg_ready_lists_carry_the_ready_mark() {
    let list = list_pane(&screen(&App::new(diamond(), "t".into())));
    assert!(list[row_of(&list, "api")].contains(ui::READY_MARK));
    for not_ready in ["cms", "e2e", "migrate"] {
        assert!(
            !list[row_of(&list, not_ready)].contains(ui::READY_MARK),
            "{not_ready}"
        );
    }
}

#[test]
fn the_detail_shows_deps_with_their_state_and_the_dependents() {
    let mut app = App::new(diamond(), "t".into());
    app.select("e2e");
    let detail = detail_pane(&screen(&app));
    assert!(detail_line(&detail, "deps").contains("api (todo), cms (in_progress)"));
    assert!(detail_line(&detail, "dependents").contains("none"));

    app.select("migrate");
    let detail = detail_pane(&screen(&app));
    assert!(detail_line(&detail, "dependents").contains("api (todo), cms (in_progress)"));
}

#[test]
fn the_detail_lists_notes_newest_first() {
    let mut app = App::new(diamond(), "t".into());
    app.select("api");
    let detail = detail_pane(&screen(&app));
    let row = |text: &str| detail.iter().position(|l| l.contains(text)).unwrap();
    let second = row("second note");
    let first = row("first note");
    assert!(second < first, "{}", detail.join("\n"));
}

#[test]
fn the_selection_stays_on_its_task_when_a_reload_adds_one_above_it() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.create(&diamond()).unwrap();
    let (mut source, graph) = Source::open(&store, "demo").unwrap();
    let mut app = App::new(graph, "t".into());
    app.select("cms");
    assert_eq!(app.selected_index(), Some(2));
    assert!(source.poll().is_none(), "nothing changed yet");

    store
        .update("demo", |g| {
            g.tasks.push(Task::new("aaa", "Comes first"));
            Ok(())
        })
        .unwrap();
    let graph = source.poll().expect("the file changed").unwrap();
    app.reloaded(graph, "12:00:00".into());

    assert_eq!(app.selected_task().unwrap().id, "cms");
    assert_eq!(app.selected_index(), Some(3));
    let screen = screen(&app);
    assert!(screen[0].contains("reloaded 12:00:00"));
    assert!(
        detail_pane(&screen)
            .iter()
            .any(|l| l.contains("Build the screen"))
    );
}

#[test]
fn a_failed_reload_keeps_the_last_good_graph_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.create(&diamond()).unwrap();
    let (mut source, graph) = Source::open(&store, "demo").unwrap();
    let mut app = App::new(graph, "t".into());

    std::fs::write(store.graph_path("demo"), "{ not json").unwrap();
    let error = source.poll().expect("the file changed").unwrap_err();
    app.reload_failed(&error);

    assert_eq!(app.graph().tasks.len(), 4);
    let screen = screen(&app);
    assert!(screen[HEIGHT as usize - 1].contains("reload failed"));
    assert!(source.poll().is_some(), "a failed read is retried");
}
