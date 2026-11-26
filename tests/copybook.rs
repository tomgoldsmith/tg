use std::path::PathBuf;
use std::process::Stdio;

use assert_cmd::Command;
use serde_json::{Value, json};
use tempfile::TempDir;

/// A throwaway TG_HOME and project repo with one book, `web`, selected through TG_BOOK.
struct Env {
    home: TempDir,
    repo: TempDir,
}

impl Env {
    fn new() -> Self {
        let env = Env {
            home: tempfile::tempdir().expect("temp dir"),
            repo: tempfile::tempdir().expect("temp dir"),
        };
        let root = env.root();
        env.run(&["copy", "init", "web", "--root", root.to_str().unwrap()]);
        env
    }

    fn root(&self) -> PathBuf {
        self.repo.path().to_path_buf()
    }

    fn tg(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tg"));
        cmd.env("TG_HOME", self.home.path())
            .env("TG_BOOK", "web")
            .env_remove("TG_GRAPH");
        cmd
    }

    fn run(&self, args: &[&str]) {
        self.tg().args(args).assert().success();
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = self.tg().arg("--json").args(args).assert().success();
        serde_json::from_slice(&out.get_output().stdout).expect("stdout is JSON")
    }

    fn fails(&self, args: &[&str]) -> String {
        let out = self.tg().args(args).assert().failure();
        String::from_utf8(out.get_output().stderr.clone()).expect("utf-8 stderr")
    }

    fn book_file(&self) -> PathBuf {
        self.home.path().join("web.copy.json")
    }

    fn file(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.book_file()).expect("book file"))
            .expect("book file is JSON")
    }

    fn add(&self, id: &str, text: &str, file: &str) {
        self.run(&[
            "copy",
            "add",
            id,
            text,
            "--file",
            file,
            "--kind",
            "button",
            "--audience",
            "customer",
        ]);
    }
}

fn ids(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|e| e["id"].as_str().expect("id").to_owned())
        .collect()
}

#[test]
fn init_stores_the_absolute_root_and_refuses_an_existing_book() {
    let env = Env::new();
    let file = env.file();
    assert_eq!(file["version"], 1);
    assert_eq!(file["name"], "web");
    assert_eq!(file["entries"], json!([]));
    assert_eq!(file["root"], env.root().to_str().unwrap());
    assert!(
        env.fails(&["copy", "init", "web"])
            .contains("book web already exists")
    );

    env.tg()
        .current_dir(env.repo.path())
        .args(["copy", "init", "here"])
        .assert()
        .success();
    let here: Value =
        serde_json::from_slice(&std::fs::read(env.home.path().join("here.copy.json")).unwrap())
            .unwrap();
    let root = PathBuf::from(here["root"].as_str().unwrap());
    assert!(root.is_absolute(), "{root:?}");
    assert_eq!(
        root.canonicalize().unwrap(),
        env.repo.path().canonicalize().unwrap()
    );
}

#[test]
fn books_and_graphs_with_the_same_name_do_not_collide() {
    let env = Env::new();
    env.run(&["init", "web"]);
    env.run(&["--graph", "web", "add", "A", "a task"]);
    env.add("E1", "Save", "src/a.tsx");

    assert_eq!(env.json(&["graphs"]), json!(["web"]));
    assert_eq!(env.json(&["copy", "books"]), json!(["web"]));
    env.run(&["init", "only-graph"]);
    assert_eq!(env.json(&["copy", "books"]), json!(["web"]));
    assert_eq!(env.json(&["graphs"]), json!(["only-graph", "web"]));

    let graph: Value =
        serde_json::from_slice(&std::fs::read(env.home.path().join("web.json")).unwrap()).unwrap();
    assert_eq!(ids(&graph["tasks"]), ["A"]);
    assert_eq!(ids(&env.file()["entries"]), ["E1"]);
    for lock in ["web.lock", "web.copy.lock"] {
        assert!(env.home.path().join(lock).exists(), "{lock}");
    }
}

#[test]
fn a_command_without_a_book_names_both_ways_to_pick_one() {
    let env = Env::new();
    let out = env
        .tg()
        .env_remove("TG_BOOK")
        .args(["copy", "list"])
        .assert()
        .failure();
    let err = String::from_utf8_lossy(&out.get_output().stderr).into_owned();
    assert!(err.contains("--book <name> or set TG_BOOK"), "{err}");
    let missing = env.fails(&["copy", "--book", "nope", "list"]);
    assert!(missing.contains("run `tg copy init nope`"), "{missing}");
    assert!(
        env.fails(&["copy", "--book", "../x", "list"])
            .contains("invalid book name")
    );
}

