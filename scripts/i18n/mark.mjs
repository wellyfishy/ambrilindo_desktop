// Puts texts in `t(...)`, in two steps:
//   node scripts/i18n/mark.mjs list <out.json> <file...>      numbers every unmarked text
//   node scripts/i18n/mark.mjs apply <out.json> <answers.txt>
// Answers, one line per number: `12 Cancel` | `12 one||many` | `12 =` same in English |
// `12 ~New Indonesian | English` ({x>name} renames a parameter) | `12 -` data, keep |
// `12-20 -` a range of data | `12:340 …` only for line 340 | `12 ^ctx …` other meaning of the same word
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { ROOT, scan } from "./scan.mjs";

const [, , step, listPath, ...rest] = process.argv;
const path = (f) => join(ROOT, f);
const json = (f, empty) => (existsSync(path(f)) ? JSON.parse(readFileSync(path(f), "utf8")) : empty);
const EN = "src/lib/lang/en.json";
const KEEP = "scripts/i18n/keep.json";
const save = (f, data) => writeFileSync(path(f), JSON.stringify(Object.fromEntries(Object.entries(data).sort(([a], [b]) => a.localeCompare(b, "id"))), null, 2) + "\n");

if (step === "list") {
  const en = json(EN, {});
  const keep = json(KEEP, {});
  const texts = new Map();
  for (const file of rest) for (const f of scan(file).found) {
    if ((keep[file] ?? []).includes(f.text)) continue;
    const entry = texts.get(f.text) ?? texts.set(f.text, { text: f.text, at: [], once: false, sh: false }).get(f.text);
    entry.at.push([file, f.line]);
    entry.once ||= f.once;
  }
  const list = [...texts.values()];
  writeFileSync(listPath, JSON.stringify({ files: rest, list }));
  let last = "";
  const lines = [];
  list.forEach((e, i) => {
    if (e.at[0][0] !== last) lines.push(`== ${(last = e.at[0][0])}`);
    const known = e.text in en;
    if (known && !/^[\w-]+$/.test(e.text)) return; // applied by itself; a single word is shown (*), it may be data here
    lines.push(`${known ? "*" : ""}${i}${e.once ? "!" : ""} ${e.text}  @${e.at.slice(0, 3).map((a) => a[1]).join(",")}`);
  });
  console.log(lines.join("\n"));
}

