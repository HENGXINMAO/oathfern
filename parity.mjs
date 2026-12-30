// Optional differential check. Run against a separate install of the pinned Pi SDK.
import { buildSessionProjection } from "@earendil-works/pi-coding-agent";
import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { deepStrictEqual } from "node:assert";

const exe = resolve(process.argv[2] ?? "target/debug/oathfern");
const dir = mkdtempSync(join(tmpdir(), "oathfern-"));
const input = join(dir, "test.jsonl"),
  cfg = join(dir, "test.json");
let count = 0,
  seed = 721;
function rand(n) {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  return seed % n;
}
function check(records, rules) {
  writeFileSync(input, records.map((row) => JSON.stringify(row)).join("\n"));
  writeFileSync(cfg, JSON.stringify(rules));
  const result = spawnSync(exe, [input, cfg], { encoding: "utf8" });
  if (result.status !== 0) throw Error(result.stderr);
  const report = JSON.parse(result.stdout);
  const entries = records.slice(1),
    index = new Map(entries.map((e, i) => [e.id, i + 2]));
  for (const [i, leaf] of entries.entries()) {
    const active = buildSessionProjection(entries, leaf.id).entries;
    const found = rules.map(({ phrase }) => {
      const candidates = [];
      for (const { sourceEntry: e, messages } of active) {
        const kind = {
          branch_summary: "branch",
          compaction: "compact",
          custom_message: "custom",
          message: "user",
        }[e.type];
        if (!kind || (kind === "user" && e.message.role !== "user")) continue;
        for (const m of messages) {
          const body = m.summary ?? m.content;
          const parts = Array.isArray(body)
            ? body.filter((t) => t.type === "text").map((t) => t.text)
            : [body];
          if (parts.some((t) => t?.includes(phrase)))
            candidates.push([kind, index.get(e.id)]);
        }
      }
      const order = ["user", "custom", "branch", "compact"];
      return (
        candidates.sort(
          (a, b) => order.indexOf(a[0]) - order.indexOf(b[0]) || b[1] - a[1],
        )[0] ?? ["missing", 0]
      );
    });
    deepStrictEqual(
      report.rows[i].hits.map((x) => x.slice(0, 2)),
      found,
      "projection at " + leaf.id + " after " + count + " checks",
    );
    count++;
  }
}
try {
  check(
    readFileSync("sample.jsonl", "utf8")
      .trim()
      .split(/\r?\n/)
      .map((s) => JSON.parse(s)),
    JSON.parse(readFileSync("rules.json", "utf8")),
  );
  const rules = ["willow", "iris", "oak"].map((phrase) => ({
    phrase,
    name: phrase,
  }));
  const phrase = () => rules[rand(rules.length)].phrase;
  for (let trial = 0; trial < 64; trial++) {
    const rows = [
      {
        type: "session",
        version: 3,
        id: "test",
        cwd: "/example",
        timestamp: new Date(0).toISOString(),
      },
    ];
    const paths = [[]];
    for (let i = 1; i <= 64; i++) {
      const base = rand(10) < 3 ? rand(i) : i - 1;
      const path = paths[base],
        id = String(i);
      const targets = path.filter((j) =>
        ["message", "custom_message"].includes(rows[j].type),
      );
      let event = {
        type: "message",
        message: { role: "user", content: phrase(), timestamp: i },
      };
      const n = rand(12);
      if (n < 4 && targets.length)
        event = {
          type: "context_edit",
          targetId: String(targets[rand(targets.length)]),
          replacement: rand(3)
            ? { content: [{ type: "text", text: phrase() }] }
            : null,
        };
      if (n === 4)
        event = {
          type: "branch_summary",
          fromId: String(i - 1),
          summary: phrase(),
        };
      if (n === 5)
        event = {
          type: "custom_message",
          content: phrase(),
          customType: "hint",
          display: false,
        };
      if (n === 6 || n === 7)
        event = {
          type: "compaction",
          firstKeptEntryId: String(path[rand(path.length + 1)] ?? i),
          summary: phrase(),
          tokensBefore: 42,
        };
      rows.push({
        ...event,
        id,
        parentId: base ? String(base) : null,
        timestamp: new Date(i).toISOString(),
      });
      paths.push([...path, i]);
    }
    check(rows, rules);
  }
  console.log(count, "Pi projection checkpoints agree");
} finally {
  rmSync(dir, { recursive: true, force: true });
}
