mod common;

use common::Env;
use serde_json::json;

#[test]
fn decide_numbers_decisions_and_records_their_status() {
    let env = Env::new();
    env.run(&["add", "A", "a"]);
    let first = env.json(&["decide", "Use Postgres", "--by", "tom", "--task", "A"]);
    assert_eq!(first["id"], "D1");
    assert_eq!(first["status"], "ruled");
    assert_eq!(first["tasks"], json!(["A"]));
    let second = env.json(&["decide", "Ship behind a flag", "--by", "em", "--default"]);
    assert_eq!(second["id"], "D2");
    assert_eq!(second["status"], "live-default");

    let listed = env.json(&["decisions"]);
    assert_eq!(Env::ids(&listed), ["D1", "D2"]);
}

#[test]
fn decide_refuses_an_unknown_task() {
    let env = Env::new();
    assert!(
        env.fails(&["decide", "x", "--by", "em", "--task", "Z"])
            .contains("no task Z")
    );
    assert_eq!(env.file()["decisions"], json!([]));
}

#[test]
fn rule_turns_a_live_default_into_a_ruling_and_keeps_who_set_the_default() {
    let env = Env::new();
    env.run(&["decide", "Ship behind a flag", "--by", "em", "--default"]);
    let ruled = env.json(&["rule", "D1", "--by", "tom"]);
    assert_eq!(ruled["status"], "ruled");
    assert_eq!(ruled["by"], "em");
    assert_eq!(ruled["ruled_by"], "tom");
    assert!(ruled["ruled_at"].is_string());
    assert_eq!(env.file()["decisions"][0]["status"], "ruled");
}

#[test]
fn rule_refuses_a_decision_that_is_already_ruled_or_missing() {
    let env = Env::new();
    env.run(&["decide", "Use Postgres", "--by", "tom"]);
    assert!(
        env.fails(&["rule", "D1", "--by", "tom"])
            .contains("already a ruling")
    );
    assert!(
        env.fails(&["rule", "D9", "--by", "tom"])
            .contains("no decision D9")
    );
}
