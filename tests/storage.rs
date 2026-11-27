mod common;

use std::process::Stdio;

use common::Env;
use predicates::str::contains;
use tg::store::Store;

#[test]
fn init_writes_a_version_1_file_and_refuses_an_existing_graph() {
    let env = Env::new();
    let file = env.file();
    assert_eq!(file["version"], 1);
    assert_eq!(file["name"], "g");
    let text = std::fs::read_to_string(env.graph_file()).unwrap();
    assert!(text.starts_with("{\n  \"version\": 1,"), "{text}");

    assert!(env.fails(&["init", "g"]).contains("already exists"));
}

#[test]
fn graphs_lists_graph_files_by_name() {
    let env = Env::new();
    env.run(&["init", "other"]);
    assert_eq!(env.json(&["graphs"]), serde_json::json!(["g", "other"]));
}

#[test]
fn graphs_on_a_missing_directory_is_empty() {
    let env = Env::empty();
    let home = env.home.path().join("not-yet");
    let out = env
        .tg()
        .env("TG_HOME", &home)
        .args(["--json", "graphs"])
        .assert()
        .success();
    assert_eq!(
        String::from_utf8_lossy(&out.get_output().stdout).trim(),
        "[]"
    );
}

#[test]
fn a_command_without_a_graph_names_both_ways_to_pick_one() {
    let env = Env::new();
    env.tg()
        .env_remove("TG_GRAPH")
        .arg("list")
        .assert()
        .failure()
        .stderr(contains("--graph <name> or set TG_GRAPH"));
}

#[test]
fn invalid_graph_names_are_rejected_before_touching_the_disk() {
    let env = Env::empty();
    for bad in ["../x", "a/b", ".hidden", "a.b"] {
        env.tg()
            .args(["init", bad])
            .assert()
            .failure()
            .stderr(contains("invalid graph name"));
        env.tg()
            .args(["--graph", bad, "list"])
            .assert()
            .failure()
            .stderr(contains("invalid graph name"));
    }
    assert!(!env.home.path().parent().unwrap().join("x.json").exists());
    assert_eq!(std::fs::read_dir(env.home.path()).unwrap().count(), 0);
}

#[test]
fn invalid_task_ids_are_rejected() {
    let env = Env::new();
    for bad in ["../x", "a b", "_a", "x.y"] {
        assert!(
            env.fails(&["add", bad, "title"])
                .contains("invalid task ID"),
            "{bad}"
        );
    }
    assert_eq!(env.file()["tasks"], serde_json::json!([]));
}

#[test]
fn add_refuses_a_duplicate_id_and_an_unknown_dep() {
    let env = Env::new();
    env.run(&["add", "A", "first"]);
    assert!(env.fails(&["add", "A", "again"]).contains("already exists"));
    assert!(
        env.fails(&["add", "B", "second", "--dep", "Z"])
            .contains("dependency Z")
    );
    assert_eq!(Env::ids(&env.file()["tasks"]), ["A"]);
}

#[test]
fn a_graph_that_does_not_exist_says_how_to_create_it() {
    let env = Env::new();
    let err = env.fails(&["--graph", "nope", "list"]);
    assert!(
        err.contains("no graph nope in") && err.contains("run `tg init nope`"),
        "{err}"
    );
    assert!(!env.home.path().join("nope.json").exists());
}

#[test]
fn a_usage_error_under_json_is_a_json_object_on_stderr() {
    let env = Env::new();
    let out = env.tg().args(["--json", "add"]).assert().code(2);
    let err: serde_json::Value = serde_json::from_slice(&out.get_output().stderr).unwrap();
    let message = err["error"].as_str().unwrap();
    assert!(
        message.contains("required arguments were not provided"),
        "{message}"
    );
    assert!(out.get_output().stdout.is_empty());
}

#[test]
fn errors_under_json_are_a_json_object_on_stderr() {
    let env = Env::new();
    let out = env.tg().args(["--json", "show", "nope"]).assert().failure();
    let err: serde_json::Value = serde_json::from_slice(&out.get_output().stderr).unwrap();
    assert!(err["error"].as_str().unwrap().contains("no task nope"));
    assert!(out.get_output().stdout.is_empty());
}

#[test]
fn tasks_are_stored_sorted_by_id() {
    let env = Env::new();
    env.run(&["add", "c", "third"]);
    env.run(&["add", "a", "first"]);
    env.run(&["add", "b", "second", "--dep", "c", "--dep", "a"]);
    let file = env.file();
    assert_eq!(Env::ids(&file["tasks"]), ["a", "b", "c"]);
    assert_eq!(file["tasks"][1]["deps"], serde_json::json!(["a", "c"]));
}

