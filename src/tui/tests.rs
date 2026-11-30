use std::collections::BTreeSet;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

use crate::model::{
    Criterion, CriterionStatus, Decision, DecisionStatus, Graph, Note, State, Task,
};
use crate::store::Store;
use crate::tui::app::{App, STATE_ORDER, Tab};
use crate::tui::source::Source;
use crate::tui::ui;
use crate::tui::{chart, chart_view};

pub(super) const WIDTH: u16 = 120;
pub(super) const HEIGHT: u16 = 30;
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

fn save_diamond(store: &Store) {
    store.create("demo").unwrap();
    store
        .update("demo", |g| {
            *g = diamond();
            Ok(())
        })
        .unwrap();
}

pub(super) fn terminal(app: &App) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    terminal
}

pub(super) fn screen(app: &App) -> Vec<String> {
    let terminal = terminal(app);
    let buffer = terminal.backend().buffer();
    (0..HEIGHT)
        .map(|y| (0..WIDTH).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

/// Presses Tab until `tab` is on screen, so a test does not depend on the order of the tabs.
pub(super) fn open(app: &mut App, tab: Tab) {
    for _ in 0..app.tabs().len() {
        if app.tab == tab {
            return;
        }
        press(app, &[KeyCode::Tab]);
    }
    assert_eq!(app.tab, tab, "no {tab:?} tab");
}

pub(super) fn press(app: &mut App, keys: &[KeyCode]) {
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
    save_diamond(&store);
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
    save_diamond(&store);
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
    open(&mut app, Tab::Decisions);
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
    assert_eq!(
        rows[1],
        ["b", "c", "d", "a"],
        "c and d tie at 1 and keep ID order"
    );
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

    open(&mut app, Tab::Decisions);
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

/// Screen position of a chart canvas cell, with the chart drawn at 120x30 and not scrolled:
/// two header rows and the block's top border above, its left border beside.
fn chart_cell(x: u16, y: u16) -> (usize, usize) {
    (usize::from(x) + 1, usize::from(y) + 3)
}

fn char_at(screen: &[String], (x, y): (usize, usize)) -> char {
    screen[y].chars().nth(x).unwrap()
}

#[test]
fn the_diamond_draws_one_junction_and_an_arrow_into_each_box() {
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Tab]);
    let screen = screen(&app);
    let laid = app.chart();
    assert_eq!(app.chart_width.get(), 118);

    let into_api = laid.edges.iter().find(|e| e.to == "api").unwrap();
    assert_eq!(
        char_at(&screen, chart_cell(into_api.in_x, into_api.arrow)),
        '▼'
    );
    let api = &laid.slots[laid.slot("api").unwrap()];
    assert_eq!(into_api.in_x, api.x + 12);
    assert_eq!(into_api.arrow + 1, api.y);

    let (_, top) = chart_cell(0, into_api.top);
    let (_, bottom) = chart_cell(0, into_api.arrow);
    let junctions: Vec<char> = screen[top..=bottom]
        .iter()
        .flat_map(|l| l.chars().skip(1).take(118))
        .filter(|c| "┬┴├┤┼".contains(*c))
        .collect();
    assert_eq!(junctions, ['┴'], "migrate fans out to api and cms");
}

#[test]
fn a_row_wider_than_the_chart_wraps_onto_lines_of_the_same_layer() {
    let tasks: Vec<String> = (0..10).map(|i| format!("t{i}")).collect();
    let edges: Vec<(&str, &[&str])> = tasks.iter().map(|t| (t.as_str(), &[][..])).collect();
    let laid = chart::lay_out(&graph_of(&edges), false, 58);
    let placed: Vec<(usize, usize, u16, u16)> = laid
        .slots
        .iter()
        .map(|s| (s.layer, s.line, s.x, s.y))
        .collect();
    let expected: Vec<(usize, usize, u16, u16)> = (0..10)
        .map(|i| (0, i / 2, (i as u16 % 2) * 30, (i as u16 / 2) * 6))
        .collect();
    assert_eq!(placed, expected);
    assert_eq!(laid.layers, [(0..10).collect::<Vec<_>>()]);
}

#[test]
fn the_chart_scrolls_to_the_selection_and_clamps_when_d_hides_it() {
    let mut chain: Vec<Task> = (0..6)
        .map(|i| {
            let deps: Vec<String> = (i > 0).then(|| format!("s{}", i - 1)).into_iter().collect();
            let deps: Vec<&str> = deps.iter().map(String::as_str).collect();
            task(&format!("s{i}"), "step", State::Done, &deps)
        })
        .collect();
    chain.push(task("z", "left to do", State::Todo, &[]));
    let mut graph = Graph::new("g");
    graph.tasks = chain;
    let mut app = App::new(graph, "t".into());
    press(&mut app, &[KeyCode::Tab, KeyCode::End]);
    assert_eq!(app.chart_selected_id().as_deref(), Some("s5"));

    let draw = |app: &App| {
        let mut terminal = Terminal::new(TestBackend::new(120, 15)).unwrap();
        terminal.draw(|frame| ui::draw(frame, app)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..15u16)
            .map(|y| {
                (0..120u16)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<String>>()
    };
    let screen = draw(&app);
    assert!(app.chart_scroll.get() > 0);
    assert!(
        screen.iter().any(|l| l.contains(" s5 ")),
        "{}",
        screen.join("\n")
    );

    press(&mut app, &[KeyCode::Char('d')]);
    let screen = draw(&app);
    assert_eq!(app.chart_scroll.get(), 0);
    assert!(screen.iter().any(|l| l.contains(" z ")));
}

#[test]
fn a_ready_box_carries_the_ready_mark() {
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Tab]);
    let screen = screen(&app);
    assert!(
        screen
            .iter()
            .any(|l| l.contains(&format!("{} api ", ui::READY_MARK)))
    );
    assert!(
        !screen
            .iter()
            .any(|l| l.contains(&format!("{} cms ", ui::READY_MARK)))
    );
}

#[test]
fn the_chart_selection_survives_a_reload() {
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Tab]);
    app.chart_select("cms");
    let mut graph = diamond();
    graph
        .tasks
        .push(task("aaa", "Comes first", State::Todo, &[]));
    app.reloaded(graph, "t".into());
    assert_eq!(app.chart_selected_id().as_deref(), Some("cms"));
}

