mod common;

use common::Env;
use serde_json::json;

#[test]
fn objective_sets_and_replaces_the_graphs_objective() {
    let env = Env::new();
    let first = env.json(&["objective", "Customers can pay invoices by card"]);
    assert_eq!(first["objective"], "Customers can pay invoices by card");
    env.run(&["objective", "Customers can pay and refund by card"]);
    assert_eq!(
        env.file()["objective"],
        "Customers can pay and refund by card"
    );
}

#[test]
fn criteria_are_numbered_and_open_when_added() {
    let env = Env::new();
    let first = env.json(&[
        "criterion",
        "add",
        "Card payment works on staging",
        "--by",
        "em",
    ]);
    assert_eq!(first["id"], "C1");
    assert_eq!(first["status"], "open");
    assert_eq!(first["by"], "em");
    assert_eq!(first["closed_at"], json!(null));
    let second = env.json(&["criterion", "add", "Refunds reconcile"]);
    assert_eq!(second["id"], "C2");
    assert_eq!(second["by"], json!(null));
}

#[test]
fn met_records_who_signed_it_off_and_the_evidence() {
    let env = Env::new();
    env.run(&["criterion", "add", "Card payment works on staging"]);
    let met = env.json(&[
        "criterion",
        "met",
        "C1",
        "--by",
        "tom",
        "--evidence",
        "staging run 30 Nov",
    ]);
    assert_eq!(met["status"], "met");
    assert_eq!(met["closed_by"], "tom");
    assert_eq!(met["note"], "staging run 30 Nov");
    assert!(met["closed_at"].is_string());
    assert!(
        env.fails(&["criterion", "met", "C1", "--by", "tom"])
            .contains("C1 is already met")
    );
    assert!(
        env.fails(&["criterion", "met", "C9", "--by", "tom"])
            .contains("no criterion C9 in graph g")
    );
}

#[test]
fn a_dropped_criterion_keeps_its_id_and_must_be_reopened_before_it_is_met() {
    let env = Env::new();
    env.run(&["criterion", "add", "a"]);
    env.run(&["criterion", "add", "b"]);
    let dropped = env.json(&[
        "criterion",
        "drop",
        "C2",
        "--by",
        "tom",
        "--reason",
        "out of scope",
    ]);
    assert_eq!(dropped["status"], "dropped");
    assert_eq!(dropped["note"], "out of scope");
    assert!(
        env.fails(&["criterion", "met", "C2", "--by", "tom"])
            .contains("tg criterion reopen C2")
    );
    assert_eq!(env.json(&["criterion", "add", "c"])["id"], "C3");

    let reopened = env.json(&["criterion", "reopen", "C2"]);
    assert_eq!(reopened["status"], "open");
    assert_eq!(reopened["closed_by"], json!(null));
    assert_eq!(reopened["note"], json!(null));
    assert!(
        env.fails(&["criterion", "reopen", "C2"])
            .contains("C2 is already open")
    );
}

#[test]
fn a_graph_is_done_once_every_criterion_still_counting_is_met() {
    let env = Env::new();
    assert_eq!(env.json(&["status"])["done"], false);

    env.run(&["criterion", "add", "a"]);
    env.run(&["criterion", "add", "b"]);
    env.run(&["criterion", "met", "C1", "--by", "tom"]);
    let status = env.json(&["status"]);
    assert_eq!(status["done"], false);
    assert_eq!(status["open"], json!(["C2"]));

    env.run(&[
        "criterion",
        "drop",
        "C2",
        "--by",
        "tom",
        "--reason",
        "not needed",
    ]);
    let status = env.json(&["status"]);
    assert_eq!(status["done"], true);
    assert_eq!(status["open"], json!([]));
}

#[test]
fn a_graph_whose_criteria_are_all_dropped_is_not_done() {
    let env = Env::new();
    env.run(&["criterion", "add", "a"]);
    env.run(&["criterion", "drop", "C1", "--by", "tom", "--reason", "x"]);
    assert_eq!(env.json(&["status"])["done"], false);
}

