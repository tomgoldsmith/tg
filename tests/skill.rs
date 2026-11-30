mod common;

use common::Env;

const FILES: [&str; 3] = ["SKILL.md", "prompts.md", "pr-pass.js"];

#[test]
fn install_writes_the_skill_as_it_is_in_the_repo() {
    let env = Env::empty();
    let skills = env.home.path().join("skills");
    let out = env.json(&["skill", "install", "--dir", skills.to_str().unwrap()]);
    let target = skills.join("tg-orchestrate");
    assert_eq!(out["dir"], target.to_str().unwrap());
    for file in FILES {
        let repo = std::fs::read(format!("skills/tg-orchestrate/{file}")).unwrap();
        assert_eq!(std::fs::read(target.join(file)).unwrap(), repo, "{file}");
    }
}

#[test]
fn install_defaults_to_the_claude_config_skills_directory() {
    let env = Env::empty();
    env.tg()
        .env("CLAUDE_CONFIG_DIR", env.home.path())
        .args(["skill", "install"])
        .assert()
        .success();
    assert!(
        env.home
            .path()
            .join("skills/tg-orchestrate/SKILL.md")
            .is_file()
    );
}

#[test]
fn install_refuses_to_replace_a_skill_without_force_and_replaces_a_symlink_with_it() {
    let env = Env::empty();
    let skills = env.home.path().join("skills");
    let elsewhere = env.home.path().join("elsewhere");
    std::fs::create_dir_all(&skills).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("keep.md"), "mine").unwrap();
    std::os::unix::fs::symlink(&elsewhere, skills.join("tg-orchestrate")).unwrap();
    let dir = skills.to_str().unwrap();

    let err = env.fails(&["skill", "install", "--dir", dir]);
    assert!(err.contains("already exists; pass --force"), "{err}");

    env.run(&["skill", "install", "--dir", dir, "--force"]);
    let target = skills.join("tg-orchestrate");
    assert!(!std::fs::symlink_metadata(&target).unwrap().is_symlink());
    assert!(target.join("SKILL.md").is_file());
    assert_eq!(
        std::fs::read_to_string(elsewhere.join("keep.md")).unwrap(),
        "mine"
    );
}
