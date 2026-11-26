mod common;

use common::Env;

#[test]
fn view_refuses_json_because_it_is_interactive() {
    let env = Env::new();
    let out = env.tg().args(["--json", "view"]).assert().failure();
    let err: serde_json::Value = serde_json::from_slice(&out.get_output().stderr).unwrap();
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .contains("'--json' cannot be used with 'tg view'")
    );
    assert!(out.get_output().stdout.is_empty());
}

#[test]
fn view_on_a_missing_book_fails_before_opening_the_terminal() {
    let env = Env::new();
    let err = env.fails(&["view", "--book", "nope"]);
    assert!(err.contains("no book nope"), "{err}");
    assert!(err.contains("tg copy init nope"), "{err}");
}
