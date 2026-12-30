# Oathfern · 诺蕨

**Which instruction disappeared when your coding agent compacted its history?**

Follow exact phrases across a Pi session tree. Oathfern is a Rust CLI that produces a single offline HTML file. It separates user text from summaries, follows edits back to the original message, and shows which branch still carries each requirement.

![Oathfern showing two requirements leaving user text at a compaction. One survives in a summary.](preview.png)

**Try it without building.** Download [demo.html](demo.html) and open the file in a browser. The demo uses an invented exhibition guide brief. Pick **Next loss** or switch the branch from **Tip L09** to **Tip L14**.

| Checkpoint | What to look for |
| --- | --- |
| L04 | All four phrases appear in user text. |
| L05 | The offline requirement survives in a summary. The credits requirement disappears. |
| L06 | Editing L03 removes the image budget but keeps the language. |
| L09 | All four are back in user text. |
| L14 | On a sibling branch, only two phrases remain, both in a summary. |

## Run on your own session

Requires stable Rust with Cargo and edition 2024 support. Tested with Rust 1.101. The CLI does not need Pi, Node, credentials or a running model.

```sh
git clone https://github.com/HENGXINMAO/oathfern.git
cd oathfern
cargo build --release --locked
cargo run --quiet --release --locked -- sample.jsonl rules.json --html > guide.report.html
cargo run --quiet --release --locked -- sample.jsonl rules.json --check 9
```

Use a UTF-8 shell for redirection, such as Bash or PowerShell 7. Open the HTML file directly. To use real data, pass a trusted Pi v3 JSONL file in place of [sample.jsonl](sample.jsonl). Choose a **physical line number**, counting the header as L01. The tool never guesses which branch you resumed.

Copy [rules.json](rules.json) to a private file called `watch.json`. Use short, non-sensitive aliases. Each phrase must occur **inside a single text block**, with exactly the same case, spacing and Unicode code points.

```json
[
  {"name":"Delivery","phrase":"offline only"},
  {"name":"Locale","phrase":"fr-CA"}
]
```

- No flags emits JSON for all entry lines in file order. Parent line 0 means a root.
- `--html` emits a standalone interactive report. An underline marks a transition from a user match to any other state. **Compare with** compares the selected row to another tip. An evidence link jumps to the source line or its edit.
- `--check LINE` emits the same JSON as **Export checkpoint**. Exit **0** requires a user match for every rule. Exit **1** indicates at least one rule lacks a user match, even if a summary contains it. Exit **2** indicates an input, argument or I/O error. Check a line after the requirements have been given.

### Read a witness

The JSON `hits` array follows rule order. Each item contains a source type, original line and effective content line. For example, `["user",3,6]` means the user entry on L03 contributes the text supplied by the edit on L06. An unedited entry uses the same line twice. Missing evidence is `["missing",0,0]`.

For multiple matches, one witness wins by priority.

1. User message, including an effective replacement
2. Extension-injected custom message
3. Branch summary
4. Latest compaction summary

Within a source type, the highest retained original line wins. A user-role replacement can come from an extension. This check cannot establish who wrote the text. It cannot tell whether a phrase is negated, paraphrased, followed or even sent to the model.

## How replay works

The parser converts text to small rule masks. An iterative tree walk maintains ordered source-line sets for each rule and a stack of reversible edits. Sibling branches restore the previous state. A compaction moves the lower bound for visible lines and replaces the active compaction summary. An edit changes the original line's membership, so editing a discarded message cannot bring it back across the boundary.

After matching text, replay takes O(N × R × log(N + 1)) time and O(N × R) space including the report for N entries and R rules. There is no full transcript copy per branch.

## Scope and privacy

Oathfern independently implements a subset of the [Pi session format](https://github.com/earendil-works/pi/blob/6549fef836a13f6e9e8a073761c809616e5dd19a/packages/coding-agent/docs/session-format.md) and [branch navigation](https://github.com/earendil-works/pi/blob/6549fef836a13f6e9e8a073761c809616e5dd19a/packages/coding-agent/docs/sessions.md) from Pi coding agent 1.12.0 (MIT). It adds checkpoint comparisons, witness locations and a strict CLI gate. No upstream code, session data, graphics or branding assets are bundled. This project is independent of Pi.

- One Pi v3 file, at most 32 MiB and 12,000 entries. One object per line, no blank records. Parents must precede children. Edit targets and non-self retention boundaries must be ancestors. Older session migration, cross-file forks and live extensions are outside scope.
- Reads user and custom text, branch summaries and the latest compaction summary. Ignores system text, assistants, tools, images, model settings and runtime prompt transformations. Unknown entry types are rejected. Untracked message roles count as no evidence. This is a selective reader, not a general schema validator.
- Rules file up to 64 KiB, 1–12 rules. Names allow 1–28 ASCII letters, digits, spaces, hyphens and underscores without edge spaces. Names are unique ignoring case. Phrases are nonblank and up to 1,024 UTF-8 bytes.
- The CLI reads only the two specified data files. Reports omit phrases, paths, raw IDs and message bodies. **Aliases, tree structure, line numbers, evidence and changes remain visible.** Inspect reports before sharing. Keep private inputs and generated reports out of version control.

## Verify

```sh
cargo test --locked
```

The Rust suite includes a 12,000-entry path, malformed inputs, sibling rollback, Unicode, omitted entries, HTML data checks and CLI exit codes. For an optional differential check, use Node 24 and a separate temporary directory for the pinned Pi SDK. From the repository root on a POSIX shell:

```sh
cargo build --locked
tmp=$(mktemp -d)
cp parity.mjs "$tmp/"
npm install --prefix "$tmp" --ignore-scripts --no-audit --no-fund @earendil-works/pi-coding-agent@1.12.0
PI_CODING_AGENT_DIR="$tmp/settings" node "$tmp/parity.mjs" ./target/debug/oathfern
```

The optional script uses only synthetic inputs. It compares evidence type and original line with Pi's `buildSessionProjection` at 4,111 checkpoints across the sample and 64 generated trees. It does not compare model requests or test a live agent.

**Name** · Oath stands for a requirement you promised to keep. Fern fronds trace the forks of a conversation. 诺蕨，沿着分叉的叶脉，找回最初的约定。

[MIT](LICENSE) · HENGXINMAO