#[test]
fn add_captures_a_draft_and_list_filters_it() {
    let env = Env::new();
    let entry = env.json(&[
        "copy",
        "add",
        "E1",
        "Save",
        "--file",
        "./src/x/../a.tsx",
        "--kind",
        "button",
        "--audience",
        "customer",
        "--task",
        "CP-1",
        "--note",
        "top bar",
    ]);
    assert_eq!(entry["status"], "draft");
    assert_eq!(entry["file"], "src/a.tsx");
    assert_eq!(entry["task"], "CP-1");
    assert_eq!(entry["notes"][0]["text"], "top bar");
    assert_eq!(entry["proposals"], json!([]));
    env.run(&[
        "copy",
        "add",
        "E2",
        "Name",
        "--file",
        "src/b.tsx",
        "--kind",
        "label",
        "--audience",
        "staff",
    ]);
    assert!(
        env.fails(&[
            "copy",
            "add",
            "E1",
            "x",
            "--file",
            "a",
            "--kind",
            "body",
            "--audience",
            "staff"
        ])
        .contains("entry E1 already exists")
    );
    assert!(
        env.fails(&[
            "copy",
            "add",
            "x.y",
            "x",
            "--file",
            "a",
            "--kind",
            "body",
            "--audience",
            "staff"
        ])
        .contains("invalid entry ID")
    );

    assert_eq!(ids(&env.json(&["copy", "list"])), ["E1", "E2"]);
    assert_eq!(
        ids(&env.json(&["copy", "list", "--audience", "staff"])),
        ["E2"]
    );
    assert_eq!(
        ids(&env.json(&["copy", "list", "--kind", "button"])),
        ["E1"]
    );
    assert_eq!(ids(&env.json(&["copy", "list", "--task", "CP-1"])), ["E1"]);
    assert_eq!(
        ids(&env.json(&["copy", "list", "--file", "./src/b.tsx"])),
        ["E2"]
    );
    assert_eq!(
        ids(&env.json(&["copy", "list", "--status", "draft"])),
        ["E1", "E2"]
    );
    assert_eq!(
        ids(&env.json(&["copy", "list", "--status", "approved"])),
        Vec::<String>::new()
    );
}

#[test]
fn a_file_outside_the_root_is_refused() {
    let env = Env::new();
    let outside = env.home.path().join("a.tsx");
    for (file, says) in [
        ("../a.tsx", "outside the book's root"),
        ("src/../../a.tsx", "outside the book's root"),
        (outside.to_str().unwrap(), "is absolute"),
    ] {
        let err = env.fails(&[
            "copy",
            "add",
            "E1",
            "Save",
            "--file",
            file,
            "--kind",
            "button",
            "--audience",
            "customer",
        ]);
        assert!(err.contains(says), "{file}: {err}");
    }
    assert_eq!(env.file()["entries"], json!([]));

    env.add("E1", "Save", "src/a.tsx");
    let err = env.fails(&["copy", "set", "E1", "--file", "../a.tsx"]);
    assert!(err.contains("outside the book's root"), "{err}");
    assert_eq!(env.file()["entries"][0]["file"], "src/a.tsx");
}

#[test]
fn set_changes_only_the_given_fields() {
    let env = Env::new();
    env.run(&[
        "copy",
        "add",
        "E1",
        "Save",
        "--file",
        "src/a.tsx",
        "--kind",
        "button",
        "--audience",
        "customer",
        "--task",
        "CP-1",
    ]);
    let entry = env.json(&[
        "copy",
        "set",
        "E1",
        "--text",
        "Save now",
        "--file",
        "src/b.tsx",
        "--kind",
        "label",
        "--clear",
        "task",
    ]);
    assert_eq!(entry["text"], "Save now");
    assert_eq!(entry["file"], "src/b.tsx");
    assert_eq!(entry["kind"], "label");
    assert_eq!(entry["audience"], "customer");
    assert_eq!(entry["task"], json!(null));
    assert!(
        env.fails(&["copy", "set", "E1"])
            .contains("nothing to change")
    );
    assert!(
        env.fails(&["copy", "set", "E1", "--task", "T", "--clear", "task"])
            .contains("pick one")
    );
}

#[test]
fn show_prints_every_field() {
    let env = Env::new();
    env.add("E1", "Save", "src/a.tsx");
    let shown = env.json(&["copy", "show", "E1"]);
    for key in [
        "applied_at",
        "applied_sha",
        "approved",
        "approved_by",
        "audience",
        "created_at",
        "file",
        "id",
        "kept_by",
        "kind",
        "notes",
        "proposals",
        "status",
        "task",
        "text",
        "updated_at",
    ] {
        assert!(shown.get(key).is_some(), "{key}");
    }
    assert!(
        env.fails(&["copy", "show", "E9"])
            .contains("no entry E9 in book web")
    );
}