#[test]
fn list_filters_by_state_and_repo() {
    let env = Env::new();
    env.run(&["add", "A", "one", "--repo", "web"]);
    env.run(&["add", "B", "two", "--repo", "api"]);
    assert_eq!(Env::ids(&env.json(&["list", "--repo", "api"])), ["B"]);
    assert_eq!(
        Env::ids(&env.json(&["list", "--state", "todo"])),
        ["A", "B"]
    );
    assert_eq!(
        Env::ids(&env.json(&["list", "--state", "done"])),
        Vec::<String>::new()
    );
}

#[test]
fn show_includes_dependents() {
    let env = Env::new();
    env.run(&["add", "A", "base"]);
    env.run(&["add", "B", "uses A", "--dep", "A"]);
    let shown = env.json(&["show", "A"]);
    assert_eq!(shown["dependents"], serde_json::json!(["B"]));
    env.tg()
        .args(["show", "A"])
        .assert()
        .success()
        .stdout(contains("dependents B"));
}

#[test]
fn a_saved_graph_is_byte_stable_when_saved_again_unchanged() {
    let env = Env::new();
    env.run(&["add", "b", "second \"quoted\" ✓"]);
    env.run(&["add", "a", "first", "--repo", "r", "--owner", "o"]);
    env.run(&["note", "a", "a note", "--by", "em"]);
    env.run(&[
        "decide",
        "ship it",
        "--by",
        "em",
        "--default",
        "--task",
        "a",
    ]);
    let before = std::fs::read(env.graph_file()).unwrap();

    let store = Store::new(env.home.path());
    store.update("g", |_| Ok(())).unwrap();
    let after = std::fs::read(env.graph_file()).unwrap();
    assert_eq!(
        String::from_utf8(before).unwrap(),
        String::from_utf8(after).unwrap()
    );
}

