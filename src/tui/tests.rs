use std::collections::BTreeSet;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

use crate::model::{Decision, DecisionStatus, Graph, Note, State, Task};
use crate::store::Store;
use crate::tui::app::{App, STATE_ORDER, Tab};
use crate::tui::chart;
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

fn terminal(app: &App) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    terminal
}

fn screen(app: &App) -> Vec<String> {
    let terminal = terminal(app);
    let buffer = terminal.backend().buffer();
    (0..HEIGHT)
        .map(|y| (0..WIDTH).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

fn press(app: &mut App, keys: &[KeyCode]) {
    for key in keys {
        app.on_key(KeyEvent::new(*key, KeyModifiers::NONE));
    }
}

fn list_ids(app: &App) -> Vec<String> {
    let list = list_pane(&screen(app));
    let mut rows: Vec<(usize, &str)> = ["api", "cms", "e2e", "migrate"]
        .into_iter()
        .filter_map(|id| {
            list.iter()
                .position(|l| l.split_whitespace().any(|w| w == id))
                .map(|row| (row, id))
        })
        .collect();
    rows.sort();
    rows.into_iter().map(|(_, id)| id.to_owned()).collect()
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

#[test]
fn s_sorts_active_work_first_and_back_again() {
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Char('s')]);
    assert_eq!(list_ids(&app), ["cms", "api", "e2e", "migrate"]);
    press(&mut app, &[KeyCode::Char('s')]);
    assert_eq!(list_ids(&app), ["migrate", "api", "cms", "e2e"]);
}

#[test]
fn f_steps_through_states_in_sort_order_and_esc_clears_every_filter() {
    let mut app = App::new(diamond(), "t".into());
    let mut seen = Vec::new();
    for _ in 0..7 {
        press(&mut app, &[KeyCode::Char('f')]);
        seen.push(app.state_filter);
    }
    let mut expected: Vec<Option<State>> = STATE_ORDER.iter().copied().map(Some).collect();
    expected.push(None);
    assert_eq!(seen, expected);

    press(&mut app, &[KeyCode::Char('f')]);
    assert_eq!(list_ids(&app), ["cms"], "in_progress only");
    press(
        &mut app,
        &[KeyCode::Char('f'), KeyCode::Char('f'), KeyCode::Char('f')],
    );
    assert_eq!(list_ids(&app), ["api", "e2e"], "todo only");
    press(&mut app, &[KeyCode::Char('r')]);
    assert_eq!(list_ids(&app), ["api"], "todo and ready");
    press(
        &mut app,
        &[KeyCode::Char('/'), KeyCode::Char('x'), KeyCode::Enter],
    );
    assert_eq!(list_ids(&app), Vec::<String>::new());

    press(&mut app, &[KeyCode::Esc]);
    assert_eq!(app.state_filter, None);
    assert!(!app.ready_only);
    assert_eq!(app.text_filter, "");
    assert_eq!(list_ids(&app), ["migrate", "api", "cms", "e2e"]);
}

#[test]
fn the_text_filter_matches_ids_and_titles_and_ignores_chords() {
    let mut app = App::new(diamond(), "t".into());
    let typed = |text: &str| text.chars().map(KeyCode::Char).collect::<Vec<_>>();
    press(&mut app, &[KeyCode::Char('/')]);
    press(&mut app, &typed("e2e"));
    assert_eq!(list_ids(&app), ["e2e"], "by ID");
    app.on_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    app.on_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT));
    assert_eq!(app.text_filter, "e2e");
    press(
        &mut app,
        &[KeyCode::Backspace, KeyCode::Backspace, KeyCode::Backspace],
    );
    press(&mut app, &typed("End"));
    assert_eq!(list_ids(&app), ["api", "e2e"], "by title, ignoring case");
    press(&mut app, &[KeyCode::Char('q')]);
    assert_eq!(app.text_filter, "Endq", "q is text while typing");

    press(&mut app, &[KeyCode::Backspace, KeyCode::Enter]);
    assert!(!app.typing_filter);
    assert_eq!(list_ids(&app), ["api", "e2e"], "Enter keeps the filter");
    press(&mut app, &[KeyCode::Esc]);
    assert_eq!(list_ids(&app), ["migrate", "api", "cms", "e2e"]);
}

