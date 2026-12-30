//! Only keep bit masks and structural links after parsing each JSONL record.
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

struct Rule {
    name: String,
    phrase: String,
}
fn rules(data: &str) -> Result<Vec<Rule>, String> {
    let data: Value = serde_json::from_str(data).map_err(|_| "invalid rules JSON")?;
    let list = data
        .as_array()
        .filter(|a| (1..=12).contains(&a.len()))
        .ok_or("expected 1 to 12 rules")?;
    let mut names = HashSet::new();
    list.iter()
        .map(|r| {
            let name = field(r, "name")?;
            if name.len() > 28
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" _-".contains(&b))
                || name.trim() != name
                || !names.insert(name.to_ascii_lowercase())
            {
                return Err("invalid or duplicate rule alias".into());
            }
            let phrase = field(r, "phrase")?;
            if phrase.len() > 1024 || phrase.trim().is_empty() {
                return Err("invalid phrase".into());
            }
            Ok(Rule {
                name: name.into(),
                phrase: phrase.into(),
            })
        })
        .collect()
}
fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing or invalid {key}"))
}
fn matches(rules: &[Rule], s: &str) -> u16 {
    rules.iter().enumerate().fold(0, |mask, (i, r)| {
        if s.contains(&r.phrase) {
            mask | 1 << i
        } else {
            mask
        }
    })
}
fn content(rules: &[Rule], val: &Value) -> Result<u16, String> {
    match val {
        Value::String(s) => Ok(matches(rules, s)),
        Value::Array(blocks) => {
            let mut mask = 0;
            for b in blocks {
                match field(b, "type")? {
                    "text" => mask |= matches(rules, b["text"].as_str().ok_or("invalid text")?),
                    "image" => (),
                    _ => return Err("unsupported instruction block".into()),
                }
            }
            Ok(mask)
        }
        _ => Err("invalid content".into()),
    }
}

#[derive(Default)]
struct Node {
    parent: usize,
    children: Vec<usize>,
    kind: &'static str,
    // Source=1 user, 2 custom, 3 branch summary. Compactions have their own checkpoint.
    source: usize,
    mask: u16,
    target: usize,
    keep: usize,
}
fn parse(
    v: &Value,
    i: usize,
    ids: &HashMap<String, usize>,
    nodes: &[Node],
    rules: &[Rule],
) -> Result<Node, String> {
    let lookup = |k| {
        ids.get(field(v, k)?)
            .copied()
            .ok_or_else(|| format!("unknown or forward {k}"))
    };
    let mut n = Node {
        parent: if v.get("parentId") == Some(&Value::Null) {
            0
        } else {
            lookup("parentId")?
        },
        ..Node::default()
    };
    n.kind = match field(v, "type")? {
        "message" => match field(&v["message"], "role")? {
            "user" => {
                n.source = 1;
                n.mask = content(rules, &v["message"]["content"])?;
                "user"
            }
            "assistant" => "assistant",
            "toolResult" => "tool",
            "system" => "system",
            _ => "other",
        },
        "custom_message" => {
            n.source = 2;
            n.mask = content(rules, &v["content"])?;
            "custom"
        }
        "branch_summary" => {
            n.source = 3;
            n.mask = matches(rules, field(v, "summary")?);
            "branch"
        }
        "compaction" => {
            n.keep = if field(v, "firstKeptEntryId")? == field(v, "id")? {
                i
            } else {
                lookup("firstKeptEntryId")?
            };
            n.mask = matches(rules, field(v, "summary")?);
            "compact"
        }
        "context_edit" => {
            n.target = lookup("targetId")?;
            let side = nodes[n.target].kind;
            if !matches!(side, "user" | "custom" | "assistant" | "tool") {
                return Err("invalid edit target".into());
            }
            let repl = v.get("replacement").ok_or("missing replacement")?;
            if !repl.is_null() {
                let value = repl.get("content").ok_or("missing replacement content")?;
                if nodes[n.target].source != 0 {
                    n.mask = content(rules, value)?
                }
                "replace"
            } else {
                "omit"
            }
        }
        "usage"
        | "model_change"
        | "thinking_level_change"
        | "label"
        | "custom"
        | "session_info" => "meta",
        _ => return Err("unsupported entry".into()),
    };
    Ok(n)
}
fn tree(raw: &str, rules: &[Rule]) -> Result<Vec<Node>, String> {
    // Slots 0 and 1 are reserved for the virtual root and the header.
    let mut nodes = vec![Node::default(), Node::default()];
    let mut ids = HashMap::new();
    for (offset, line) in raw
        .strip_prefix('\u{feff}')
        .unwrap_or(raw)
        .lines()
        .enumerate()
    {
        let i = offset + 1;
        if i > 12001 {
            return Err("too many entries".into());
        }
        let v: Value = serde_json::from_str(line).map_err(|_| format!("line {i}: invalid JSON"))?;
        if i == 1 {
            if v["type"] != "session" || v["version"] != 3 {
                return Err("expected Pi session v3".into());
            }
            continue;
        }
        let id = field(&v, "id").map_err(|e| format!("line {i}: {e}"))?;
        let n = parse(&v, i, &ids, &nodes, rules).map_err(|e| format!("line {i}: {e}"))?;
        if ids.insert(id.to_owned(), i).is_some() {
            return Err(format!("line {i}: duplicate id"));
        }
        nodes[n.parent].children.push(i);
        nodes.push(n)
    }
    if nodes.len() < 3 {
        return Err("empty session".into());
    }
    Ok(nodes)
}

