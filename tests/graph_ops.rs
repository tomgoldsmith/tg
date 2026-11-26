mod common;

use std::process::Stdio;

use common::Env;
use predicates::str::contains;
use serde_json::json;

fn chain(env: &Env) {
    env.run(&["add", "A", "a"]);
    env.run(&["add", "B", "b", "--dep", "A"]);
    env.run(&["add", "C", "c", "--dep", "B"]);
}

#[test]
fn dep_add_refuses_a_cycle_and_names_its_path() {
    let env = Env::new();
    chain(&env);
    let before = std::fs::read(env.graph_file()).unwrap();
    let err = env.fails(&["dep", "add", "A", "C"]);
    assert!(err.contains("A -> C -> B -> A"), "{err}");
    assert_eq!(std::fs::read(env.graph_file()).unwrap(), before);
}

#[test]
fn dep_add_refuses_a_self_dep() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    let err = env.fails(&["dep", "add", "A", "A"]);
    assert!(err.contains("A -> A"), "{err}");
    assert_eq!(env.file()["tasks"][0]["deps"], json!([]));
}

#[test]
fn dep_add_and_rm_change_the_edge() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    env.run(&["add", "B", "b"]);
    assert_eq!(env.json(&["dep", "add", "B", "A"])["deps"], json!(["A"]));
    assert_eq!(env.json(&["dep", "add", "B", "A"])["deps"], json!(["A"]));
    assert!(env.fails(&["dep", "add", "B", "Z"]).contains("no task Z"));
    assert_eq!(env.json(&["dep", "rm", "B", "A"])["deps"], json!([]));
    assert!(
        env.fails(&["dep", "rm", "B", "A"])
            .contains("does not depend on")
    );
}

#[test]
fn ready_needs_every_dep_done_or_dropped_and_only_lists_todo() {
    let env = Env::new();
    env.run(&["add", "done-dep", "x"]);
    env.run(&["add", "dropped-dep", "x"]);
    env.run(&["add", "open-dep", "x"]);
    env.run(&[
        "add",
        "waits-on-done",
        "x",
        "--dep",
        "done-dep",
        "--dep",
        "dropped-dep",
    ]);
    env.run(&[
        "add",
        "waits-on-open",
        "x",
        "--dep",
        "done-dep",
        "--dep",
        "open-dep",
    ]);
    env.run(&["add", "started", "x", "--dep", "done-dep"]);
    env.run(&["set", "done-dep", "--state", "done"]);
    env.run(&["set", "dropped-dep", "--state", "dropped"]);
    env.run(&["set", "started", "--state", "in_progress"]);

    assert_eq!(
        Env::ids(&env.json(&["ready"])),
        ["open-dep", "waits-on-done"]
    );
}

#[test]
fn blocked_lists_unfinished_tasks_with_the_deps_holding_them() {
    let env = Env::new();
    chain(&env);
    env.run(&["add", "D", "d", "--dep", "A", "--dep", "C"]);
    env.run(&["set", "A", "--state", "done"]);
    env.run(&["add", "E", "e", "--dep", "B"]);
    env.run(&["set", "E", "--state", "dropped"]);

    let blocked = env.json(&["blocked"]);
    assert_eq!(Env::ids(&blocked), ["C", "D"]);
    assert_eq!(blocked[0]["waiting_on"], json!(["B"]));
    assert_eq!(blocked[1]["waiting_on"], json!(["C"]));
}

#[test]
fn blocked_lists_a_task_set_to_blocked_with_nothing_holding_it() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    env.run(&["add", "B", "b"]);
    env.run(&["set", "A", "--state", "blocked"]);

    let blocked = env.json(&["blocked"]);
    assert_eq!(Env::ids(&blocked), ["A"]);
    assert_eq!(blocked[0]["waiting_on"], json!([]));
    env.tg()
        .arg("blocked")
        .assert()
        .success()
        .stdout(contains("state: blocked"));
}

#[test]
fn blocked_names_a_dep_missing_from_the_graph() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    env.run(&["add", "B", "b", "--dep", "A"]);
    env.run(&["add", "C", "c"]);
    env.run(&["dep", "add", "B", "C"]);
    let mut file = env.file();
    file["tasks"].as_array_mut().unwrap().remove(0);
    std::fs::write(env.graph_file(), file.to_string()).unwrap();

    let blocked = env.json(&["blocked"]);
    assert_eq!(Env::ids(&blocked), ["B"]);
    assert_eq!(blocked[0]["waiting_on"], json!(["A", "C"]));
    assert_eq!(blocked[0]["missing"], json!(["A"]));
    env.tg()
        .arg("blocked")
        .assert()
        .success()
        .stdout(contains("A (missing), C (todo)"));
}