#[test]
fn unfinished_tasks_do_not_stop_a_graph_being_done_but_status_counts_them() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    env.run(&["add", "B", "b"]);
    env.run(&["set", "B", "--state", "done"]);
    env.run(&["criterion", "add", "Works"]);
    env.run(&["criterion", "met", "C1", "--by", "tom"]);
    let status = env.json(&["status"]);
    assert_eq!(status["done"], true);
    assert_eq!(status["tasks"]["todo"], 1);
    assert_eq!(status["tasks"]["done"], 1);
    assert_eq!(status["tasks"]["unfinished"], 1);
}

#[test]
fn status_says_what_is_left_for_people() {
    let env = Env::new();
    let out = |env: &Env| env.stdout(&["status"]);
    assert_eq!(
        out(&env),
        "g: no objective; set one with `tg objective <text>`\n\
         not done: no criteria to meet; add one with `tg criterion add <text>`\n"
    );

    env.run(&["objective", "Customers can pay invoices by card"]);
    env.run(&["add", "A", "a"]);
    env.run(&["criterion", "add", "Card payment works on staging"]);
    env.run(&["criterion", "add", "Refunds reconcile"]);
    env.run(&[
        "criterion",
        "met",
        "C1",
        "--by",
        "tom",
        "--evidence",
        "staging run",
    ]);
    assert_eq!(
        out(&env),
        "g: Customers can pay invoices by card\n\
         \x20 ID  STATUS  CRITERION                      SIGNED OFF\n\
         \x20 C1  met     Card payment works on staging  tom: staging run\n\
         \x20 C2  open    Refunds reconcile\n\
         not done: 1 of 2 criteria open; 1 task unfinished\n"
    );

    env.run(&["criterion", "met", "C2", "--by", "tom"]);
    assert!(out(&env).ends_with("done: every criterion is met; 1 task unfinished\n"));
}

#[test]
fn a_graph_with_an_objective_is_saved_as_version_3_and_one_without_keeps_its_bytes() {
    let env = Env::new();
    let before = std::fs::read(env.graph_file()).unwrap();
    env.run(&["status"]);
    assert_eq!(std::fs::read(env.graph_file()).unwrap(), before);
    assert_eq!(env.file()["version"], 1);
    assert!(env.file().get("objective").is_none());
    assert!(env.file().get("criteria").is_none());

    env.run(&["criterion", "add", "a"]);
    assert_eq!(env.file()["version"], 3);
    env.run(&["prefix", "roll"]);
    assert_eq!(env.file()["version"], 3);
}

#[test]
fn init_prints_an_empty_objective_and_criteria() {
    let env = Env::empty();
    let graph = env.json(&["init", "g"]);
    assert_eq!(graph["objective"], json!(null));
    assert_eq!(graph["criteria"], json!([]));
}

#[test]
fn objective_prints_the_status_and_says_what_it_set() {
    let env = Env::new();
    assert_eq!(
        env.stdout(&["objective", "Pay by card"]),
        "set the objective of graph g\n"
    );
    let status = env.json(&["objective", "Pay by card"]);
    assert_eq!(status["done"], false);
    assert_eq!(status["name"], "g");
}

#[test]
fn reopening_a_met_criterion_clears_its_evidence() {
    let env = Env::new();
    env.run(&["criterion", "add", "a"]);
    env.run(&["criterion", "met", "C1", "--by", "tom", "--evidence", "e"]);
    let reopened = env.json(&["criterion", "reopen", "C1"]);
    assert_eq!(reopened["status"], "open");
    assert_eq!(reopened["note"], json!(null));
}

#[test]
fn dropping_a_met_criterion_replaces_its_evidence_with_the_reason() {
    let env = Env::new();
    env.run(&["criterion", "add", "a"]);
    env.run(&["criterion", "met", "C1", "--by", "tom", "--evidence", "e"]);
    let dropped = env.json(&["criterion", "drop", "C1", "--by", "em", "--reason", "moot"]);
    assert_eq!(dropped["closed_by"], "em");
    assert_eq!(dropped["note"], "moot");
    assert!(
        env.fails(&["criterion", "drop", "C1", "--by", "em", "--reason", "x"])
            .contains("C1 is already dropped")
    );
}

#[test]
fn status_counts_no_unfinished_tasks_once_every_task_is_finished() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    env.run(&["set", "A", "--state", "done"]);
    env.run(&["criterion", "add", "Works"]);
    assert!(
        env.stdout(&["status"])
            .ends_with("not done: 1 of 1 criteria open\n")
    );
}
