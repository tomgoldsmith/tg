mod common;

use std::process::Stdio;

use common::Env;
use predicates::str::contains;
use serde_json::json;

/// A throwaway TG_HOME whose graph `g` numbers its tasks roll-NN.
fn numbered() -> Env {
    let env = Env::empty();
    env.run(&["init", "g", "--prefix", "roll"]);
    env
}

fn keys(value: &serde_json::Value) -> Vec<String> {
    value.as_object().expect("object").keys().cloned().collect()
}

#[test]
fn init_with_a_prefix_stores_it_and_prints_it() {
    let env = Env::empty();
    let graph = env.json(&["init", "g", "--prefix", "roll"]);
    assert_eq!(graph["prefix"], "roll");
    assert_eq!(graph["last_number"], 0);
    assert_eq!(graph["version"], 2);
    assert_eq!(
        keys(&graph),
        [
            "created_at",
            "criteria",
            "decisions",
            "last_number",
            "name",
            "objective",
            "prefix",
            "tasks",
            "version"
        ]
    );
    let text = std::fs::read_to_string(env.graph_file()).unwrap();
    assert!(
        text.contains("\"prefix\": \"roll\",\n  \"last_number\": 0,\n  \"tasks\""),
        "{text}"
    );
    env.tg()
        .args(["init", "h", "--prefix", "roll"])
        .assert()
        .success()
        .stdout(contains("tasks are numbered roll-01, …"));
}

#[test]
fn init_without_a_prefix_prints_it_as_null_and_leaves_it_out_of_the_file() {
    let env = Env::empty();
    let graph = env.json(&["init", "g"]);
    assert_eq!(graph["prefix"], json!(null));
    assert_eq!(graph["last_number"], json!(null));
    assert_eq!(graph["version"], 1);
    assert_eq!(
        keys(&env.file()),
        ["created_at", "decisions", "name", "tasks", "version"]
    );
}

#[test]
fn an_invalid_prefix_is_refused_before_touching_the_disk() {
    let env = Env::empty();
    for bad in ["Roll", "2a", "ro-ll", "toolongprefix", ""] {
        env.tg()
            .args(["init", "g", "--prefix", bad])
            .assert()
            .failure()
            .stderr(contains("invalid prefix"));
    }
    assert!(!env.graph_file().exists());
}

#[test]
fn add_without_an_id_takes_the_next_number() {
    let env = numbered();
    env.tg()
        .args(["add", "First"])
        .assert()
        .success()
        .stdout("added roll-01\n");
    let second = env.json(&["add", "Second", "--dep", "roll-01", "--repo", "api"]);
    assert_eq!(second["id"], "roll-02");
    assert_eq!(second["title"], "Second");
    assert_eq!(second["deps"], json!(["roll-01"]));
    assert_eq!(second["repo"], "api");
    assert_eq!(env.json(&["add", "Third"])["id"], "roll-03");
    assert_eq!(
        Env::ids(&env.file()["tasks"]),
        ["roll-01", "roll-02", "roll-03"]
    );
    assert_eq!(env.file()["last_number"], 3);
}

#[test]
fn numbers_grow_to_three_digits_past_99() {
    let env = Env::new();
    env.run(&["add", "roll-99", "Ninety-nine"]);
    env.run(&["prefix", "roll"]);
    assert_eq!(env.json(&["add", "Next"])["id"], "roll-100");
    assert_eq!(env.json(&["add", "Next"])["id"], "roll-101");
}

#[test]
fn the_count_stops_cleanly_at_the_largest_number() {
    let env = numbered();
    let mut file = env.file();
    file["last_number"] = json!(u64::MAX - 1);
    std::fs::write(env.graph_file(), file.to_string()).unwrap();
    assert_eq!(
        env.json(&["add", "Last"])["id"],
        format!("roll-{}", u64::MAX)
    );
    let before = std::fs::read(env.graph_file()).unwrap();
    for args in [
        &["add", "After the last"][..],
        &["add", "After the last", "--dep", "roll-01"],
    ] {
        let err = env.fails(args);
        assert!(
            err.contains("has taken every number up to roll-18446744073709551615"),
            "{err}"
        );
    }
    let err = env.fails(&["add", "roll-18446744073709551615", "Again"]);
    assert!(err.contains("already exists"), "{err}");
    assert_eq!(std::fs::read(env.graph_file()).unwrap(), before);
}