#[test]
fn add_with_itself_as_a_dep_is_refused_as_a_cycle() {
    let env = Env::new();
    let err = env.fails(&["add", "A", "a", "--dep", "A"]);
    assert!(err.contains("cycle A -> A"), "{err}");
    assert!(!err.contains("not a task"), "{err}");
    assert_eq!(env.file()["tasks"], json!([]));
}

#[test]
fn worktree_is_stored_as_an_absolute_path_with_symlinks_left_as_given() {
    let env = Env::new();
    let cwd = tempfile::tempdir().unwrap();
    std::fs::create_dir(cwd.path().join("wt")).unwrap();
    let cwd_real = std::fs::canonicalize(cwd.path()).unwrap();
    let worktree = |args: &[&str]| {
        let out = env
            .tg()
            .current_dir(cwd.path())
            .arg("--json")
            .args(args)
            .assert()
            .success();
        let task: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
        task["worktree"].clone()
    };

    assert_eq!(
        worktree(&["add", "A", "a", "--worktree", "wt"]),
        json!(cwd_real.join("wt"))
    );
    assert_eq!(
        worktree(&["set", "A", "--worktree", "not-yet"]),
        json!(cwd_real.join("not-yet"))
    );

    let link = cwd.path().join("link");
    std::os::unix::fs::symlink(cwd.path().join("wt"), &link).unwrap();
    let link = link.to_str().unwrap();
    assert_eq!(worktree(&["set", "A", "--worktree", link]), json!(link));
}

#[test]
fn rm_refuses_while_tasks_depend_on_it() {
    let env = Env::new();
    chain(&env);
    let err = env.fails(&["rm", "A"]);
    assert!(
        err.contains("B depends on it") && err.contains("--force"),
        "{err}"
    );
    assert_eq!(Env::ids(&env.file()["tasks"]), ["A", "B", "C"]);
}

#[test]
fn rm_force_removes_the_task_and_the_edges_to_it() {
    let env = Env::new();
    chain(&env);
    let out = env.json(&["rm", "B", "--force"]);
    assert_eq!(out["removed"]["id"], "B");
    assert_eq!(out["unlinked"], json!(["C"]));
    let file = env.file();
    assert_eq!(Env::ids(&file["tasks"]), ["A", "C"]);
    assert_eq!(file["tasks"][1]["deps"], json!([]));
}

#[test]
fn set_changes_only_the_given_fields_and_clear_unsets_one() {
    let env = Env::new();
    env.run(&[
        "add", "A", "a", "--repo", "web", "--branch", "feat", "--owner", "eng1",
    ]);
    let created = env.file()["tasks"][0].clone();
    let task = env.json(&[
        "set", "A", "--head", "abc1234", "--pr", "42", "--clear", "owner",
    ]);
    assert_eq!(task["head"], "abc1234");
    assert_eq!(task["pr"], 42);
    assert_eq!(task["owner"], json!(null));
    assert_eq!(task["repo"], "web");
    assert_eq!(task["branch"], "feat");
    assert_eq!(task["title"], "a");
    assert_eq!(task["state"], "todo");
    assert_eq!(task["created_at"], created["created_at"]);
}

#[test]
fn set_refuses_nothing_to_change_and_a_set_and_clear_of_one_field() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    assert!(env.fails(&["set", "A"]).contains("nothing to change"));
    assert!(
        env.fails(&["set", "A", "--repo", "r", "--clear", "repo"])
            .contains("pick one")
    );
}

#[test]
fn note_appends_in_order() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    env.run(&["note", "A", "first", "--by", "em"]);
    let task = env.json(&["note", "A", "second"]);
    assert_eq!(task["notes"][0]["text"], "first");
    assert_eq!(task["notes"][0]["by"], "em");
    assert_eq!(task["notes"][1]["text"], "second");
    assert_eq!(task["notes"][1]["by"], json!(null));
}

#[test]
fn graph_draws_dep_to_dependent_edges_with_state_labels() {
    let env = Env::new();
    chain(&env);
    env.tg()
        .args(["graph"])
        .assert()
        .success()
        .stdout(contains("n0[\"A: a [todo]\"]"))
        .stdout(contains("n0 --> n1"));
    env.tg()
        .args(["graph", "--format", "dot"])
        .assert()
        .success()
        .stdout(contains("\"B\" [label=\"B: b [todo]\"];"))
        .stdout(contains("\"A\" -> \"B\";"));
}