#[test]
fn the_decisions_tab_highlights_live_defaults_and_shows_who_ruled() {
    let mut graph = diamond();
    let decision = |id: &str, status, ruled_by: Option<&str>| Decision {
        id: id.into(),
        at: "2026-11-26T10:00:00Z".into(),
        by: "em".into(),
        text: format!("text of {id}"),
        status,
        tasks: vec!["api".into()],
        ruled_at: ruled_by.map(|_| "2026-11-26T12:00:00Z".into()),
        ruled_by: ruled_by.map(Into::into),
    };
    graph.decisions = vec![
        decision("D1", DecisionStatus::Ruled, Some("tom")),
        decision("D2", DecisionStatus::LiveDefault, None),
    ];
    let mut app = App::new(graph, "t".into());
    press(&mut app, &[KeyCode::BackTab]);
    assert_eq!(app.tab, Tab::Decisions);

    let terminal = terminal(&app);
    let buffer = terminal.backend().buffer();
    let screen = screen(&app);
    let list = list_pane(&screen);
    let colour_of = |id: &str| {
        let y = list.iter().position(|l| l.contains(id)).unwrap();
        let x = list[y].chars().position(|c| c == 'D').unwrap();
        buffer[(x as u16, y as u16)].fg
    };
    assert_eq!(colour_of("D2"), Color::Yellow);
    assert_ne!(colour_of("D1"), Color::Yellow);

    let detail = detail_pane(&screen);
    assert!(detail_line(&detail, "ruled by").contains("tom"));
    assert!(detail_line(&detail, "ruled at").contains("2026-11-26T12:00:00Z"));
}

fn graph_of(edges: &[(&str, &[&str])]) -> Graph {
    let mut graph = Graph::new("g");
    graph.tasks = edges
        .iter()
        .map(|(id, deps)| task(id, id, State::Todo, deps))
        .collect();
    graph
}

fn layer_list(graph: &Graph, hide_finished: bool) -> Vec<(String, usize)> {
    chart::layers(graph, hide_finished).into_iter().collect()
}

fn pairs(list: &[(&str, usize)]) -> Vec<(String, usize)> {
    list.iter().map(|(id, l)| ((*id).to_owned(), *l)).collect()
}

#[test]
fn a_task_sits_one_layer_below_its_deepest_dep() {
    assert_eq!(
        layer_list(&diamond(), false),
        pairs(&[("api", 1), ("cms", 1), ("e2e", 2), ("migrate", 0)])
    );
    let chain = graph_of(&[("a", &[]), ("b", &["a"]), ("c", &["b"])]);
    assert_eq!(
        layer_list(&chain, false),
        pairs(&[("a", 0), ("b", 1), ("c", 2)])
    );
    let skip = graph_of(&[("A", &[]), ("B", &["A"]), ("D", &["A", "B"])]);
    assert_eq!(
        layer_list(&skip, false),
        pairs(&[("A", 0), ("B", 1), ("D", 2)])
    );
}

#[test]
fn a_skip_edge_is_named_in_the_box_instead_of_drawn() {
    let skip = graph_of(&[("A", &[]), ("B", &["A"]), ("D", &["A", "B"])]);
    let laid = chart::lay_out(&skip, false, 118);
    let drawn: Vec<(&str, &str)> = laid
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str()))
        .collect();
    assert_eq!(drawn, [("A", "B"), ("B", "D")]);
    assert_eq!(laid.undrawn.get("D"), Some(&vec!["A".to_owned()]));

    let mut app = App::new(skip, "t".into());
    press(&mut app, &[KeyCode::Tab]);
    assert!(screen(&app).iter().any(|l| l.contains("↑ A ")));
}

#[test]
fn each_row_is_ordered_by_where_its_deps_sit_in_the_row_above() {
    let graph = graph_of(&[
        ("P", &[]),
        ("Q", &[]),
        ("R", &[]),
        ("a", &["R"]),
        ("b", &["P"]),
        ("c", &["P", "R"]),
        ("d", &["Q"]),
    ]);
    let rows = chart::rows(&graph, false);
    assert_eq!(rows[0], ["P", "Q", "R"]);
    assert_eq!(rows[1], ["b", "c", "d", "a"], "c and d tie at 1, then ID");
}

#[test]
fn the_chain_is_everything_upstream_and_downstream_and_the_rest_is_dimmed() {
    let expected: BTreeSet<String> = ["api", "e2e", "migrate"].map(String::from).into();
    assert_eq!(chart::chain(&diamond(), "api"), expected);

    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Tab]);
    app.chart_select("api");
    let terminal = terminal(&app);
    let buffer = terminal.backend().buffer();
    let screen = screen(&app);
    let dimmed = |id: &str| {
        let needle = format!(" {id} ");
        let (y, byte) = screen
            .iter()
            .enumerate()
            .find_map(|(y, l)| l.find(&needle).map(|b| (y, b)))
            .unwrap();
        let x = screen[y][..byte].chars().count() + 1;
        buffer[(x as u16, y as u16)]
            .modifier
            .contains(Modifier::DIM)
    };
    assert!(dimmed("cms"));
    assert!(!dimmed("api"));
    assert!(!dimmed("e2e"));
    assert!(!dimmed("migrate"));
}

