// Finds the texts of the app in the source. Used by check.mjs (and its test) and by mark.mjs.
import { readFileSync, readdirSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { parse } from "svelte/compiler";

export const ROOT = fileURLToPath(new URL("../..", import.meta.url));
const SKIP_FILES = /(__tests__|\.test\.ts$|[\\/]lang[\\/]|i18n\.svelte\.ts$|assets_base64|kata_data|perguruan_logos\.ts$)/;

export function sourceFiles(dir = join(ROOT, "src")) {
  return readdirSync(dir, { withFileTypes: true, recursive: true })
    .filter((f) => f.isFile() && /\.(svelte|ts)$/.test(f.name))
    .map((f) => join(f.parentPath ?? f.path, f.name))
    .filter((f) => !SKIP_FILES.test(f))
    .map((f) => relative(ROOT, f).split(sep).join("/"))
    .sort();
}

const HEAD = '<script lang="ts">';
/** Attributes that never hold text a person reads. */
const NOT_TEXT_ATTR = /^(class|style|id|type|name|href|src|rel|target|role|for|d|fill|stroke.*|viewBox|xmlns.*|x\d?|y\d?|cx|cy|r|rx|ry|width|height|points|transform|preserveAspectRatio|autocomplete|inputmode|method|action|lang|dir|key|icon|variant|tone|size|side|align|kind|mode|accept|pattern|data-(?!text|name)[\w-]*|aria-(?!(label|description|roledescription|valuetext)$)[\w-]*|font.*|text-anchor|dominant-baseline|slot|loading|decoding|draggable|spellcheck|scope|enterkeyhint|autocapitalize|vector-effect|paint-order|letter-spacing|gradient.*|offset|stop-color|orient|marker.*|clip-.*|mask|filter|begin|dur|values|keyTimes|calcMode|attributeName|repeatCount)$/;
/** Calls whose arguments are for the program. */
const NOT_TEXT_CALL = /^(console\.\w+|invoke|t|getItem|setItem|removeItem|addEventListener|removeEventListener|querySelector(All)?|getElementById|closest|matches|includes|startsWith|endsWith|indexOf|split|join|replace|replaceAll|match|test|has|get|set|delete|add|remove|toggle|dispatch|dispatchEvent|createElement(NS)?|setAttribute|getAttribute|removeAttribute|hasAttribute|getPropertyValue|setProperty|removeProperty|getContext|RegExp|URL|Set|Map|CustomEvent|Event|KeyboardEvent|BroadcastChannel|WebSocket|EventSource|emit|listen|import|fetch|venueFetch|NumberFormat|DateTimeFormat|toLocale\w+|localeCompare|animate|matchMedia|play|getByLabel|insertRule|execCommand|append|postMessage|load|safeInvoke|many|logEvent)$/;

const isWordy = (s) => /[A-Za-zÀ-ÿ]{2,}/.test(s.replace(/\{\w+\}/g, ""));
const squeeze = (s) => s.replace(/\s+/g, " ");
/** A string literal that looks written for people, not for CSS or for the program. */
export function looksLikeText(s) {
  const bare = s.replace(/\{\w+\}/g, " ").trim();
  if (!isWordy(bare)) return false;
  if (/^(https?:|\/|\.\/|\$|#|data:|--|@|<)/.test(s.trim())) return false;
  const words = bare.split(/\s+/);
  const css = words.filter((w) => /^-?[a-z0-9!]+(-[\w./[\]%#(),]+)+$|^[a-z-]+:[\w-[]|\[[^\]]+\]|^(flex|grid|block|hidden|absolute|relative|fixed|truncate|uppercase|italic|border|rounded|transition|underline|shrink-0|sticky|contents|inline|isolate|antialiased)$/.test(w)).length;
  if (css && css >= words.length / 3) return false;
  if (/^[A-Z][a-z]/.test(bare)) return !/^[A-Z][a-zA-Z]*[a-z][A-Z]\w*$/.test(bare) && !/^(Arrow\w+|Key[A-Z]|Escape|Enter|Tab|Space|Backspace|Delete|Home|End|Page\w+|Shift|Control|Meta|Alt|Authorization|Content-Type|Bearer.*)$/.test(bare);
  if (/^[A-Z][A-Z ]+/.test(bare)) return !/^[A-Z0-9_]+$/.test(bare) || bare.length > 2;
  return words.length > 1 && words.filter((w) => /^[(“"]?[a-zà-ÿ]{2,}[),.:?!”"]?$/i.test(w)).length >= Math.max(1, words.length / 2) && !/[{};=<>]|\w\(|::|\d(px|ms|s|%|deg|mm)\b|^(cubic-bezier|rgba?|url|var|calc|none|inset)\b/.test(bare);
}
/** Lower-case single words are listed only when they are Indonesian words the app shows. */
const LOWER = new Set("partai bagan atlet hasil juara medali kontingen perguruan nomor hari sesi tatami menit detik jam putra putri beregu perorangan umur berat dan atau dari ke di belum sudah selesai menang kalah seri wasit juri tim orang laptop halaman lembar emas perak perunggu merah biru kosong dipilih baru lagi data kelas babak skor poin anggota pelatih gambar tulisan kotak garis logo semua lain otomatis mati nyala terkirim menunggu".split(" "));

const scopeNames = (pattern, out = new Set()) => {
  if (!pattern) return out;
  if (pattern.type === "Identifier") out.add(pattern.name);
  else if (pattern.type === "ObjectPattern") pattern.properties.forEach((p) => scopeNames(p.value ?? p.argument, out));
  else if (pattern.type === "ArrayPattern") pattern.elements.forEach((p) => scopeNames(p, out));
  else if (pattern.type === "AssignmentPattern") scopeNames(pattern.left, out);
  else if (pattern.type === "RestElement") scopeNames(pattern.argument, out);
  return out;
};
const isFn = (n) => /^(ArrowFunctionExpression|FunctionExpression|FunctionDeclaration)$/.test(n.type);
const calleeName = (c) => (c?.type === "MemberExpression" ? (c.object.name === "console" ? `console.${c.property.name}` : c.property.name) : c?.name);

function paramName(expr, source, used) {
  let e = expr;
  while (/^TS|^ChainExpression$/.test(e.type) && e.expression) e = e.expression;
  let name = "";
  if (e.type === "Identifier") name = e.name;
  else if (e.type === "MemberExpression" && !e.computed) name = e.property.name === "length" ? "n" : e.property.name;
  else if (e.type === "CallExpression") {
    const a = e.arguments[0];
    name = a?.type === "Identifier" ? a.name : a?.type === "MemberExpression" && !a.computed ? (a.property.name === "length" ? "n" : a.property.name) : (calleeName(e.callee) ?? "");
  } else if (e.type === "BinaryExpression" && e.operator === "+" && e.right.type === "Literal") name = paramName(e.left, source, new Set());
  if (/^(count|total|length|num|jumlah)$/i.test(name)) name = "n";
  name = name.replace(/\W/g, "") || "x";
  let out = name;
  for (let i = 2; used.has(out); i++) out = `${name}${i}`;
  used.add(out);
  return out;
}

/** Every text of a file: `t(...)` calls in `calls`, everything else that looks like text in `found`. */
export function scan(file, source = readFileSync(join(ROOT, file), "utf8")) {
  const isTs = file.endsWith(".ts");
  const shift = isTs ? HEAD.length : 0;
  const ast = parse(isTs ? `${HEAD}${source}</script>` : source, { modern: true });
  const found = [];
  const calls = [];
  const line = (pos) => source.slice(0, pos).split("\n").length;

  function add(kind, node, text, params, parents, extra = {}) {
    const start = node.start - shift;
    const end = node.end - shift;
    // where is it evaluated: once (module or component start) or every time it is shown
    const fnAt = parents.findLastIndex((p) => isFn(p));
    const rune = parents.findLast((p) => p.type === "CallExpression" && /^\$(derived|effect|props)/.test(source.slice(p.callee.start - shift, p.callee.end - shift)));
    const inScript = parents.some((p) => p.type === "Program");
    const once = inScript && fnAt < 0 && !rune;
    const declaration = once ? parents.findLast((p) => p.type === "VariableDeclaration") : null;
    const shadowed = parents.some((p) => p.shadowsT);
    found.push({ file, line: line(start), kind, start, end, text: text.trim(), raw: text, params, once, shadowed, declaration, parents, ...extra });
  }

  /** Runs of text and `{expression}` next to each other are one sentence. */
  function run(nodes, parents, kind, whole) {
    if (!nodes.some((n) => n.type === "Text" && isWordy(n.data))) return;
    const used = new Set();
    const params = [];
    let text = "";
    for (const n of nodes) {
      if (n.type === "Text") text += squeeze(n.data);
      else {
        const name = paramName(n.expression, source, used);
        params.push({ name, start: n.expression.start - shift, end: n.expression.end - shift });
        text += `{${name}}`;
      }
    }
    add(kind, whole ?? { start: nodes[0].start, end: nodes.at(-1).end }, text, params, parents);
  }

  function visit(node, parents) {
    if (!node || typeof node !== "object") return;
    if (Array.isArray(node)) return node.forEach((n) => visit(n, parents));
    if (!node.type) return;
    if (/^TS(TypeAnnotation|TypeAliasDeclaration|InterfaceDeclaration|TypeParameterInstantiation|LiteralType|TypeReference|UnionType|EnumDeclaration)/.test(node.type)) return;
    if (/^(ImportDeclaration|ExportAllDeclaration|StyleSheet|Comment)$/.test(node.type)) return;

    // names `t` in this scope?
    const names = new Set();
    if (isFn(node)) node.params.forEach((p) => scopeNames(p, names));
    if (node.type === "SnippetBlock") node.parameters.forEach((p) => scopeNames(p, names));
    if (node.type === "EachBlock") scopeNames(node.context, names);
    if (node.type === "BlockStatement") node.body.forEach((s) => s.type === "VariableDeclaration" && s.declarations.forEach((d) => scopeNames(d.id, names)));
    if (node.type === "ForOfStatement" && node.left.type === "VariableDeclaration") node.left.declarations.forEach((d) => scopeNames(d.id, names));
    if (node.type === "Fragment") node.nodes.forEach((s) => s.type === "ConstTag" && s.declaration.declarations.forEach((d) => scopeNames(d.id, names)));
    if (names.has("t")) node.shadowsT = true;

    // {@render remove("logo")}: a snippet with the name of a function that takes no text
    if (node.type === "RenderTag") node.expression.snippet = true;

    const up = [...parents, node];
    if (node.type === "Fragment") {
      let group = [];
      const flush = () => (group.length && run(group, up, "markup"), (group = []));
      for (const n of node.nodes) {
        if (n.type === "Text" || n.type === "ExpressionTag") group.push(n);
        else flush();
      }
      flush();
      return node.nodes.forEach((n) => visit(n, up));
    }
    if (node.type === "Attribute") {
      // `role` on a component of ours is the name of a screen: <VenueHeader role="Wasit VR">
      const forProgram = NOT_TEXT_ATTR.test(node.name) && !(node.name === "role" && parents.at(-1)?.type === "Component");
      if (Array.isArray(node.value) && !forProgram) {
        const owner = parents.at(-1);
        const plain = node.value.length === 1 && node.value[0].type === "Text" ? node.value[0].data : null;
        const known = /^(title|placeholder|alt|label|aria-label|aria-description|aria-valuetext)$/.test(node.name);
        if (known || owner?.type !== "Component" || plain === null || looksLikeText(plain)) {
          if (!(owner?.type === "RegularElement" && node.name === "value")) run(node.value, up, "attr", node);
          const last = found.at(-1);
          if (last?.kind === "attr" && last.start === node.start - shift) last.attr = node.name;
        }
      }
      return forProgram && node.name !== "name" && node.name !== "class" ? visitProgram(node.value, up) : node.name === "class" ? undefined : visitProgram(node.value, up);
    }
    visitProgram(node, up, true);
  }

  function visitProgram(node, up, self) {
    if (!self) {
      if (Array.isArray(node)) return node.forEach((n) => visit(n, up));
      return visit(node, up);
    }
    const parent = up.at(-2);
    if (node.type === "CallExpression" && calleeName(node.callee) === "t" && node.callee.type === "Identifier") {
      const [a, b] = node.arguments;
      const params = b?.type === "ObjectExpression" ? b.properties.map((p) => p.key?.name).filter(Boolean) : null;
      const ctx = b?.type === "ObjectExpression" ? b.properties.find((p) => p.key?.name === "ctx")?.value?.value : undefined;
      const literals = (n) => (n?.type === "ConditionalExpression" ? [...literals(n.consequent), ...literals(n.alternate)] : n?.type === "Literal" ? [n.value] : [null]);
      for (const text of literals(a)) calls.push({ file, line: line(node.start - shift), text, ctx, params, open: !!b && params === null });
      return b?.type === "ObjectExpression" ? b.properties.forEach((p) => p.key?.name !== "ctx" && visit(p, up)) : visit(b, up);
    }
    if (node.type === "Literal" && typeof node.value === "string") {
      if (parent?.type === "Property" && parent.key === node && !parent.computed) return;
      if (parent?.type === "BinaryExpression" && /^[!=]==?$/.test(parent.operator)) return;
      if (parent?.type === "SwitchCase" && parent.test === node) return;
      if (parent?.type === "MemberExpression") return;
      if (/^(CallExpression|NewExpression)$/.test(parent?.type) && NOT_TEXT_CALL.test(calleeName(parent.callee) ?? "") && !parent.snippet) return;
      // a lower-case word that is a choice, not a text: { value: "kontingen" }, $state("kontingen"), onDraw("bagan")
      const choice = (parent?.type === "Property" && /^(value|type|id|key|kind|by)$/.test(parent.key.name ?? "")) || (parent?.type === "CallExpression" && /^(\$state|onDraw|onNavigate)$/.test(calleeName(parent.callee) ?? ""));
      if (looksLikeText(node.value) || (LOWER.has(node.value.trim()) && !choice)) add("string", node, node.value, [], up.slice(0, -1), { property: parent?.type === "Property" && parent.value === node ? parent : null });
      return;
    }
    if (node.type === "TemplateLiteral") {
      const skip = /^(CallExpression|NewExpression)$/.test(parent?.type) && NOT_TEXT_CALL.test(calleeName(parent.callee) ?? "") && !parent.snippet;
      if (!skip && parent?.type !== "TaggedTemplateExpression") {
        const used = new Set();
        const params = node.expressions.map((e) => ({ name: paramName(e, source, used), start: e.start - shift, end: e.end - shift }));
        const text = node.quasis.map((q, i) => q.value.cooked + (params[i] ? `{${params[i].name}}` : "")).join("");
        const words = text.replace(/\{\w+\}/g, " ").trim().split(/\s+/);
        if (looksLikeText(text) || words.some((w) => LOWER.has(w))) add("template", node, text, params, up.slice(0, -1), { property: parent?.type === "Property" && parent.value === node ? parent : null });
      }
      return node.expressions.forEach((n) => visit(n, up));
    }
    for (const [k, v] of Object.entries(node)) {
      if (k === "shadowsT" || k === "metadata" || k === "loc" || k === "typeAnnotation" || k === "returnType" || k === "typeParameters" || k === "typeArguments" || k === "css" || k === "options" || k === "comments" || k === "leadingComments" || k === "trailingComments") continue;
      if (v && typeof v === "object") visit(v, up);
    }
  }

  for (const part of [ast.module, ast.instance]) if (part) visit(part.content, []);
  if (!isTs) visit(ast.fragment, []);
  return { source, found, calls };
}
