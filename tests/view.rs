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