#[test]
fn concurrent_adds_all_land() {
    let env = Env::new();
    let children: Vec<_> = (0..20)
        .map(|i| {
            std::process::Command::new(env!("CARGO_BIN_EXE_tg"))
                .env("TG_HOME", env.home.path())
                .env("TG_GRAPH", "g")
                .args(["add", &format!("T{i:02}"), &format!("task {i}")])
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    assert_eq!(env.file()["tasks"].as_array().unwrap().len(), 20);
}

#[test]
fn a_copied_graph_file_is_refused_and_the_original_left_alone() {
    let env = Env::new();
    env.run(&["init", "a"]);
    env.run(&["--graph", "a", "add", "A", "first"]);
    let a = env.home.path().join("a.json");
    let b = env.home.path().join("b.json");
    std::fs::copy(&a, &b).unwrap();
    let a_before = std::fs::read(&a).unwrap();
    let b_before = std::fs::read(&b).unwrap();

    for args in [
        &["--graph", "b", "add", "B", "second"][..],
        &["--graph", "b", "list"],
    ] {
        let err = env.fails(args);
        assert!(err.contains("holds graph \"a\", not \"b\""), "{err}");
    }
    assert_eq!(std::fs::read(&a).unwrap(), a_before);
    assert_eq!(std::fs::read(&b).unwrap(), b_before);
}

#[test]
fn tg_home_expands_a_leading_tilde_from_home() {
    let env = Env::empty();
    env.tg()
        .env("HOME", env.home.path())
        .env("TG_HOME", "~/graphs")
        .args(["init", "g"])
        .assert()
        .success();
    assert!(env.home.path().join("graphs").join("g.json").exists());
}

#[test]
fn a_relative_tg_home_is_refused() {
    let env = Env::empty();
    env.tg()
        .current_dir(env.home.path())
        .env("TG_HOME", "graphs")
        .args(["init", "g"])
        .assert()
        .failure()
        .stderr(contains("TG_HOME must be an absolute path"));
    assert_eq!(std::fs::read_dir(env.home.path()).unwrap().count(), 0);
}

#[test]
fn a_file_from_a_newer_tg_is_refused_for_its_version() {
    let env = Env::new();
    let mut file = env.file();
    file["version"] = serde_json::json!(3);
    file["labels"] = serde_json::json!([]);
    std::fs::write(env.graph_file(), file.to_string()).unwrap();
    let err = env.fails(&["list"]);
    assert!(
        err.contains("format version 3, written by a newer tg; this tg reads version 2"),
        "{err}"
    );
}

#[test]
fn a_field_this_tg_does_not_know_is_refused_rather_than_dropped() {
    let env = Env::new();
    env.run(&["add", "A", "first"]);
    let mut file = env.file();
    file["tasks"][0]["colour"] = serde_json::json!("red");
    std::fs::write(env.graph_file(), file.to_string()).unwrap();
    let before = std::fs::read(env.graph_file()).unwrap();
    let err = env.fails(&["set", "A", "--state", "done"]);
    assert!(err.contains("unknown field `colour`"), "{err}");
    assert_eq!(std::fs::read(env.graph_file()).unwrap(), before);
}

#[test]
fn a_temp_file_left_by_a_crash_is_replaced() {
    let env = Env::new();
    let tmp = env.home.path().join(".g.json.tmp");
    std::fs::write(&tmp, "half a graph").unwrap();
    env.run(&["add", "A", "first"]);
    assert!(!tmp.exists());
    assert_eq!(Env::ids(&env.file()["tasks"]), ["A"]);
}

#[test]
fn a_reader_that_stops_early_gets_no_panic() {
    let env = Env::new();
    Store::new(env.home.path())
        .update("g", |graph| {
            for i in 0..3000 {
                let task = tg::model::Task::new(&format!("T{i:04}"), &"x".repeat(200));
                graph.tasks.push(task);
            }
            Ok(())
        })
        .unwrap();
    for args in [&["list"][..], &["--json", "list"]] {
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_tg"))
            .env("TG_HOME", env.home.path())
            .env("TG_GRAPH", "g")
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut first = [0u8; 1];
        std::io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut first).unwrap();
        drop(child.stdout.take());
        let out = child.wait_with_output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{args:?}");
        assert!(out.status.success(), "{args:?}");
    }
}

const FULL_GRAPH: &str = r#"{
  "version": 1,
  "name": "g",
  "created_at": "2026-01-01T00:00:00Z",
  "tasks": [
    {
      "id": "A",
      "title": "every field",
      "state": "review",
      "repo": "api",
      "branch": "feat/a",
      "worktree": "/work/api-a",
      "head": "1a2b3c4d5e",
      "pr": 101,
      "owner": "eng-1",
      "deps": ["B"],
      "notes": [
        { "at": "2026-01-01T00:01:00Z", "by": "eng-1", "text": "with a by" },
        { "at": "2026-01-01T00:02:00Z", "by": null, "text": "without one" }
      ],
      "created_at": "2026-01-01T00:00:00Z",
      "updated_at": "2026-01-01T00:02:00Z"
    },
    {
      "id": "B",
      "title": "no optional fields",
      "state": "done",
      "deps": [],
      "notes": [],
      "created_at": "2026-01-01T00:00:00Z",
      "updated_at": "2026-01-01T00:00:00Z"
    }
  ],
  "decisions": [
    {
      "id": "D1",
      "at": "2026-01-01T00:03:00Z",
      "by": "em",
      "text": "ruled after a default",
      "status": "ruled",
      "tasks": ["A"],
      "ruled_at": "2026-01-01T00:04:00Z",
      "ruled_by": "tom"
    },
    {
      "id": "D2",
      "at": "2026-01-01T00:05:00Z",
      "by": "em",
      "text": "never ruled",
      "status": "live-default",
      "tasks": []
    }
  ]
}
"#;

#[test]
fn a_file_with_every_field_set_and_absent_optionals_loads_and_saves() {
    let env = Env::new();
    std::fs::write(env.graph_file(), FULL_GRAPH).unwrap();

    for args in [&["list"][..], &["show", "A"], &["decisions"], &["blocked"]] {
        env.run(args);
    }
    let task = env.json(&["show", "A"]);
    assert_eq!(task["worktree"], "/work/api-a");
    assert_eq!(task["pr"], 101);
    assert_eq!(task["notes"][1]["by"], serde_json::json!(null));

    Store::new(env.home.path()).update("g", |_| Ok(())).unwrap();
    env.run(&["rule", "D2", "--by", "tom"]);

    let file = env.file();
    let expected: serde_json::Value = serde_json::from_str(FULL_GRAPH).unwrap();
    assert_eq!(file["tasks"][0], expected["tasks"][0]);
    assert_eq!(file["tasks"][1]["repo"], serde_json::json!(null));
    assert_eq!(file["decisions"][0], expected["decisions"][0]);
    assert_eq!(file["decisions"][1]["ruled_by"], "tom");
}
