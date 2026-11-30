#![allow(dead_code)]

use std::path::PathBuf;

use assert_cmd::Command;
use serde_json::Value;
use tempfile::TempDir;

/// A throwaway TG_HOME with one graph, `g`, selected through TG_GRAPH.
pub struct Env {
    pub home: TempDir,
}

impl Env {
    pub fn new() -> Self {
        let env = Env {
            home: tempfile::tempdir().expect("temp dir"),
        };
        env.tg().args(["init", "g"]).assert().success();
        env
    }

    pub fn empty() -> Self {
        Env {
            home: tempfile::tempdir().expect("temp dir"),
        }
    }

    pub fn tg(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tg"));
        cmd.env("TG_HOME", self.home.path()).env("TG_GRAPH", "g");
        cmd
    }

    pub fn run(&self, args: &[&str]) {
        self.tg().args(args).assert().success();
    }

    pub fn json(&self, args: &[&str]) -> Value {
        let out = self.tg().arg("--json").args(args).assert().success();
        serde_json::from_slice(&out.get_output().stdout).expect("stdout is JSON")
    }

    pub fn stdout(&self, args: &[&str]) -> String {
        let out = self.tg().args(args).assert().success();
        String::from_utf8(out.get_output().stdout.clone()).expect("utf-8 stdout")
    }

    pub fn fails(&self, args: &[&str]) -> String {
        let out = self.tg().args(args).assert().failure();
        String::from_utf8(out.get_output().stderr.clone()).expect("utf-8 stderr")
    }

    pub fn graph_file(&self) -> PathBuf {
        self.home.path().join("g.json")
    }

    pub fn file(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.graph_file()).expect("graph file"))
            .expect("graph file is JSON")
    }

    pub fn ids(value: &Value) -> Vec<String> {
        value
            .as_array()
            .expect("array")
            .iter()
            .map(|t| t["id"].as_str().expect("id").to_owned())
            .collect()
    }
}