#[test]
fn chart_keys_h_k_home_and_end_move_as_the_help_says() {
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Tab, KeyCode::End]);
    assert_eq!(
        app.chart_selected_id().as_deref(),
        Some("e2e"),
        "End: last box"
    );
    press(&mut app, &[KeyCode::Char('k')]);
    assert_eq!(
        app.chart_selected_id().as_deref(),
        Some("api"),
        "k: nearest box a row up"
    );
    press(&mut app, &[KeyCode::Char('l'), KeyCode::Char('l')]);
    assert_eq!(
        app.chart_selected_id().as_deref(),
        Some("cms"),
        "l stops at the row's end"
    );
    press(&mut app, &[KeyCode::Char('h'), KeyCode::Char('h')]);
    assert_eq!(
        app.chart_selected_id().as_deref(),
        Some("api"),
        "h stops at the row's start"
    );
    press(&mut app, &[KeyCode::Home]);
    assert_eq!(
        app.chart_selected_id().as_deref(),
        Some("migrate"),
        "Home: first box"
    );
    press(&mut app, &[KeyCode::Char('k')]);
    assert_eq!(
        app.chart_selected_id().as_deref(),
        Some("migrate"),
        "k stops at the top"
    );
}

#[test]
fn a_task_below_a_cycle_sits_below_it() {
    let graph = graph_of(&[("A", &["Z"]), ("Z", &["Y"]), ("X", &["Y"]), ("Y", &["X"])]);
    let layers = chart::layers(&graph, false);
    assert!(
        layers["Z"] > layers["Y"] && layers["Z"] > layers["X"],
        "{layers:?}"
    );
    assert!(layers["A"] > layers["Z"], "{layers:?}");
}