#[test]
fn a_removed_number_is_never_reused() {
    let env = numbered();
    env.run(&["add", "First"]);
    env.run(&["add", "Second"]);
    env.run(&["rm", "roll-02"]);
    assert_eq!(env.json(&["add", "Third"])["id"], "roll-03");

    let err = env.fails(&["add", "roll-02", "Again"]);
    assert!(err.contains("numbers only go up"), "{err}");
    assert!(err.contains("the next, roll-04"), "{err}");
    assert_eq!(Env::ids(&env.file()["tasks"]), ["roll-01", "roll-03"]);
}

#[test]
fn an_explicit_id_is_accepted_only_when_it_is_the_next() {
    let env = numbered();
    assert_eq!(env.json(&["add", "roll-01", "First"])["id"], "roll-01");
    assert_eq!(env.json(&["add", "roll-02", "Second"])["id"], "roll-02");
    let before = std::fs::read(env.graph_file()).unwrap();
    let err = env.fails(&["add", "roll-05", "Fifth"]);
    assert!(
        err.contains("roll-05 would skip numbers") && err.contains("the next, roll-03"),
        "{err}"
    );
    assert_eq!(std::fs::read(env.graph_file()).unwrap(), before);
    assert_eq!(env.json(&["add", "Next"])["id"], "roll-03");
}

#[test]
fn one_argument_is_always_the_title_even_when_it_looks_like_an_id() {
    let env = numbered();
    let out = env
        .tg()
        .args(["--json", "add", "roll-05"])
        .assert()
        .success()
        .stderr("tg: took roll-05 as the title; to give the ID, pass a title too\n");
    let task: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(task["id"], "roll-01");
    assert_eq!(task["title"], "roll-05");
    env.tg()
        .args(["add", "Plain title"])
        .assert()
        .success()
        .stderr("");
}

#[test]
fn usage_errors_name_the_title() {
    let env = numbered();
    env.tg()
        .arg("add")
        .assert()
        .code(2)
        .stderr(contains("required arguments were not provided:\n  <TITLE>"));
    env.tg()
        .args(["add", "roll-01", "Title", "extra"])
        .assert()
        .code(2)
        .stderr(contains("unexpected argument 'extra' found"))
        .stderr(contains("Usage: tg add [OPTIONS] [ID] <TITLE>"));
}

#[test]
fn an_explicit_id_outside_the_convention_is_refused() {
    let env = numbered();
    env.run(&["add", "First"]);
    let before = std::fs::read(env.graph_file()).unwrap();
    for bad in [
        "FIRM", "roll-1", "roll-001", "roll-00", "other-02", "ROLL-02", "roll-02F",
    ] {
        let err = env.fails(&["add", bad, "Title"]);
        assert!(
            err.contains("task IDs in graph g are roll-NN") && err.contains("the next, roll-02"),
            "{bad}: {err}"
        );
    }
    assert!(
        env.fails(&["add", "roll-01", "Again"])
            .contains("task roll-01 already exists")
    );
    assert_eq!(std::fs::read(env.graph_file()).unwrap(), before);
}

#[test]
fn a_fix_round_takes_the_next_number_with_a_dep_on_the_reviewed_task() {
    let env = numbered();
    env.run(&["add", "Build it"]);
    let fix = env.json(&["add", "Fix roll-01 review findings", "--dep", "roll-01"]);
    assert_eq!(fix["id"], "roll-02");
    assert_eq!(fix["deps"], json!(["roll-01"]));
}

#[test]
fn prefix_sets_one_on_an_existing_graph_counting_past_its_numbered_tasks() {
    let env = Env::new();
    env.run(&["add", "FIRM", "legacy"]);
    env.run(&["add", "roll-04", "already numbered"]);
    let out = env.json(&["prefix", "roll"]);
    assert_eq!(
        out,
        json!({ "name": "g", "next_id": "roll-05", "prefix": "roll" })
    );
    assert_eq!(env.file()["prefix"], "roll");
    assert_eq!(env.file()["last_number"], 4);
    assert_eq!(env.file()["version"], 2);
    assert_eq!(env.json(&["add", "Next"])["id"], "roll-05");
    assert_eq!(env.json(&["show", "FIRM"])["title"], "legacy");
    env.run(&["set", "FIRM", "--state", "done"]);
}