if (step === "apply") {
  const { files, list } = JSON.parse(readFileSync(listPath, "utf8"));
  const en = json(EN, {});
  const keep = json(KEEP, {});
  const answers = new Map();
  for (const raw of readFileSync(rest[0], "utf8").split(/\r?\n/)) {
    if (!raw.trim() || raw.startsWith("//")) continue;
    const range = raw.match(/^(\d+)-(\d+) -$/);
    if (range) { for (let i = +range[1]; i <= +range[2]; i++) answers.set(String(i), null); continue; }
    const m = raw.match(/^(\d+)(?::(\d+))? (.*)$/);
    if (!m) throw new Error(`unreadable answer: ${raw}`);
    let [, n, at, a] = m;
    const old = list[n]?.text;
    if (old === undefined) throw new Error(`no text ${n}`);
    let ctx;
    a = a.replace(/^\^(\w+) /, (_, c) => ((ctx = c), ""));
    let id = old, eng = a.trim();
    const rename = {};
    if (eng === "-") { answers.set(at ? `${n}:${at}` : n, null); continue; }
    if (eng.startsWith("~")) {
      const cut = eng.indexOf(" | ");
      if (cut < 0) throw new Error(`no English: ${raw}`);
      id = eng.slice(1, cut).trim();
      eng = eng.slice(cut + 3).trim();
      id = id.replace(/\{(\w+)>(\w+)\}/g, (_, x, y) => ((rename[x] = y), `{${y}}`));
    }
    if (eng === "=") eng = id;
    const known = new Set([...old.matchAll(/\{(\w+)\}/g)].map((x) => rename[x[1]] ?? x[1]));
    for (const s of [id, eng]) for (const x of s.matchAll(/\{(\w+)\}/g)) if (!known.has(x[1])) throw new Error(`{${x[1]}} unknown: ${raw}`);
    const value = eng.includes("||") ? { one: eng.split("||")[0], other: eng.split("||")[1] } : eng;
    const key = ctx ? `${id}|${ctx}` : id;
    if (key in en && JSON.stringify(en[key]) !== JSON.stringify(value)) console.log(`! "${key}" stays "${JSON.stringify(en[key])}", not "${eng}"`);
    else en[key] = value;
    answers.set(at ? `${n}:${at}` : n, { id, ctx, key, rename });
  }
  const undecided = list.map((e, i) => [e, i]).filter(([e, i]) => !answers.has(String(i)) && !(e.text in en) && !e.at.every((a) => answers.has(`${i}:${a[1]}`)));
  if (undecided.length) throw new Error(`undecided: ${undecided.map(([e, i]) => `${i} ${e.text}`).join("\n")}`);

  const fail = (f) => { throw new Error(`no answer for ${f.file}:${f.line} ${f.text}`); };
  const number = new Map(list.map((e, i) => [e.text, i]));
  for (const file of files) {
    const { source, found } = scan(file);
    const edits = [];
    const wraps = new Map();
    const renames = new Set();
    let marked = 0, inModule = false;
    const warn = (f, why) => console.log(`? ${file}:${f.line} ${why}: ${f.text}`);
    for (const f of found) {
      const i = number.get(f.text);
      if (i === undefined) continue;
      const a = answers.has(`${i}:${f.line}`) ? answers.get(`${i}:${f.line}`) : answers.has(String(i)) ? answers.get(String(i)) : !(f.text in en) && fail(f) ? 0 : { id: f.text, key: f.text, rename: {} };
      if (a === null) { (keep[file] ??= []).includes(f.text) || keep[file].push(f.text); continue; }
      marked++;
      const value = en[a.key];
      const wanted = new Set([a.id, ...(typeof value === "string" ? [value] : [value.one, value.other])].flatMap((s) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1])));
      edits.push({ f, start: f.start, end: f.end, a, params: f.params.filter((p) => wanted.has(a.rename[p.name] ?? p.name)) });
      if (f.shadowed) f.parents.filter((p) => p.shadowsT).forEach((p) => renames.add(p));
      if (f.once) {
        const d = f.declaration;
        const init = d?.declarations[0]?.init;
        if (file.endsWith(".svelte") && d?.kind === "const" && d.declarations.length === 1 && init && !/^(CallExpression|NewExpression|AwaitExpression)$/.test(init.type)) wraps.set(init.start, init);
        else if (file.endsWith(".ts") && f.property && !f.property.computed) edits.at(-1).getter = f.property;
        else warn(f, "evaluated once, look at it by hand");
      }
    }
    if (!marked) continue;
    const shift = file.endsWith(".ts") ? 18 : 0;
    // identifiers called `t` in a scope that hides the function
    const ident = [];
    const seen = new Set();
    const walk = (n, parent) => {
      if (!n || typeof n !== "object" || seen.has(n)) return;
      seen.add(n);
      if (Array.isArray(n)) return n.forEach((x) => walk(x, parent));
      if (n.type === "Identifier" && n.name === "t") {
        const start = n.start - shift;
        if (parent?.type === "MemberExpression" && parent.property === n && !parent.computed) return;
        if (parent?.type === "Property" && parent.shorthand) { if (!ident.some((x) => x.start === start)) ident.push({ start, end: start + 1, text: "t: it" }); return; }
        if (parent?.type === "Property" && parent.key === n) return;
        if (!ident.some((x) => x.start === start)) ident.push({ start, end: start + 1, text: "it" });
        return walk(n.typeAnnotation, n);
      }
      for (const [k, v] of Object.entries(n)) if (!/^(metadata|loc|parent)$/.test(k) && v && typeof v === "object") walk(v, n);
    };
    renames.forEach((p) => walk(p, null));

    const all = [...edits, ...ident.map((x) => ({ ...x, plain: true })), ...[...wraps.values()].map((n) => ({ start: n.start - shift, end: n.end - shift, wrap: true }))];
    for (const e of all) if (e.getter) { e.start = e.getter.start - shift; e.end = e.getter.end - shift; }
    all.sort((a, b) => a.start - b.start || b.end - a.end || (b.wrap ? 1 : 0) - (a.wrap ? 1 : 0));
    /** The source of a range, with every change inside it made. */
    const emit = (start, end, inside) => {
      let out = "", at = start;
      const here = all.filter((e) => e.start >= start && e.end <= end && e !== inside && !(inside && e.start === inside.start && e.end === inside.end && all.indexOf(e) < all.indexOf(inside)));
      for (const e of here) {
        if (e.start < at) continue;
        out += source.slice(at, e.start) + one(e);
        at = e.end;
      }
      return out + source.slice(at, end);
    };
    const one = (e) => {
      if (e.plain) return e.text;
      if (e.wrap) return `$derived(${emit(e.start, e.end, e)})`;
      const args = e.params.map((p) => {
        const name = e.a.rename[p.name] ?? p.name;
        const expr = emit(p.start, p.end, null);
        return expr === name ? name : `${name}: ${expr}`;
      });
      if (e.a.ctx) args.push(`ctx: "${e.a.ctx}"`);
      const call = `t(${JSON.stringify(e.a.id)}${args.length ? `, { ${args.join(", ")} }` : ""})`;
      if (e.getter) return `get ${source.slice(e.getter.key.start - shift, e.getter.key.end - shift)}() { return ${call}; }`;
      if (e.f.kind === "attr") return `${e.f.attr}={${call}}`;
      const raw = source.slice(e.f.start, e.f.end);
      if (e.f.kind === "markup") return `${raw.match(/^\s*/)[0]}{${call}}${raw.match(/\s*$/)[0]}`;
      const lead = e.f.raw.match(/^\s*/)[0], tail = e.f.raw.match(/\s*$/)[0];
      return lead || tail ? `\`${lead}\${${call}}${tail}\`` : call;
    };
    let out = emit(0, source.length, null);
    const nl = source.includes("\r\n") ? "\r\n" : "\n";
    const has = out.match(/import \{([^}]*)\} from ["'](\$lib|\.|\.\.)\/i18n\.svelte["'];?/);
    if (has) { if (!/\bt\b/.test(has[1])) out = out.replace(has[0], has[0].replace("{", "{ t,")); }
    else {
      const line = `import { t } from "$lib/i18n.svelte";`;
      if (file.endsWith(".ts")) {
        const at = out.search(/^import /m);
        out = at < 0 ? `${line}${nl}${nl}${out}` : out.slice(0, at) + line + nl + out.slice(at);
      } else if (/<script(?![^>]*module)[^>]*>/.test(out)) out = out.replace(/<script(?![^>]*module)[^>]*>\r?\n?/, (m) => `${m.trimEnd()}${nl}  ${line}${nl}`);
      else out = `<script lang="ts">${nl}  ${line}${nl}</script>${nl}${nl}${out}`;
    }
    writeFileSync(path(file), out);
    console.log(`${file}: ${marked}`);
  }
  save(EN, en);
  save(KEEP, keep);
}
