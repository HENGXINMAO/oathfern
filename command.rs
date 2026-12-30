use serde_json::{Value, json};
use std::process::{Command, Output};
fn cli(extra: &[&str], exit: i32) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_oathfern"))
        .args(["sample.jsonl", "rules.json"])
        .args(extra)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(exit));
    output
}
#[test]
fn every_line_has_a_record() {
    let d: Value = serde_json::from_slice(&cli(&[], 0).stdout).unwrap();
    assert_eq!(d["rows"].as_array().unwrap().len(), 15);
    assert_eq!(d["rules"][0], "Air gap");
}
#[test]
fn only_direct_user_evidence_passes() {
    for (line, rc) in [("5", 1), ("9", 0), ("13", 1), ("16", 1)] {
        let d: Value = serde_json::from_slice(&cli(&["--check", line], rc).stdout).unwrap();
        assert_eq!(d["pass"], json!(rc == 0));
    }
}
#[test]
fn bad_flags_and_unknown_lines() {
    for args in [
        &["--check", "0"][..],
        &["--check", "17"],
        &["--check", "bad"],
        &["--unknown"],
    ] {
        assert!(cli(args, 2).stdout.is_empty())
    }
}
#[test]
fn html_embeds_no_raw_session_or_needles() {
    let page = String::from_utf8(cli(&["--html"], 0).stdout).unwrap();
    for s in [
        "@@DATA@@",
        "offline only",
        "fr-CA",
        "preserve credits",
        "exhibition",
        "/sample",
    ] {
        assert!(!page.contains(s))
    }
    assert!(page.contains("oathfern/1"))
}