#[test]
fn line_breaks_in_free_text_stay_on_one_line_of_the_table() {
    let env = Env::new();
    env.run(&[
        "add",
        "A",
        "first\nsecond",
        "--owner",
        "eng\n1",
        "--repo",
        "web\napp",
        "--branch",
        "feat\na",
        "--worktree",
        "/wt\na",
    ]);
    env.run(&["note", "A", "line one\r\nline two", "--by", "e\nm"]);
    let list = env.tg().arg("list").assert().success();
    let list = String::from_utf8_lossy(&list.get_output().stdout).into_owned();
    assert_eq!(list.lines().count(), 2, "{list}");
    assert!(list.contains("first second"), "{list}");
    assert!(list.contains("feat a"), "{list}");

    let show = env.tg().args(["show", "A"]).assert().success();
    let show = String::from_utf8_lossy(&show.get_output().stdout).into_owned();
    assert!(show.starts_with("A  first second\n"), "{show}");
    for line in [
        "owner      eng 1\n",
        "repo       web app\n",
        "branch     feat a\n",
        "worktree   /wt a\n",
    ] {
        assert!(show.contains(line), "{line:?} in {show}");
    }
    assert!(show.contains(" e m: line one line two\n"), "{show}");
    assert_eq!(env.file()["tasks"][0]["title"], "first\nsecond");

    env.run(&["decide", "use\nPostgres", "--by", "e\nm", "--default"]);
    env.run(&["rule", "D1", "--by", "t\nom"]);
    let decisions = env.tg().arg("decisions").assert().success();
    let decisions = String::from_utf8_lossy(&decisions.get_output().stdout).into_owned();
    assert_eq!(decisions.lines().count(), 2, "{decisions}");
    assert!(decisions.contains("e m, ruled by t om"), "{decisions}");
}

#[test]
fn set_note_and_dep_bump_updated_at_of_only_the_task_they_change() {
    const OLD: &str = "2000-01-01T00:00:00Z";
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    env.run(&["add", "B", "b"]);
    let age_every_task = || {
        tg::store::Store::new(env.home.path())
            .update("g", |graph| {
                for task in &mut graph.tasks {
                    task.updated_at = OLD.to_owned();
                }
                Ok(())
            })
            .unwrap();
    };
    let commands: [&[&str]; 4] = [
        &["set", "B", "--state", "in_progress"],
        &["note", "B", "progress"],
        &["dep", "add", "B", "A"],
        &["dep", "rm", "B", "A"],
    ];
    for args in commands {
        age_every_task();
        let task = env.json(args);
        assert_eq!(task["id"], "B");
        assert_ne!(task["updated_at"], OLD, "{args:?}");
        let file = env.file();
        assert_eq!(file["tasks"][0]["updated_at"], OLD, "{args:?} touched A");
        assert_eq!(
            file["tasks"][1]["updated_at"], task["updated_at"],
            "{args:?}"
        );
    }
}

#[test]
fn concurrent_sets_and_notes_all_land() {
    let env = Env::new();
    for i in 0..10 {
        env.run(&["add", &format!("T{i}"), "t"]);
    }
    env.run(&["add", "N", "notes"]);
    let spawn = |args: Vec<String>| {
        std::process::Command::new(env!("CARGO_BIN_EXE_tg"))
            .env("TG_HOME", env.home.path())
            .env("TG_GRAPH", "g")
            .args(args)
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut children = Vec::new();
    for i in 0..10 {
        children.push(spawn(vec![
            "set".into(),
            format!("T{i}"),
            "--state".into(),
            "in_progress".into(),
            "--owner".into(),
            format!("eng{i}"),
        ]));
        children.push(spawn(vec!["note".into(), "N".into(), format!("note {i}")]));
    }
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }

    let file = env.file();
    let task = |id: &str| {
        file["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == id)
            .unwrap()
            .clone()
    };
    for i in 0..10 {
        let task = task(&format!("T{i}"));
        assert_eq!(task["state"], "in_progress", "T{i}");
        assert_eq!(task["owner"], format!("eng{i}"));
    }
    let mut notes: Vec<String> = task("N")["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["text"].as_str().unwrap().to_owned())
        .collect();
    notes.sort();
    let expected: Vec<String> = (0..10).map(|i| format!("note {i}")).collect();
    assert_eq!(notes, expected);
}