// Each lane contains source line numbers on the current branch. Edits change
// membership at the original line, never at the later edit's position.
#[derive(Default)]
struct Index([BTreeSet<usize>; 3]);
impl Index {
    fn set(&mut self, lane: usize, line: usize, present: bool) {
        if present {
            self.0[lane - 1].insert(line);
        } else {
            self.0[lane - 1].remove(&line);
        }
    }
    fn witness(&self, bit: u16, checkpoint: usize, nodes: &[Node], current: &[usize]) -> Value {
        let boundary = nodes[checkpoint].keep;
        for (j, lane) in self.0.iter().enumerate() {
            if let Some(&line) = lane.last().filter(|&&x| x >= boundary) {
                return json!([(["user", "custom", "branch"][j]), line, current[line]]);
            }
        }
        if nodes[checkpoint].mask & bit != 0 {
            return json!(["compact", checkpoint, checkpoint]);
        }
        json!(["missing", 0, 0])
    }
}
enum Step {
    Enter(usize),
    Leave {
        line: usize,
        checkpoint: usize,
        previous: usize,
    },
}
pub fn replay(raw: &str, config: &str) -> Result<Value, String> {
    let rules = rules(config.trim_start_matches('\u{feff}'))?;
    let nodes = tree(raw, &rules)?;
    let mut indexes: Vec<Index> = rules.iter().map(|_| Index::default()).collect();
    let mut rows = vec![Value::Null; nodes.len() - 2];
    let mut active = vec![false; nodes.len()];
    let mut current = vec![0; nodes.len()];
    let mut checkpoint = 0;
    let mut stack: Vec<_> = nodes[0].children.iter().copied().map(Step::Enter).collect();
    // Iterative DFS. Undo the single source change and restore the previous
    // checkpoint before visiting any sibling. No branch snapshots are cloned.
    while let Some(event) = stack.pop() {
        let (i, exit) = match event {
            Step::Enter(i) => (i, None),
            Step::Leave {
                line,
                checkpoint: old,
                previous,
            } => {
                checkpoint = old;
                (line, Some(previous))
            }
        };
        let n = &nodes[i];
        let target = if n.target > 0 { n.target } else { i };
        let lane = nodes[target].source;
        let old = current[target];
        let new = exit.unwrap_or(i);
        if exit.is_none() {
            if n.target > 0 && !active[n.target] {
                return Err(format!("line {i}: edit outside branch"));
            }
            if n.keep != 0 && n.keep != i && !active[n.keep] {
                return Err(format!("line {i}: boundary outside branch"));
            }
            stack.push(Step::Leave {
                line: i,
                checkpoint,
                previous: old,
            });
            if n.keep != 0 {
                checkpoint = i
            }
        }
        active[i] = exit.is_none();
        if lane != 0 {
            let changed = nodes[old].mask ^ nodes[new].mask;
            for (k, index) in indexes.iter_mut().enumerate() {
                if changed & (1 << k) != 0 {
                    index.set(lane, target, nodes[new].mask & (1 << k) != 0)
                }
            }
            current[target] = new;
        }
        if exit.is_some() {
            continue;
        }
        let hits: Vec<_> = indexes
            .iter()
            .enumerate()
            .map(|(k, t)| t.witness(1 << k, checkpoint, &nodes, &current))
            .collect();
        rows[i - 2] = json!({"line":i,"parent":n.parent,"kind":n.kind,"checkpoint":checkpoint,"keep":nodes[checkpoint].keep,"target":n.target,"hits":hits});
        stack.extend(n.children.iter().copied().map(Step::Enter));
    }
    Ok(
        json!({"format":"oathfern/1","rules":rules.iter().map(|r|&r.name).collect::<Vec<_>>(),"rows":rows}),
    )
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