#[test]
fn a_book_refuses_a_copied_file_a_newer_version_and_an_unknown_field() {
    let env = Env::new();
    env.add("E1", "Save", "src/a.tsx");
    std::fs::copy(env.book_file(), env.home.path().join("other.copy.json")).unwrap();
    let err = env.fails(&["copy", "--book", "other", "list"]);
    assert!(err.contains("holds book \"web\", not \"other\""), "{err}");

    let mut file = env.file();
    file["entries"][0]["colour"] = json!("red");
    std::fs::write(env.book_file(), file.to_string()).unwrap();
    let err = env.fails(&["copy", "list"]);
    assert!(err.contains("unknown field `colour`"), "{err}");

    let mut file = env.file();
    file["version"] = json!(2);
    std::fs::write(env.book_file(), file.to_string()).unwrap();
    let err = env.fails(&["copy", "list"]);
    assert!(
        err.contains("format version 2, written by a newer tg"),
        "{err}"
    );
}

#[test]
fn concurrent_adds_to_one_book_all_land() {
    let env = Env::new();
    let children: Vec<_> = (0..20)
        .map(|i| {
            std::process::Command::new(env!("CARGO_BIN_EXE_tg"))
                .env("TG_HOME", env.home.path())
                .env("TG_BOOK", "web")
                .args([
                    "copy",
                    "add",
                    &format!("E{i:02}"),
                    &format!("text {i}"),
                    "--file",
                    "src/a.tsx",
                    "--kind",
                    "body",
                    "--audience",
                    "staff",
                ])
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    assert_eq!(env.file()["entries"].as_array().unwrap().len(), 20);
}

fn propose(env: &Env, id: &str, text: &str) -> Value {
    env.json(&["copy", "propose", id, text, "--by", "writer"])
}

#[test]
fn propose_numbers_proposals_and_sets_proposed() {
    let env = Env::new();
    env.add("E1", "Save", "src/a.tsx");
    let first = env.json(&[
        "copy",
        "propose",
        "E1",
        "Save changes",
        "--by",
        "writer",
        "--note",
        "clearer",
    ]);
    assert_eq!(first["status"], "proposed");
    assert_eq!(first["proposals"][0]["n"], 1);
    assert_eq!(first["proposals"][0]["by"], "writer");
    assert_eq!(first["proposals"][0]["note"], "clearer");
    let second = propose(&env, "E1", "Save your changes");
    assert_eq!(second["proposals"][1]["n"], 2);
    assert_eq!(second["proposals"][1]["note"], json!(null));
}

#[test]
fn propose_refuses_different_placeholders_and_names_them() {
    let env = Env::new();
    env.add(
        "E1",
        "This email would carry {size} of {count} attachments",
        "src/a.tsx",
    );
    let err = env.fails(&[
        "copy",
        "propose",
        "E1",
        "Attachments total {limit} across {count}",
        "--by",
        "writer",
    ]);
    assert!(err.contains("missing {size}; extra {limit}"), "{err}");
    assert!(err.contains("--force"), "{err}");

    let err = env.fails(&[
        "copy",
        "propose",
        "E1",
        "{{size}} and {count}",
        "--by",
        "writer",
    ]);
    assert!(err.contains("missing {size}"), "{err}");
    assert_eq!(env.file()["entries"][0]["proposals"], json!([]));

    propose(&env, "E1", "{count} attachments come to {size}");
    let forced = env.json(&[
        "copy", "propose", "E1", "Too big", "--by", "writer", "--force",
    ]);
    assert_eq!(forced["proposals"][1]["text"], "Too big");
}

#[test]
fn approve_needs_a_proposal_and_defaults_to_the_latest() {
    let env = Env::new();
    env.add("E1", "Save", "src/a.tsx");
    let err = env.fails(&["copy", "approve", "E1", "--by", "tom"]);
    assert!(err.contains("E1 has no proposals"), "{err}");
    assert_eq!(env.file()["entries"][0]["status"], "draft");

    propose(&env, "E1", "Save changes");
    propose(&env, "E1", "Save your changes");
    let approved = env.json(&["copy", "approve", "E1", "--by", "tom"]);
    assert_eq!(approved["status"], "approved");
    assert_eq!(approved["approved"], 2);
    assert_eq!(approved["approved_by"], "tom");
    let first = env.json(&["copy", "approve", "E1", "--by", "tom", "--proposal", "1"]);
    assert_eq!(first["approved"], 1);
    let err = env.fails(&["copy", "approve", "E1", "--by", "tom", "--proposal", "3"]);
    assert!(err.contains("no proposal 3"), "{err}");

    let listed = env
        .tg()
        .args(["copy", "list"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let listed = String::from_utf8(listed).unwrap();
    assert!(listed.contains("Save changes"), "{listed}");
    assert!(!listed.contains("Save your changes"), "{listed}");
}

#[test]
fn keep_and_reopen_move_between_statuses() {
    let env = Env::new();
    env.add("E1", "Save", "src/a.tsx");
    let kept = env.json(&["copy", "keep", "E1", "--by", "tom"]);
    assert_eq!(kept["status"], "kept");
    assert_eq!(kept["kept_by"], "tom");
    let reopened = env.json(&["copy", "reopen", "E1"]);
    assert_eq!(reopened["status"], "draft");
    assert_eq!(reopened["kept_by"], json!(null));

    propose(&env, "E1", "Save changes");
    env.run(&["copy", "approve", "E1", "--by", "tom"]);
    let reopened = env.json(&["copy", "reopen", "E1"]);
    assert_eq!(reopened["status"], "proposed");
    assert_eq!(reopened["approved"], json!(null));
    assert_eq!(reopened["approved_by"], json!(null));

    let err = env.fails(&["copy", "reopen", "E1"]);
    assert!(
        err.contains("E1 is proposed: only an approved or kept entry can be reopened"),
        "{err}"
    );

    env.run(&["copy", "approve", "E1", "--by", "tom"]);
    let kept = env.json(&["copy", "keep", "E1", "--by", "tom"]);
    assert_eq!(kept["approved"], json!(null));
    let proposed = propose(&env, "E1", "Save it");
    assert_eq!(proposed["status"], "proposed");
    assert_eq!(proposed["kept_by"], json!(null));
}

#[test]
fn an_applied_entry_refuses_new_proposals_approval_and_keep() {
    let env = Env::new();
    env.add("E1", "Save", "src/a.tsx");
    propose(&env, "E1", "Save changes");
    let mut file = env.file();
    file["entries"][0]["status"] = json!("applied");
    std::fs::write(env.book_file(), file.to_string()).unwrap();

    let err = env.fails(&["copy", "propose", "E1", "Store", "--by", "writer"]);
    assert!(err.contains("E1 is applied"), "{err}");
    assert!(err.contains("add a new entry"), "{err}");
    for args in [
        &["copy", "approve", "E1", "--by", "tom"][..],
        &["copy", "keep", "E1", "--by", "tom"],
    ] {
        assert!(env.fails(args).contains("E1 is applied"), "{args:?}");
    }
    assert_eq!(
        env.file()["entries"][0]["proposals"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn set_text_on_an_approved_entry_rechecks_the_approved_placeholders() {
    let env = Env::new();
    env.add("E1", "Carry {size}", "src/a.tsx");
    propose(&env, "E1", "This email carries {size}");
    env.run(&["copy", "approve", "E1", "--by", "tom"]);

    let same = env.json(&["copy", "set", "E1", "--text", "Carries {size}"]);
    assert_eq!(same["text"], "Carries {size}");
    assert_eq!(same["status"], "approved");
    assert_eq!(same["approved"], 1);

    let err = env.fails(&["copy", "set", "E1", "--text", "Carries {bytes}"]);
    assert!(
        err.contains("approved proposal 1's placeholders differ from the new text's: missing {bytes}; extra {size}"),
        "{err}"
    );
    assert_eq!(env.file()["entries"][0]["text"], "Carries {size}");

    let forced = env.json(&["copy", "set", "E1", "--text", "Carries {bytes}", "--force"]);
    assert_eq!(forced["text"], "Carries {bytes}");
    assert_eq!(forced["status"], "approved");
}

#[test]
fn note_appends_and_rm_removes() {
    let env = Env::new();
    env.add("E1", "Save", "src/a.tsx");
    env.add("E2", "Cancel", "src/a.tsx");
    let noted = env.json(&["copy", "note", "E1", "ask legal", "--by", "em"]);
    assert_eq!(noted["notes"][0]["by"], "em");
    assert_eq!(noted["notes"][0]["text"], "ask legal");
    let removed = env.json(&["copy", "rm", "E1"]);
    assert_eq!(removed["removed"]["id"], "E1");
    assert_eq!(ids(&env.file()["entries"]), ["E2"]);
    assert!(env.fails(&["copy", "rm", "E1"]).contains("no entry E1"));
}
