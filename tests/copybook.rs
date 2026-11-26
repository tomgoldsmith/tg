use std::path::{Path, PathBuf};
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

    /// The repo's path as `init` stores it: canonical.
    fn root(&self) -> PathBuf {
        self.repo.path().canonicalize().expect("repo path")
    }

    fn tg(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tg"));
        cmd.env("TG_HOME", self.home.path())
            .env("TG_BOOK", "web")
            .env_remove("TG_GRAPH")
            .env_remove("TG_COPY_ROOT");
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

    fn write(&self, file: &str, content: &str) {
        let path = self.repo.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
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

fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdout(Stdio::null())
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

#[test]
fn init_stores_the_canonical_root_and_refuses_an_existing_book() {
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

fn approve(env: &Env, id: &str, text: &str) {
    env.run(&["copy", "propose", id, text, "--by", "writer", "--force"]);
    env.run(&["copy", "approve", id, "--by", "tom"]);
}

fn check_of(env: &Env, id: &str) -> Value {
    let all = env.json(&["copy", "check", id]);
    assert_eq!(all[0]["id"], id);
    all[0]["check"].clone()
}

#[test]
fn check_reports_found_multiple_and_missing_with_a_git_grep_candidate() {
    let env = Env::new();
    git(env.repo.path(), &["init", "-q"]);
    env.write(
        "src/a.tsx",
        "<Button>Save</Button>\n<p>{t('Carry ' + size + ' now')}</p>\n<Button>Save</Button>\n",
    );
    env.write("src/b.tsx", "export const x = 1\n");
    env.write(
        "src/moved.tsx",
        "\n\nconst m = `Your case moved to ${stage} today`\n",
    );
    git(env.repo.path(), &["add", "-A"]);
    env.add("SAVE", "Save", "src/a.tsx");
    env.add("CARRY", "Carry {size} now", "src/a.tsx");
    env.add("MOVED", "Your case moved to {stage} today", "src/b.tsx");
    env.add("GONE", "Not anywhere", "src/b.tsx");

    let found = check_of(&env, "CARRY");
    assert_eq!(found["result"], "found");
    assert_eq!(found["count"], 1);
    assert_eq!(found["lines"], json!([2]));

    let multiple = check_of(&env, "SAVE");
    assert_eq!(multiple["result"], "multiple");
    assert_eq!(multiple["count"], 2);
    assert_eq!(multiple["lines"], json!([1, 3]));

    let missing = check_of(&env, "MOVED");
    assert_eq!(missing["result"], "missing");
    assert_eq!(missing["count"], 0);
    assert_eq!(
        missing["candidates"],
        json!([{ "file": "src/moved.tsx", "line": 3 }])
    );
    assert_eq!(check_of(&env, "GONE")["candidates"], json!([]));

    let human = env
        .tg()
        .args(["copy", "check"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let human = String::from_utf8(human).unwrap();
    assert!(human.contains("found (line 2)"), "{human}");
    assert!(human.contains("multiple(2): lines 1, 3"), "{human}");
    assert!(
        human.contains("missing; candidates src/moved.tsx:3"),
        "{human}"
    );

    env.run(&["copy", "set", "MOVED", "--file", "src/moved.tsx"]);
    assert_eq!(check_of(&env, "MOVED")["result"], "found");
}

#[test]
fn check_outside_a_git_repo_says_why_no_search_ran() {
    let env = Env::new();
    env.add("E1", "Save", "src/a.tsx");
    let check = check_of(&env, "E1");
    assert_eq!(check["result"], "missing");
    assert_eq!(check["candidates"], json!(null));
    let error = check["error"].as_str().unwrap();
    assert!(error.contains("cannot read src/a.tsx"), "{error}");
    assert!(error.contains("no repo search"), "{error}");
}

#[test]
fn check_skips_applied_entries_unless_named() {
    let env = Env::new();
    env.write("a.tsx", "Save changes\n");
    env.add("E1", "Save", "a.tsx");
    env.add("E2", "Cancel", "a.tsx");
    approve(&env, "E1", "Save changes");
    env.run(&["copy", "applied", "E1", "--sha", "abc1234"]);
    assert_eq!(ids(&env.json(&["copy", "check"])), ["E2"]);
    assert_eq!(check_of(&env, "E1")["result"], "found");
    assert!(env.fails(&["copy", "check", "E9"]).contains("no entry E9"));
}

#[test]
fn pending_lists_approved_entries_with_new_text_and_check() {
    let env = Env::new();
    env.write("src/a.tsx", "<Button>Save</Button>\n");
    env.add("E1", "Save", "src/a.tsx");
    env.add("E2", "Cancel", "src/a.tsx");
    env.add("E3", "Close", "src/a.tsx");
    approve(&env, "E1", "Save changes");
    env.run(&["copy", "propose", "E2", "Discard", "--by", "writer"]);
    env.run(&["copy", "keep", "E3", "--by", "tom"]);

    let pending = env.json(&["copy", "pending"]);
    assert_eq!(ids(&pending), ["E1"]);
    assert_eq!(pending[0]["file"], "src/a.tsx");
    assert_eq!(pending[0]["text"], "Save");
    assert_eq!(pending[0]["new_text"], "Save changes");
    assert_eq!(pending[0]["check"]["result"], "found");
    assert_eq!(pending[0]["check"]["lines"], json!([1]));
}

#[test]
fn applied_refuses_until_the_new_text_is_in_the_file_then_updates_text() {
    let env = Env::new();
    env.write("src/a.tsx", "<Button>Save</Button>\n");
    env.add("E1", "Save", "src/a.tsx");
    let err = env.fails(&["copy", "applied", "E1", "--sha", "abc1234"]);
    assert!(err.contains("E1 is draft, not approved"), "{err}");

    approve(&env, "E1", "Save changes");
    let err = env.fails(&["copy", "applied", "E1", "--sha", "abc1234"]);
    assert!(err.contains("the new text is not in src/a.tsx"), "{err}");
    assert!(
        err.contains("the old text is still in src/a.tsx (line 1)"),
        "{err}"
    );
    assert_eq!(env.file()["entries"][0]["status"], "approved");
    assert_eq!(env.file()["entries"][0]["text"], "Save");

    env.write(
        "src/a.tsx",
        "<Button>Save changes</Button>\n<Button>Save</Button>\n",
    );
    let err = env.fails(&["copy", "applied", "E1", "--sha", "abc1234"]);
    assert!(!err.contains("the new text"), "{err}");
    assert!(
        err.contains("the old text is still in src/a.tsx (line 2)"),
        "{err}"
    );

    env.write("src/a.tsx", "<Button>Save changes</Button>\n");
    let applied = env.json(&["copy", "applied", "E1", "--sha", "abc1234"]);
    assert_eq!(applied["status"], "applied");
    assert_eq!(applied["text"], "Save changes");
    assert_eq!(applied["applied_sha"], "abc1234");
    assert!(applied["applied_at"].is_string());
    assert_eq!(applied["approved"], 1);
    assert_eq!(env.json(&["copy", "pending"]), json!([]));
}

#[test]
fn applied_counts_placeholders_as_wildcards_and_force_overrides() {
    let env = Env::new();
    env.write("a.ts", "t(`Carry ${size} now`)\n");
    env.add("E1", "Carry {size} now", "a.ts");
    approve(&env, "E1", "This email carries {size}");
    let err = env.fails(&["copy", "applied", "E1", "--sha", "f00"]);
    assert!(err.contains("the new text is not in a.ts"), "{err}");

    env.write("a.ts", "t(`This email carries ${formatBytes(size)}`)\n");
    let applied = env.json(&["copy", "applied", "E1", "--sha", "f00"]);
    assert_eq!(applied["text"], "This email carries {size}");

    env.write("b.ts", "nothing here\n");
    env.add("E2", "Close", "b.ts");
    approve(&env, "E2", "Close window");
    let forced = env.json(&["copy", "applied", "E2", "--sha", "f00", "--force"]);
    assert_eq!(forced["status"], "applied");
    assert_eq!(forced["text"], "Close window");
}

#[test]
fn applied_refuses_old_text_that_only_overlaps_the_new_text() {
    let env = Env::new();
    env.write("a.tsx", "<Button>Save your changes</Button>\n");
    env.add("E1", "Save your changes", "a.tsx");
    approve(&env, "E1", "Save");
    let err = env.fails(&["copy", "applied", "E1", "--sha", "abc1234"]);
    assert!(
        err.contains("the old text is still in a.tsx (line 1)"),
        "{err}"
    );
    assert_eq!(env.file()["entries"][0]["status"], "approved");

    env.write("a.tsx", "<Button>Save</Button>\n");
    assert_eq!(
        env.json(&["copy", "applied", "E1", "--sha", "abc1234"])["status"],
        "applied"
    );
}

#[test]
fn applied_ignores_old_text_contained_in_the_new_text() {
    let env = Env::new();
    env.write("a.tsx", "<Button>Save changes</Button>\n");
    env.add("E1", "Save", "a.tsx");
    approve(&env, "E1", "Save changes");
    assert_eq!(
        env.json(&["copy", "applied", "E1", "--sha", "abc1234"])["status"],
        "applied"
    );
}

#[test]
fn approve_rechecks_placeholders_against_the_current_text() {
    let env = Env::new();
    env.add("E1", "Carry {size}", "src/a.tsx");
    propose(&env, "E1", "This email carries {size}");
    env.run(&["copy", "set", "E1", "--text", "Carry {bytes}"]);
    assert_eq!(env.file()["entries"][0]["status"], "proposed");

    let err = env.fails(&["copy", "approve", "E1", "--by", "tom"]);
    assert!(
        err.contains("proposal 1's placeholders differ from the current text's: missing {bytes}; extra {size}"),
        "{err}"
    );
    assert!(err.contains("--force"), "{err}");
    assert_eq!(env.file()["entries"][0]["status"], "proposed");
    assert_eq!(env.file()["entries"][0]["approved"], json!(null));

    let forced = env.json(&["copy", "approve", "E1", "--by", "tom", "--force"]);
    assert_eq!(forced["status"], "approved");
    assert_eq!(forced["approved"], 1);
}

#[test]
fn check_finds_text_a_formatter_wrapped_and_text_in_a_crlf_file() {
    let env = Env::new();
    git(env.repo.path(), &["init", "-q"]);
    env.write(
        "src/a.tsx",
        "<p>\n  <Trans>\n    Save your\n    changes before you go\n  </Trans>\n</p>\n",
    );
    env.write(
        "src/b.tsx",
        "a\r\nb\r\nconst m = `Carry ${size}\r\n  now`\r\n",
    );
    env.write("src/c.tsx", "export const x = 1\n");
    git(env.repo.path(), &["add", "-A"]);
    env.add("WRAP", "Save your changes before you go", "src/a.tsx");
    env.add("CRLF", "Carry {size} now", "src/b.tsx");
    env.add("ELSEWHERE", "Save your changes before you go", "src/c.tsx");

    let wrapped = check_of(&env, "WRAP");
    assert_eq!(wrapped["result"], "found");
    assert_eq!(wrapped["lines"], json!([3]));
    let crlf = check_of(&env, "CRLF");
    assert_eq!(crlf["result"], "found");
    assert_eq!(crlf["lines"], json!([3]));
    assert_eq!(
        check_of(&env, "ELSEWHERE")["candidates"],
        json!([{ "file": "src/a.tsx", "line": 3 }])
    );
}

#[test]
fn the_repo_search_ignores_git_config_that_changes_its_output() {
    let env = Env::new();
    git(env.repo.path(), &["init", "-q"]);
    for (key, value) in [
        ("grep.fullName", "true"),
        ("color.grep", "always"),
        ("color.ui", "always"),
    ] {
        git(env.repo.path(), &["config", key, value]);
    }
    std::fs::create_dir_all(env.repo.path().join("web/src")).unwrap();
    std::fs::write(env.repo.path().join("web/src/moved.tsx"), "Save it\n").unwrap();
    std::fs::write(env.repo.path().join("web/src/a.tsx"), "x\n").unwrap();
    git(env.repo.path(), &["add", "-A"]);
    let web = env.repo.path().join("web");
    env.run(&["copy", "init", "sub", "--root", web.to_str().unwrap()]);
    env.run(&[
        "copy",
        "--book",
        "sub",
        "add",
        "E1",
        "Save it",
        "--file",
        "src/a.tsx",
        "--kind",
        "button",
        "--audience",
        "customer",
    ]);
    let all = env.json(&["copy", "--book", "sub", "check", "E1"]);
    assert_eq!(
        all[0]["check"]["candidates"],
        json!([{ "file": "src/moved.tsx", "line": 1 }])
    );
}

fn commit_all(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            message,
        ],
    );
}

#[test]
fn check_pending_and_applied_read_the_worktree_they_run_in() {
    let env = Env::new();
    let main = env.root();
    git(&main, &["init", "-q"]);
    env.write("web/src/a.tsx", "<Button>Save</Button>\n");
    env.write("other.txt", "x\n");
    commit_all(&main, "start");
    let main_web = main.join("web");
    env.run(&["copy", "init", "sub", "--root", main_web.to_str().unwrap()]);
    let sub = |dir: &Path| {
        let mut cmd = env.tg();
        cmd.env("TG_BOOK", "sub").current_dir(dir);
        cmd
    };
    for args in [
        &[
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
        ][..],
        &["copy", "propose", "E1", "Store", "--by", "writer"],
        &["copy", "approve", "E1", "--by", "tom"],
    ] {
        sub(&main).args(args).assert().success();
    }

    let holder = tempfile::tempdir().unwrap();
    let wt = holder.path().join("wt");
    git(
        &main,
        &["worktree", "add", "-q", "-b", "copy", wt.to_str().unwrap()],
    );
    std::fs::write(wt.join("web/src/a.tsx"), "<Button>Store</Button>\n").unwrap();
    commit_all(&wt, "apply copy");
    let wt_web = wt.join("web").canonicalize().unwrap();
    let json_in = |dir: &Path, args: &[&str]| -> Value {
        let out = sub(dir).arg("--json").args(args).assert().success();
        serde_json::from_slice(&out.get_output().stdout).unwrap()
    };

    let from_main = json_in(&main, &["copy", "pending"]);
    assert_eq!(from_main[0]["check"]["result"], "found");
    assert_eq!(from_main[0]["root"], main_web.to_str().unwrap());

    let from_wt = json_in(&wt.join("web/src"), &["copy", "check", "E1"]);
    assert_eq!(from_wt[0]["check"]["result"], "missing");
    assert_eq!(from_wt[0]["root"], wt_web.to_str().unwrap());

    let refused = sub(&main)
        .args(["copy", "applied", "E1", "--sha", "abc1234"])
        .assert()
        .failure();
    let err = String::from_utf8_lossy(&refused.get_output().stderr).into_owned();
    assert!(err.contains("the new text is not in src/a.tsx"), "{err}");
    assert!(
        err.contains(&format!("root {}", main_web.display())),
        "{err}"
    );

    let overridden = sub(&main)
        .env("TG_COPY_ROOT", &wt_web)
        .args(["--json", "copy", "check", "E1"])
        .assert()
        .success();
    let overridden: Value = serde_json::from_slice(&overridden.get_output().stdout).unwrap();
    assert_eq!(overridden[0]["root"], wt_web.to_str().unwrap());
    assert_eq!(overridden[0]["check"]["result"], "missing");

    let applied = json_in(&wt, &["copy", "applied", "E1", "--sha", "abc1234"]);
    assert_eq!(applied["status"], "applied");
    assert_eq!(applied["root"], wt_web.to_str().unwrap());
}

#[test]
fn pending_in_a_worktree_checks_the_old_and_new_text_under_a_top_level_root() {
    let env = Env::new();
    let main = env.root();
    git(&main, &["init", "-q"]);
    env.write("src/a.tsx", "<Button>Save</Button>\n<p>Upload a file</p>\n");
    commit_all(&main, "start");
    env.add("SAVE", "Save", "src/a.tsx");
    env.add("UPLOAD", "Upload a file", "src/a.tsx");
    approve(&env, "SAVE", "Store");
    approve(&env, "UPLOAD", "Add a document");

    let holder = tempfile::tempdir().unwrap();
    let wt = holder.path().join("wt");
    git(
        &main,
        &["worktree", "add", "-q", "-b", "copy", wt.to_str().unwrap()],
    );
    std::fs::write(
        wt.join("src/a.tsx"),
        "<Button>Save</Button>\n<p>Add a document</p>\n",
    )
    .unwrap();
    commit_all(&wt, "apply UPLOAD");
    let wt_root = wt.canonicalize().unwrap();
    let in_wt = || {
        let mut cmd = env.tg();
        cmd.current_dir(&wt);
        cmd
    };

    let out = in_wt()
        .args(["--json", "copy", "pending"])
        .assert()
        .success();
    let pending: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(ids(&pending), ["SAVE", "UPLOAD"]);
    assert_eq!(pending[0]["root"], wt_root.to_str().unwrap());
    assert_eq!(pending[0]["check"]["result"], "found");
    assert_eq!(pending[0]["new_check"]["result"], "missing");
    assert_eq!(pending[1]["check"]["result"], "missing");
    assert_eq!(pending[1]["new_check"]["result"], "found");
    assert_eq!(pending[1]["new_check"]["lines"], json!([2]));

    let out = in_wt().args(["copy", "pending"]).assert().success();
    assert_eq!(
        String::from_utf8_lossy(&out.get_output().stdout),
        format!(
            "root {}\n\n\
             SAVE  src/a.tsx  found (line 1)\n  \
             new: missing; not elsewhere in the repo\n  \
             text  Save\n  \
             new   Store\n\n\
             UPLOAD  src/a.tsx  missing; not elsewhere in the repo\n  \
             new: found (line 2)\n  \
             text  Upload a file\n  \
             new   Add a document\n",
            wt_root.display()
        )
    );
}

#[test]
fn applied_accepts_new_words_before_a_leading_placeholder() {
    let env = Env::new();
    env.write("src/a.tsx", "  t(`Removed ${n} files`)\n");
    env.add("E1", "{n} files", "src/a.tsx");
    approve(&env, "E1", "Removed {n} files");
    let applied = env.json(&["copy", "applied", "E1", "--sha", "abc1234"]);
    assert_eq!(applied["status"], "applied");
    assert_eq!(applied["text"], "Removed {n} files");
}

#[test]
fn a_text_captured_with_its_indentation_is_found_on_its_own_line() {
    let env = Env::new();
    env.write("src/a.tsx", "<div>\n    Upload a file\n</div>\n");
    env.add("E1", "    Upload a file", "src/a.tsx");
    assert_eq!(check_of(&env, "E1")["lines"], json!([2]));
    env.write("src/a.tsx", "<p>Upload a file</p>\n");
    assert_eq!(check_of(&env, "E1")["result"], "found");
}

#[test]
fn the_repo_search_never_falls_back_to_searching_outside_git() {
    let env = Env::new();
    let config = env.home.path().join("gitconfig");
    std::fs::write(&config, "[grep]\n\tfallbackToNoIndex = true\n").unwrap();
    env.add("E1", "Save", "src/a.tsx");
    let out = env
        .tg()
        .env("GIT_CONFIG_GLOBAL", &config)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["--json", "copy", "check", "E1"])
        .assert()
        .success();
    let checked: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let check = &checked[0]["check"];
    assert_eq!(check["candidates"], json!(null));
    let error = check["error"].as_str().unwrap();
    assert!(error.contains("no repo search"), "{error}");
    assert!(error.contains("not a git repository"), "{error}");
}

#[test]
fn a_worktree_without_the_book_roots_directory_says_the_main_checkout_is_read() {
    let env = Env::new();
    let main = env.root();
    git(&main, &["init", "-q"]);
    env.write("web/src/a.tsx", "<Button>Save</Button>\n");
    env.write("other.txt", "x\n");
    commit_all(&main, "start");
    let main_web = main.join("web");
    env.run(&["copy", "init", "sub", "--root", main_web.to_str().unwrap()]);
    env.tg()
        .env("TG_BOOK", "sub")
        .args(["copy", "add", "E1", "Save", "--file", "src/a.tsx"])
        .args(["--kind", "button", "--audience", "customer"])
        .assert()
        .success();
    let holder = tempfile::tempdir().unwrap();
    let wt = holder.path().join("wt");
    git(
        &main,
        &["worktree", "add", "-q", "-b", "copy", wt.to_str().unwrap()],
    );
    std::fs::remove_dir_all(wt.join("web")).unwrap();
    let in_wt = || {
        let mut cmd = env.tg();
        cmd.env("TG_BOOK", "sub").current_dir(&wt);
        cmd
    };

    let out = in_wt().args(["--json", "copy", "check"]).assert().success();
    let checked: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(checked[0]["root"], main_web.to_str().unwrap());
    assert_eq!(checked[0]["root_note"], "this worktree has no web");
    assert_eq!(checked[0]["check"]["result"], "found");

    let out = in_wt().args(["copy", "check"]).assert().success();
    let human = String::from_utf8_lossy(&out.get_output().stdout).into_owned();
    assert_eq!(
        human.lines().next().unwrap(),
        format!("root {} (this worktree has no web)", main_web.display())
    );

    let from_main = env
        .tg()
        .env("TG_BOOK", "sub")
        .current_dir(&main)
        .args(["--json", "copy", "check"])
        .assert()
        .success();
    let from_main: Value = serde_json::from_slice(&from_main.get_output().stdout).unwrap();
    assert_eq!(from_main[0]["root_note"], json!(null));
}

#[test]
fn root_flag_overrides_and_must_be_a_directory() {
    let env = Env::new();
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::write(elsewhere.path().join("a.tsx"), "Save\n").unwrap();
    env.add("E1", "Save", "a.tsx");
    let given = elsewhere.path().to_str().unwrap();
    let checked = env.json(&["copy", "check", "E1", "--root", given]);
    assert_eq!(checked[0]["check"]["result"], "found");
    assert_eq!(checked[0]["root"], given);
    let missing = elsewhere.path().join("nope");
    let err = env.fails(&["copy", "check", "--root", missing.to_str().unwrap()]);
    assert!(err.contains("is not a directory"), "{err}");
}

#[test]
fn init_stores_a_relative_root_resolved() {
    let env = Env::new();
    env.write("sub/keep", "");
    env.write("x/keep", "");
    let x = env.root().join("x");
    let link = env.root().join("link-to-x");
    std::os::unix::fs::symlink(&x, &link).unwrap();
    env.tg()
        .current_dir(env.repo.path().join("sub"))
        .args(["copy", "init", "rel", "--root", "../x"])
        .assert()
        .success();
    env.run(&["copy", "init", "linked", "--root", link.to_str().unwrap()]);
    for book in ["rel", "linked"] {
        let stored: Value = serde_json::from_slice(
            &std::fs::read(env.home.path().join(format!("{book}.copy.json"))).unwrap(),
        )
        .unwrap();
        assert_eq!(stored["root"], x.to_str().unwrap(), "{book}");
    }
}

#[test]
fn a_file_a_symlink_takes_outside_the_root_is_refused() {
    let env = Env::new();
    let outside = env.home.path().join("secret.tsx");
    std::fs::write(&outside, "Save\n").unwrap();
    std::fs::create_dir_all(env.root().join("src")).unwrap();
    std::os::unix::fs::symlink(&outside, env.root().join("src/link.tsx")).unwrap();
    env.add("E1", "Save", "src/link.tsx");

    let check = check_of(&env, "E1");
    assert_eq!(check["result"], "missing");
    let error = check["error"].as_str().unwrap();
    assert!(
        error.contains("cannot read src/link.tsx: a symlink takes it outside the root"),
        "{error}"
    );

    approve(&env, "E1", "Save changes");
    std::fs::write(&outside, "Save changes\n").unwrap();
    let err = env.fails(&["copy", "applied", "E1", "--sha", "abc1234"]);
    assert!(err.contains("a symlink takes it outside the root"), "{err}");

    env.write("src/inner.tsx", "Save changes\n");
    std::os::unix::fs::symlink(
        env.root().join("src/inner.tsx"),
        env.root().join("src/inner-link.tsx"),
    )
    .unwrap();
    env.run(&[
        "copy",
        "set",
        "E1",
        "--file",
        "src/inner-link.tsx",
        "--force",
    ]);
    let applied = env.json(&["copy", "applied", "E1", "--sha", "abc1234"]);
    assert_eq!(applied["status"], "applied");
}

#[test]
fn the_repo_search_handles_text_that_starts_with_a_dash() {
    let env = Env::new();
    git(env.repo.path(), &["init", "-q"]);
    env.write("src/a.tsx", "x\n");
    env.write("src/b.tsx", "help(`--overwrite it`)\n");
    git(env.repo.path(), &["add", "-A"]);
    env.run(&[
        "copy",
        "add",
        "E1",
        "--file",
        "src/a.tsx",
        "--kind",
        "button",
        "--audience",
        "customer",
        "--",
        "--overwrite it",
    ]);
    let check = check_of(&env, "E1");
    assert_eq!(check["error"], json!(null), "{check}");
    assert_eq!(
        check["candidates"],
        json!([{ "file": "src/b.tsx", "line": 1 }])
    );
}

#[test]
fn the_repo_search_finds_an_untracked_file() {
    let env = Env::new();
    git(env.repo.path(), &["init", "-q"]);
    env.write("src/a.tsx", "x\n");
    git(env.repo.path(), &["add", "-A"]);
    env.write("src/new.tsx", "\n<Button>Save draft</Button>\n");
    env.add("E1", "Save draft", "src/a.tsx");
    assert_eq!(
        check_of(&env, "E1")["candidates"],
        json!([{ "file": "src/new.tsx", "line": 2 }])
    );
}

#[test]
fn applied_refuses_new_text_that_is_in_the_file_more_than_once() {
    let env = Env::new();
    env.write(
        "a.tsx",
        "<Button>Store</Button>\n\n<Button>Store</Button>\n",
    );
    env.add("E1", "Save", "a.tsx");
    approve(&env, "E1", "Store");
    let err = env.fails(&["copy", "applied", "E1", "--sha", "abc1234"]);
    assert!(
        err.contains("the new text is in a.tsx 2 times (lines 1, 3)"),
        "{err}"
    );
    assert!(!err.contains("the old text"), "{err}");
    assert_eq!(env.file()["entries"][0]["status"], "approved");
}
