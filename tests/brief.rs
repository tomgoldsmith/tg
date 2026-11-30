mod common;

use common::Env;
use serde_json::json;

const BRIEF: &str =
    "Goal: add the card payment endpoint.\nAcceptance: tests cover a declined card.";

#[test]
fn add_stores_a_brief_and_show_prints_it_in_full() {
    let env = Env::new();
    let added = env.json(&["add", "A", "Endpoint", "--brief", BRIEF]);
    assert_eq!(added["brief"], BRIEF);
    assert_eq!(env.file()["tasks"][0]["brief"], BRIEF);

    let shown = env.stdout(&["show", "A"]);
    assert!(
        shown.contains(
            "  brief\n    Goal: add the card payment endpoint.\n    Acceptance: tests cover a declined card."
        ),
        "{shown}"
    );
}

#[test]
fn a_brief_is_read_from_a_file_or_stdin_without_its_trailing_newline() {
    let env = Env::new();
    let path = env.home.path().join("brief.md");
    std::fs::write(
        &path,
        format!(
            "{BRIEF}

"
        ),
    )
    .unwrap();
    let path = path.to_str().unwrap();
    assert_eq!(
        env.json(&["add", "A", "a", "--brief-file", path])["brief"],
        BRIEF
    );

    let out = env
        .tg()
        .args(["--json", "add", "B", "b", "--brief-file", "-"])
        .write_stdin(format!("{BRIEF}\n"))
        .assert()
        .success();
    let added: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(added["brief"], BRIEF);
}

#[test]
fn set_replaces_or_clears_the_brief() {
    let env = Env::new();
    env.run(&["add", "A", "a", "--brief", "old"]);
    assert_eq!(env.json(&["set", "A", "--brief", "new"])["brief"], "new");
    assert_eq!(
        env.json(&["set", "A", "--clear", "brief"])["brief"],
        json!(null)
    );
    assert!(
        env.fails(&["set", "A", "--brief", "x", "--clear", "brief"])
            .contains("--brief and --clear brief both given")
    );
}

#[test]
fn every_printed_task_has_a_brief_even_when_unset() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    assert_eq!(env.json(&["list"])[0]["brief"], json!(null));
    assert_eq!(env.json(&["show", "A"])["brief"], json!(null));
    assert_eq!(env.json(&["ready"])[0]["brief"], json!(null));
}

#[test]
fn a_graph_without_briefs_keeps_its_version_and_one_with_a_brief_is_version_3() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    assert_eq!(env.file()["version"], 1);
    assert!(env.file()["tasks"][0].get("brief").is_none());
    env.run(&["set", "A", "--brief", "b"]);
    assert_eq!(env.file()["version"], 3);
}

#[test]
fn an_empty_brief_file_is_refused() {
    let env = Env::new();
    let path = env.home.path().join("empty.md");
    std::fs::write(&path, "\n").unwrap();
    let err = env.fails(&["add", "A", "a", "--brief-file", path.to_str().unwrap()]);
    assert!(err.contains("is empty"), "{err}");
    assert_eq!(env.file()["tasks"], json!([]));
}

#[test]
fn a_brief_and_a_brief_file_are_refused_together_and_so_is_clearing_while_setting() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    let err = env.fails(&["set", "A", "--brief", "x", "--brief-file", "-"]);
    assert!(err.contains("cannot be used with"), "{err}");
    let err = env.fails(&["set", "A", "--brief-file", "-", "--clear", "brief"]);
    assert!(
        err.contains("--brief-file and --clear brief both given"),
        "{err}"
    );
}
