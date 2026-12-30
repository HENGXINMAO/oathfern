use super::*;
const SAMPLE: &str = include_str!("sample.jsonl");
const R: &str = include_str!("rules.json");
fn run(entries: Vec<Value>) -> Result<Value, String> {
    let mut s = String::from("{\"type\":\"session\",\"version\":3}\n");
    for e in entries {
        s.push_str(&e.to_string());
        s.push('\n')
    }
    replay(&s, R)
}
fn user(i: usize, parent: Option<usize>, text: Value) -> Value {
    json!({"id":i.to_string(),"type":"message","parentId":parent.map(|n|n.to_string()),"message":{"role":"user","content":text}})
}
fn edit(id: &str, p: &str, target: &str, content: Value) -> Value {
    json!({"id":id,"parentId":p,"type":"context_edit","targetId":target,"replacement":if content.is_null(){Value::Null}else{json!({"content":content})}})
}
#[test]
fn sample_moves_to_summary_before_returning() {
    let d = replay(SAMPLE, R).unwrap();
    let r = &d["rows"];
    assert_eq!(
        r[3]["hits"],
        json!([
            ["compact", 5, 5],
            ["missing", 0, 0],
            ["user", 3, 3],
            ["user", 3, 3]
        ])
    );
    assert_eq!(r[4]["hits"][3], json!(["user", 3, 6]));
    assert_eq!(r[5]["hits"][1], json!(["custom", 7, 7]));
    assert_eq!(r[7]["hits"][0], json!(["user", 8, 8]));
    assert_eq!(r[9]["hits"][0], json!(["user", 2, 2]));
    assert_eq!(r[11]["hits"][3], json!(["compact", 13, 13]));
    assert_eq!(r[14]["hits"][1][0], "missing");
}
#[test]
fn only_individual_text_blocks_count() {
    let d=run(vec![user(1,None,json!([{"type":"text","text":"Offline only preserve "},{"type":"text","text":"credits under 2 MB"},{"type":"image","data":"fr-CA"}]))]).unwrap();
    assert_eq!(
        d["rows"][0]["hits"],
        json!([
            ["missing", 0, 0],
            ["missing", 0, 0],
            ["user", 2, 2],
            ["missing", 0, 0]
        ])
    );
}
#[test]
fn echo_is_not_a_request() {
    for role in ["toolResult", "system", "assistant", "bashExecution"] {
        let mut e = user(1, None, json!("offline only"));
        e["message"]["role"] = json!(role);
        assert_eq!(run(vec![e]).unwrap()["rows"][0]["hits"][0][0], "missing")
    }
}
#[test]
fn branch_summary_is_a_witness_even_without_its_original_source() {
    let d=run(vec![user(1,None,json!("offline only")),json!({"id":"2","parentId":null,"type":"branch_summary","fromId":"1","summary":"offline only"})]).unwrap();
    assert_eq!(d["rows"][1]["hits"][0], json!(["branch", 3, 3]));
}
#[test]
fn newest_surviving_user_wins_and_undo_restores_it() {
    let d = run(vec![
        user(1, None, json!("offline only")),
        user(2, Some(1), json!("offline only")),
        edit("3", "2", "2", Value::Null),
        edit("4", "3", "2", json!("offline only")),
        edit("5", "2", "1", Value::Null),
    ])
    .unwrap();
    let r = &d["rows"];
    assert_eq!(r[2]["hits"][0], json!(["user", 2, 2]));
    assert_eq!(r[3]["hits"][0], json!(["user", 3, 5]));
    assert_eq!(r[4]["hits"][0], json!(["user", 3, 3]));
}
#[test]
fn old_compactions_do_not_survive_as_evidence() {
    let d=run(vec![user(1,None,json!("fr-CA")),json!({"type":"compaction","id":"2","parentId":"1","firstKeptEntryId":"1","summary":"offline only"}),json!({"type":"compaction","id":"3","parentId":"2","firstKeptEntryId":"1","summary":"other"})]).unwrap();
    assert_eq!(d["rows"][2]["hits"][0][0], "missing");
    assert_eq!(d["rows"][2]["hits"][3][1], 2);
}
#[test]
fn rejects_cross_path_access() {
    let entries = vec![user(1, None, json!("a")), user(2, None, json!("b"))];
    for invalid in [
        edit("3", "2", "1", Value::Null),
        json!({"type":"compaction","id":"3","parentId":"2","firstKeptEntryId":"1","summary":"note"}),
    ] {
        let mut test = entries.clone();
        test.push(invalid);
        assert!(run(test).unwrap_err().contains("outside branch"))
    }
}
#[test]
fn reports_bad_records_and_links() {
    let e = user(1, None, json!("ok"));
    assert!(run(vec![e.clone(), e]).unwrap_err().contains("duplicate"));
    assert!(run(vec![user(1, Some(1), json!("ok"))]).is_err());
    assert!(run(vec![user(1, None, json!(true))]).is_err());
    assert!(run(vec![user(1,None,json!("ok")),json!({"type":"context_edit","id":"2","parentId":"1","targetId":"1","replacement":"bad"})]).is_err());
    assert!(replay(&SAMPLE.replace("\"version\":3", "\"version\":2"), R).is_err());
    assert!(replay(&format!("{SAMPLE}\ninvalid"), R).is_err());
    assert!(replay("", R).is_err());
}
#[test]
fn rules_have_safe_distinct_public_aliases() {
    for s in [
        json!([]),
        json!([{"name":"<script>","phrase":"a"}]),
        json!([{"name":"A","phrase":" "}]),
        json!([{"name":"A","phrase":"a"},{"name":"a","phrase":"b"}]),
    ] {
        assert!(replay(SAMPLE, &s.to_string()).is_err())
    }
}
#[test]
fn unicode_bom_crlf_and_no_content_leak() {
    let raw = "\u{feff}{\"type\":\"session\",\"version\":3,\"cwd\":\"secret-path\"}\r\n{\"type\":\"message\",\"id\":\"private-id\",\"parentId\":null,\"message\":{\"role\":\"user\",\"content\":\"仅离线使用\"}}\r\n";
    let d = replay(raw, r#"[{"name":"Limit","phrase":"离线"}]"#).unwrap();
    assert_eq!(d["rows"][0]["hits"][0][0], "user");
    for private in ["private-id", "secret-path", "离线"] {
        assert!(!d.to_string().contains(private))
    }
}
#[test]
fn deep_path_uses_a_heap_stack() {
    let chain = (1..=12000)
        .map(|i| user(i, if i == 1 { None } else { Some(i - 1) }, json!("fr-CA")))
        .collect();
    assert_eq!(run(chain).unwrap()["rows"][11999]["hits"][3][1], 12001);
}