#[test]
fn prefix_refuses_to_change_a_prefix_and_repeating_it_changes_nothing() {
    let env = numbered();
    env.run(&["add", "First"]);
    let before = std::fs::read(env.graph_file()).unwrap();
    let err = env.fails(&["prefix", "other"]);
    assert!(
        err.contains("already numbers its tasks roll-NN; a prefix cannot change"),
        "{err}"
    );
    env.tg()
        .args(["prefix", "roll"])
        .assert()
        .success()
        .stdout(contains(
            "already numbers its tasks roll-NN; the next is roll-02",
        ));
    assert_eq!(std::fs::read(env.graph_file()).unwrap(), before);
    assert!(env.fails(&["prefix", "Bad"]).contains("invalid prefix"));
}

#[test]
fn a_graph_without_a_prefix_works_as_before() {
    let env = Env::new();
    let err = env.fails(&["add", "Title only"]);
    assert!(
        err.contains("graph g has no ID prefix") && err.contains("tg prefix <p>"),
        "{err}"
    );
    assert_eq!(env.json(&["add", "A", "a"])["id"], "A");
    assert_eq!(
        env.json(&["add", "roll-01", "b", "--dep", "A"])["id"],
        "roll-01"
    );
    assert_eq!(env.json(&["add", "X-1F", "fix"])["id"], "X-1F");
    env.run(&["rm", "A", "--force"]);
    assert_eq!(env.json(&["add", "A", "again"])["id"], "A");
    assert_eq!(
        keys(&env.file()),
        ["created_at", "decisions", "name", "tasks", "version"]
    );
}

/// A graph file as written before prefixes existed.
const LEGACY_GRAPH: &str = r#"{
  "version": 1,
  "name": "g",
  "created_at": "2026-11-27T13:07:44Z",
  "tasks": [
    {
      "id": "AN-TEAM",
      "title": "legacy",
      "state": "review",
      "repo": null,
      "branch": null,
      "worktree": null,
      "head": null,
      "pr": null,
      "owner": null,
      "deps": [],
      "notes": [],
      "created_at": "2026-11-27T13:07:44Z",
      "updated_at": "2026-11-27T13:07:44Z"
    }
  ],
  "decisions": []
}
"#;

#[test]
fn a_graph_file_from_before_prefixes_loads_and_saves_unchanged() {
    let env = Env::empty();
    std::fs::write(env.graph_file(), LEGACY_GRAPH).unwrap();
    assert_eq!(Env::ids(&env.json(&["list"])), ["AN-TEAM"]);
    tg::store::Store::new(env.home.path())
        .update("g", |_| Ok(()))
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(env.graph_file()).unwrap(),
        LEGACY_GRAPH
    );
}

#[test]
fn graphs_shows_the_numbering_beside_graphs_that_have_one() {
    let env = Env::empty();
    env.run(&["init", "billing", "--prefix", "bill"]);
    env.run(&["init", "g"]);
    env.tg()
        .arg("graphs")
        .assert()
        .success()
        .stdout("billing  bill-NN\ng\n");
    assert_eq!(env.json(&["graphs"]), json!(["billing", "g"]));

    let plain = Env::new();
    plain.run(&["init", "other"]);
    plain
        .tg()
        .arg("graphs")
        .assert()
        .success()
        .stdout("g\nother\n");
}

#[test]
fn concurrent_numbered_adds_each_take_their_own_number() {
    let env = numbered();
    let children: Vec<_> = (0..20)
        .map(|i| {
            std::process::Command::new(env!("CARGO_BIN_EXE_tg"))
                .env("TG_HOME", env.home.path())
                .env("TG_GRAPH", "g")
                .args(["add", &format!("task {i}")])
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let expected: Vec<String> = (1..=20).map(|n| format!("roll-{n:02}")).collect();
    assert_eq!(Env::ids(&env.file()["tasks"]), expected);
}

#[test]
fn a_graph_with_a_prefix_is_version_2_and_one_without_stays_version_1() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    assert_eq!(env.file()["version"], 1);
    env.run(&["prefix", "roll"]);
    let text = std::fs::read_to_string(env.graph_file()).unwrap();
    assert!(text.starts_with("{\n  \"version\": 2,"), "{text}");
}

#[test]
fn a_version_1_file_with_a_prefix_loads_and_saves_as_version_2() {
    let env = numbered();
    let mut file = env.file();
    file["version"] = json!(1);
    std::fs::write(env.graph_file(), file.to_string()).unwrap();
    assert_eq!(env.json(&["add", "First"])["id"], "roll-01");
    assert_eq!(env.file()["version"], 2);
}