#[test]
fn wide_titles_are_cut_by_display_width_and_keep_the_border() {
    let mut graph = diamond();
    graph.tasks[0].title = "漢".repeat(30);
    let mut app = App::new(graph, "t".into());
    press(&mut app, &[KeyCode::Tab]);
    let terminal = terminal(&app);
    let buffer = terminal.backend().buffer();
    let laid = app.chart();
    let api = &laid.slots[laid.slot("api").unwrap()];
    let (x, y) = chart_cell(api.x, api.y + 2);
    let right = x as u16 + chart::BOX_WIDTH - 1;
    assert_eq!(buffer[(right, y as u16)].symbol(), "│");
    assert_eq!(
        buffer[(right - 2, y as u16)].symbol(),
        "…",
        "12 wide characters, then …"
    );
    assert_eq!(
        chart_view::cut(&"漢".repeat(30), 26),
        format!("{}…", "漢".repeat(12))
    );
}

#[test]
fn the_up_line_counts_the_deps_it_cannot_fit() {
    let deps: Vec<String> = ["TG-1", "TG-2", "TG-10", "TG-11", "TG-12", "TG-13"]
        .map(String::from)
        .into();
    let line = chart_view::up_line(&deps, 26);
    assert_eq!(line, "↑ TG-1, TG-2, TG-10 +3");
    assert_eq!(chart_view::up_line(&deps[..2], 26), "↑ TG-1, TG-2");
    let long = vec!["a-very-long-task-id-indeed-yes".to_owned(), "b".to_owned()];
    let line = chart_view::up_line(&long, 26);
    assert!(line.ends_with("… +1"), "{line}");
    assert!(line.chars().count() <= 26, "{line}");
}

#[test]
fn a_box_exit_is_bright_when_any_of_its_edges_is_on_the_chain() {
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Tab]);
    app.chart_select("api");
    let terminal = terminal(&app);
    let buffer = terminal.backend().buffer();
    let laid = app.chart();
    let migrate = &laid.slots[laid.slot("migrate").unwrap()];
    let out_x = laid
        .edges
        .iter()
        .find(|e| e.from == "migrate")
        .unwrap()
        .out_x;
    let (x, y) = chart_cell(out_x, migrate.y + chart::BOX_HEIGHT - 1);
    let cell = &buffer[(x as u16, y as u16)];
    assert_eq!(cell.symbol(), "┬");
    assert!(
        !cell.modifier.contains(Modifier::DIM),
        "migrate to api is on the chain, migrate to cms is not"
    );
}

#[test]
fn the_chosen_task_comes_back_when_esc_clears_the_filter_that_hid_it() {
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Char('j'), KeyCode::Char('j')]);
    assert_eq!(app.selected_task().unwrap().id, "cms");
    press(
        &mut app,
        &[
            KeyCode::Char('/'),
            KeyCode::Char('e'),
            KeyCode::Char('n'),
            KeyCode::Char('d'),
        ],
    );
    assert_ne!(
        app.selected_task().unwrap().id,
        "cms",
        "cms is filtered out"
    );
    press(&mut app, &[KeyCode::Esc]);
    assert_eq!(app.selected_task().unwrap().id, "cms");
}

#[test]
fn d_twice_in_the_chart_returns_to_the_chosen_task() {
    let mut graph = diamond();
    graph.tasks[1].state = State::Done;
    let mut app = App::new(graph, "t".into());
    press(
        &mut app,
        &[KeyCode::Tab, KeyCode::Char('j'), KeyCode::Char('l')],
    );
    assert_eq!(app.chart_selected_id().as_deref(), Some("cms"));
    press(&mut app, &[KeyCode::Char('d')]);
    assert_eq!(
        app.chart_selected_id().as_deref(),
        Some("api"),
        "first box while cms is hidden"
    );
    press(&mut app, &[KeyCode::Char('d')]);
    assert_eq!(app.chart_selected_id().as_deref(), Some("cms"));
}

