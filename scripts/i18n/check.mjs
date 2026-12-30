// `npm run i18n`: which texts still miss their translation or their `t(...)`.
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { ROOT, scan, sourceFiles } from "./scan.mjs";

const read = (path) => JSON.parse(readFileSync(join(ROOT, path), "utf8"));
const names = (s) => new Set([...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]));
const forms = (v) => (typeof v === "string" ? [v] : [v.one, v.other]);

export function check() {
  const problems = { missing: [], unused: [], params: [], unmarked: [], dynamic: [] };
  /** Texts that look like words but are data or the same everywhere, per file. */
  const keep = read("scripts/i18n/keep.json");
  const languages = readdirSync(join(ROOT, "src/lib/lang")).filter((f) => /^[a-z]{2}\.json$/.test(f)).map((f) => ({ name: f.slice(0, 2), texts: read(`src/lib/lang/${f}`) }));
  const used = new Set();
  for (const file of sourceFiles()) {
    const { found, calls } = scan(file);
    const kept = new Set(keep[file] ?? []);
    for (const f of found) if (!kept.has(f.text)) problems.unmarked.push(`${file}:${f.line}  ${f.text}`);
    for (const c of calls) {
      const at = `${file}:${c.line}`;
      if (c.text === null) { problems.dynamic.push(at); continue; }
      const key = c.ctx ? `${c.text}|${c.ctx}` : c.text;
      used.add(key);
      const given = new Set(c.params ?? []);
      const lost = (s) => (c.open ? [] : [...names(s)].filter((n) => !given.has(n)));
      if (lost(c.text).length) problems.params.push(`${at}  ${c.text}  {${lost(c.text)}}`);
      for (const { name, texts } of languages) {
        if (!(key in texts)) problems.missing.push(`${name}  ${at}  ${key}`);
        else for (const s of forms(texts[key])) if (lost(s).length) problems.params.push(`${name}  ${at}  ${s}  {${lost(s)}}`);
      }
    }
  }
  for (const { name, texts } of languages) for (const key of Object.keys(texts)) if (!used.has(key)) problems.unused.push(`${name}  ${key}`);
  return problems;
}

const TITLES = { missing: "No translation yet", unused: "Translation no longer used", params: "{placeholder} that is not passed", unmarked: "Text without t(...) (or add it to scripts/i18n/keep.json when it is data)", dynamic: "t(...) must get the text itself, not a variable" };

if (process.argv[1]?.endsWith("check.mjs")) {
  const only = process.argv[2];
  const problems = check();
  let n = 0;
  for (const [kind, list] of Object.entries(problems)) {
    const shown = only ? list.filter((l) => l.includes(only)) : list;
    n += shown.length;
    if (shown.length) console.log(`\n${TITLES[kind]}: ${shown.length}\n  ${shown.join("\n  ")}`);
  }
  console.log(n ? `\n${n} to do` : "Every text is marked and translated.");
  process.exitCode = n ? 1 : 0;
}