#[test]
fn d_hides_finished_tasks_and_their_dependents_move_up() {
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Tab, KeyCode::Char('d')]);
    assert_eq!(app.tab, Tab::Chart);
    assert_eq!(
        layer_list(app.graph(), app.hide_finished),
        pairs(&[("api", 0), ("cms", 0), ("e2e", 1)])
    );
    assert!(!app.chart().slots.iter().any(|s| s.id == "migrate"));
}

#[test]
fn chart_keys_move_by_row_and_enter_shows_the_task_in_the_tasks_tab() {
    let mut app = App::new(diamond(), "t".into());
    press(
        &mut app,
        &[KeyCode::Char('f'), KeyCode::Char('f'), KeyCode::Tab],
    );
    assert_eq!(app.chart_selected_id().as_deref(), Some("migrate"));
    press(&mut app, &[KeyCode::Char('j'), KeyCode::Char('l')]);
    assert_eq!(app.chart_selected_id().as_deref(), Some("cms"));
    press(&mut app, &[KeyCode::Char('j')]);
    assert_eq!(app.chart_selected_id().as_deref(), Some("e2e"));

    press(&mut app, &[KeyCode::Enter]);
    assert_eq!(app.tab, Tab::Tasks);
    assert_eq!(app.state_filter, None, "the review filter hid e2e");
    assert_eq!(app.selected_task().unwrap().id, "e2e");
}

#[test]
fn the_selection_follows_its_task_through_a_reload_without_an_explicit_select() {
    let mut app = App::new(diamond(), "t".into());
    assert_eq!(app.selected_task().unwrap().id, "migrate");
    assert_eq!(app.chart_selected_id().as_deref(), Some("migrate"));

    let mut graph = diamond();
    graph
        .tasks
        .push(task("aaa", "Comes first", State::Todo, &[]));
    app.reloaded(graph, "t".into());

    assert_eq!(app.selected_task().unwrap().id, "migrate");
    assert_eq!(app.selected_index(), Some(1));
    assert_eq!(app.chart_selected_id().as_deref(), Some("migrate"));
    let detail = detail_pane(&screen(&app));
    assert!(detail.iter().any(|l| l.contains("Change the schema")));
}

#[test]
fn panes_sit_side_by_side_from_100_columns_and_stack_below() {
    let [list, detail] = ui::split_body(Rect::new(0, 0, 100, 20));
    assert_eq!(list.y, detail.y);
    assert!(list.x < detail.x);
    let [list, detail] = ui::split_body(Rect::new(0, 0, 99, 20));
    assert_eq!(list.x, detail.x);
    assert!(list.y < detail.y);
}

#[test]
fn drawing_an_empty_graph_in_a_tiny_terminal_does_not_panic() {
    for (width, height) in [(1, 1), (20, 5)] {
        for tabs in 0..3 {
            let mut app = App::new(Graph::new("e"), "t".into());
            for _ in 0..tabs {
                press(&mut app, &[KeyCode::Tab]);
            }
            for help in [false, true] {
                app.show_help = help;
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            }
        }
    }
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Tab]);
    let mut terminal = Terminal::new(TestBackend::new(20, 5)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
}

#[test]
fn multi_line_notes_and_decisions_get_a_row_per_line() {
    let mut graph = diamond();
    graph.tasks[3].notes = vec![Note {
        at: "2026-11-26T10:00:00Z".into(),
        by: None,
        text: "first line\nsecond line".into(),
    }];
    graph.decisions = vec![Decision {
        id: "D1".into(),
        at: "2026-11-26T10:00:00Z".into(),
        by: "em".into(),
        text: "decided this\nbecause of that".into(),
        status: DecisionStatus::Ruled,
        tasks: Vec::new(),
        ruled_at: None,
        ruled_by: None,
    }];
    let mut app = App::new(graph, "t".into());
    let detail = detail_pane(&screen(&app));
    let row = |pane: &[String], text: &str| pane.iter().position(|l| l.contains(text));
    let first = row(&detail, "first line").expect("first line shown");
    assert_eq!(row(&detail, "second line"), Some(first + 1));

    press(&mut app, &[KeyCode::BackTab]);
    let screen = screen(&app);
    let detail = detail_pane(&screen);
    let first = row(&detail, "decided this").expect("decision shown");
    assert_eq!(row(&detail, "because of that"), Some(first + 1));
    let list = list_pane(&screen);
    assert!(row(&list, "decided this").is_some());
    assert!(
        row(&list, "because of that").is_none(),
        "the list shows the first line"
    );
}

#[test]
fn the_chart_lays_out_a_graph_with_a_cycle() {
    let graph = graph_of(&[("a", &["p"]), ("p", &["q"]), ("q", &["p"])]);
    let laid = chart::lay_out(&graph, false, 118);
    let mut ids: Vec<&str> = laid.slots.iter().map(|s| s.id.as_str()).collect();
    ids.sort();
    assert_eq!(ids, ["a", "p", "q"]);
}