#[test]
fn a_reload_that_brings_the_chosen_task_back_selects_it_again() {
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Char('j'), KeyCode::Char('j')]);
    app.chart_select("cms");
    let mut without = diamond();
    without.tasks.retain(|t| t.id != "cms");
    app.reloaded(without, "t".into());
    assert_ne!(app.selected_task().unwrap().id, "cms");
    assert_ne!(app.chart_selected_id().as_deref(), Some("cms"));

    app.reloaded(diamond(), "t".into());
    assert_eq!(app.selected_task().unwrap().id, "cms");
    assert_eq!(app.chart_selected_id().as_deref(), Some("cms"));
}

#[test]
fn altgr_characters_type_into_the_filter() {
    let mut app = App::new(diamond(), "t".into());
    press(&mut app, &[KeyCode::Char('/')]);
    app.on_key(KeyEvent::new(
        KeyCode::Char('@'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    ));
    assert_eq!(app.text_filter, "@");
}

#[test]
fn tg_book_naming_no_book_is_noted_while_book_naming_none_fails() {
    use crate::copy::BookStore;
    use crate::copy::model::Book;
    use crate::tui::{BookChoice, open_book};

    let home = tempfile::tempdir().unwrap();
    let books = BookStore::new(home.path());
    let (book, note) = open_book(&books, BookChoice::Env("web".into())).unwrap();
    assert!(book.is_none());
    assert_eq!(note.as_deref(), Some("TG_BOOK names no book web"));
    let Err(error) = open_book(&books, BookChoice::Flag("web".into())) else {
        panic!("--book naming no book opened");
    };
    assert!(format!("{error:#}").contains("no book web"), "{error:#}");

    books.create_new(Book::new("web", "/r")).unwrap();
    let (book, note) = open_book(&books, BookChoice::Env("web".into())).unwrap();
    assert_eq!(book.map(|(_, b)| b.name), Some("web".to_owned()));
    assert_eq!(note, None);
}

#[test]
fn tg_book_never_stops_the_graph_picker_while_book_does() {
    use crate::tui::{BookChoice, picks_graph};

    assert!(picks_graph(false, &BookChoice::None));
    assert!(picks_graph(false, &BookChoice::Env("web".into())));
    assert!(!picks_graph(false, &BookChoice::Flag("web".into())));
    assert!(!picks_graph(true, &BookChoice::Env("web".into())));
    assert!(!picks_graph(true, &BookChoice::None));
}

#[test]
fn the_status_line_shows_a_note_beside_the_keys() {
    let mut app = App::new(diamond(), "t".into());
    app.note = Some("TG_BOOK names no book web".into());
    let status = screen(&app).last().unwrap().clone();
    assert!(
        status.contains("TG_BOOK names no book web · q quit"),
        "{status}"
    );
}

#[test]
fn the_header_names_the_graph_prefix_only_when_it_has_one() {
    let header = |graph: Graph| screen(&App::new(graph, "t".into()))[0].clone();
    let plain = header(diamond());
    assert!(plain.starts_with(" demo  "), "{plain}");
    assert!(!plain.contains("-NN"), "{plain}");

    let mut numbered = diamond();
    numbered.set_prefix("roll").unwrap();
    let numbered = header(numbered);
    assert!(numbered.starts_with(" demo roll-NN  "), "{numbered}");
}

fn criterion(id: &str, status: CriterionStatus) -> Criterion {
    let mut criterion = Criterion::new(id.into(), format!("criterion {id}"), None);
    criterion.status = status;
    criterion
}

#[test]
fn the_header_counts_met_criteria_and_says_when_the_graph_is_done() {
    let header = |graph: Graph| screen(&App::new(graph, "t".into()))[0].clone();
    assert!(!header(diamond()).contains("criteria"));

    let mut open = diamond();
    open.criteria = vec![
        criterion("C1", CriterionStatus::Met),
        criterion("C2", CriterionStatus::Open),
        criterion("C3", CriterionStatus::Dropped),
    ];
    let open = header(open);
    assert!(open.contains("◎ 1/2 criteria met"), "{open}");

    let mut done = diamond();
    done.criteria = vec![
        criterion("C1", CriterionStatus::Met),
        criterion("C2", CriterionStatus::Dropped),
    ];
    let done = header(done);
    assert!(done.contains("✓ done, 1/1 criteria met"), "{done}");
}

fn graph_with_objective() -> Graph {
    let mut graph = diamond();
    graph.objective = Some("Customers can pay invoices by card".into());
    let mut met = criterion("C1", CriterionStatus::Met);
    met.text = "Card payment works on staging".into();
    met.closed_by = Some("tom".into());
    met.closed_at = Some("2026-11-30T10:00:00Z".into());
    met.note = Some("staging run".into());
    let mut dropped = criterion("C3", CriterionStatus::Dropped);
    dropped.closed_by = Some("em".into());
    dropped.note = Some("out of scope".into());
    graph.criteria = vec![met, criterion("C2", CriterionStatus::Open), dropped];
    graph
}

#[test]
fn the_objective_tab_comes_last_and_counts_met_criteria_in_its_label() {
    let mut app = App::new(graph_with_objective(), "t".into());
    assert!(screen(&app)[1].contains(" Objective (1/2) "));
    open(&mut app, Tab::Objective);

    let mut done = graph_with_objective();
    done.criteria[1].status = CriterionStatus::Met;
    assert!(screen(&App::new(done, "t".into()))[1].contains(" Objective ✓ "));
}

#[test]
fn the_objective_tab_shows_the_objective_what_is_left_and_each_criterion() {
    let mut app = App::new(graph_with_objective(), "t".into());
    open(&mut app, Tab::Objective);
    let shown = screen(&app).join("\n");
    assert!(
        shown.contains("Customers can pay invoices by card"),
        "{shown}"
    );
    assert!(shown.contains("not done: 1 of 2 criteria open"), "{shown}");
    assert!(
        shown.contains("C1   met     Card payment works on staging"),
        "{shown}"
    );
    assert!(shown.contains("C3   dropped criterion C3"), "{shown}");
    assert!(shown.contains("met by      tom"), "{shown}");
    assert!(shown.contains("evidence    staging run"), "{shown}");

    press(&mut app, &[KeyCode::End]);
    assert_eq!(app.selected_criterion().map(|c| c.id.as_str()), Some("C3"));
    let shown = screen(&app).join("\n");
    assert!(shown.contains("dropped by  em"), "{shown}");
    assert!(shown.contains("reason      out of scope"), "{shown}");
}

#[test]
fn the_objective_tab_says_how_to_start_on_a_graph_without_one() {
    let mut app = App::new(diamond(), "t".into());
    open(&mut app, Tab::Objective);
    let shown = screen(&app).join("\n");
    assert!(
        shown.contains("no objective; set one with `tg objective <text>`"),
        "{shown}"
    );
    assert!(shown.contains("no criteria yet"), "{shown}");
}

#[test]
fn a_multi_line_objective_keeps_its_line_breaks() {
    let mut graph = graph_with_objective();
    graph.objective = Some("Customers pay by card\nand refunds reconcile".into());
    let mut app = App::new(graph, "t".into());
    open(&mut app, Tab::Objective);
    let shown = screen(&app);
    let row = |text: &str| shown.iter().position(|l| l.contains(text));
    let first = row("Customers pay by card").expect("first line shown");
    assert_eq!(row("and refunds reconcile"), Some(first + 1));
    assert!(row("not done: 1 of 2 criteria open").is_some());
}
