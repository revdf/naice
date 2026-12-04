#!/usr/bin/env node
/**
 * Tokenization tests for source.naice (vscode-textmate / Oniguruma).
 * Embedded snippets only — does not read examples/showcase.naice.
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";
import vsctm from "vscode-textmate";
import oniguruma from "vscode-oniguruma";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const extRoot = path.resolve(__dirname, "..");
const require = createRequire(import.meta.url);

const grammarPath = path.join(extRoot, "syntaxes", "naice.tmLanguage.json");
const grammarRaw = JSON.parse(fs.readFileSync(grammarPath, "utf8"));

function scopesAt(grammar, line, col1based) {
  const res = grammar.tokenizeLine(line, vsctm.INITIAL);
  const i = Math.max(0, col1based - 1);
  for (const t of res.tokens) {
    if (i >= t.startIndex && i < t.endIndex) {
      return {
        scopes: t.scopes,
        text: line.slice(t.startIndex, t.endIndex),
      };
    }
  }
  if (res.tokens.length) {
    const t = res.tokens[res.tokens.length - 1];
    return {
      scopes: t.scopes,
      text: line.slice(t.startIndex, t.endIndex),
    };
  }
  return { scopes: [], text: "" };
}

function colOf(line, needle) {
  const i = line.indexOf(needle);
  if (i < 0) {
    throw new Error(`needle ${JSON.stringify(needle)} not found in ${JSON.stringify(line)}`);
  }
  return i + 1;
}

function hasScope(scopes, fragment) {
  return scopes.some((s) => s.includes(fragment));
}

async function loadGrammar() {
  const wasmPath = require.resolve("vscode-oniguruma/release/onig.wasm");
  const wasmBin = fs.readFileSync(wasmPath).buffer;
  await oniguruma.loadWASM(wasmBin);

  const registry = new vsctm.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: (patterns) => new oniguruma.OnigScanner(patterns),
      createOnigString: (s) => new oniguruma.OnigString(s),
    }),
    loadGrammar: async () => grammarRaw,
  });

  const grammar = await registry.loadGrammar("source.naice");
  if (!grammar) {
    throw new Error("failed to load grammar source.naice");
  }
  return grammar;
}

async function main() {
  const grammar = await loadGrammar();
  const results = [];

  function check(name, line, needle, predicate, expectedDesc) {
    const col = typeof needle === "number" ? needle : colOf(line, needle);
    const { scopes, text } = scopesAt(grammar, line, col);
    const ok = predicate(scopes, text);
    results.push({ name, ok, line, text, scopes, expectedDesc });
  }

  // --- same 21 checks as the original tokenization suite ---

  check(
    "use é keyword.control.import",
    "use c.math",
    "use",
    (s) => hasScope(s, "keyword.control.import"),
    "scope contém keyword.control.import"
  );
  check(
    "use path: c é namespace",
    "use c.math",
    "c",
    (s) => hasScope(s, "entity.name.namespace"),
    "scope contém entity.name.namespace"
  );
  check(
    "use path: math é namespace",
    "use c.math",
    "math",
    (s) => hasScope(s, "entity.name.namespace"),
    "scope contém entity.name.namespace"
  );

  check(
    "fn é storage.type.function",
    "fn somar(a: Int) {",
    "fn",
    (s) => hasScope(s, "storage.type.function"),
    "scope contém storage.type.function"
  );
  check(
    "nome na declaração fn somar(",
    "fn somar(a: Int) {",
    "somar",
    (s) => hasScope(s, "entity.name.function") && !hasScope(s, "function.call"),
    "scope contém entity.name.function (não .call)"
  );

  check(
    "let é storage.type",
    "let a = 10",
    "let",
    (s) => hasScope(s, "storage.type"),
    "scope contém storage.type"
  );
  check(
    "if é keyword.control",
    "if ativo {",
    "if",
    (s) => hasScope(s, "keyword.control"),
    "scope contém keyword.control"
  );
  check(
    "for é keyword.control",
    "for i in 0..10 {",
    "for",
    (s) => hasScope(s, "keyword.control"),
    "scope contém keyword.control"
  );

  check(
    "0..10 não vira float (0 é integer)",
    "for i in 0..10 {",
    "0",
    (s) => hasScope(s, "integer") && !hasScope(s, "float"),
    "integer e não float"
  );
  check(
    "0..10: .. é operador de range",
    "for i in 0..10 {",
    "..",
    (s) => hasScope(s, "range") || hasScope(s, "operator"),
    "scope contém range ou operator"
  );
  check(
    "0..10: 10 é integer",
    "for i in 0..10 {",
    "10",
    (s) => hasScope(s, "integer"),
    "scope contém integer"
  );

  check(
    "corpo de string quoted.double",
    'print("Olá: {nome}")',
    "Olá",
    (s) => hasScope(s, "string.quoted.double"),
    "scope contém string.quoted.double"
  );
  check(
    "interpolação: token nome existe na string",
    'print("Olá: {nome}")',
    "nome",
    (s) => s.length > 0,
    "token nome encontrado"
  );
  check(
    "interpolação {nome} é meta.embedded.expression",
    'print("Olá: {nome}")',
    "nome",
    (s) => hasScope(s, "meta.embedded.expression"),
    "scope contém meta.embedded.expression"
  );
  check(
    "\\{ literal é escape (não abre interp)",
    'let s = "brace \\{ ok"',
    "\\{",
    (s) => hasScope(s, "constant.character.escape"),
    "scope contém constant.character.escape"
  );

  check(
    "comentário de linha //",
    "// linha de comentário",
    3,
    (s) => hasScope(s, "comment.line"),
    "scope contém comment.line"
  );
  check(
    "comentário de bloco /* */",
    "/* bloco */ let x = 1",
    3,
    (s) => hasScope(s, "comment.block"),
    "scope contém comment.block"
  );

  check(
    "chamada somar(1, 2) é function.call",
    "let r = somar(1, 2)",
    "somar",
    (s) => hasScope(s, "entity.name.function.call"),
    "scope contém entity.name.function.call"
  );
  check(
    "c.math.sqrt no corpo NÃO é namespace",
    "let r = c.math.sqrt(144.0)",
    "c",
    (s) => !hasScope(s, "entity.name.namespace"),
    "scope NÃO contém entity.name.namespace"
  );
  check(
    "3.1415 é float",
    "let pi = 3.1415",
    "3.1415",
    (s) => hasScope(s, "float"),
    "scope contém float"
  );
  check(
    "print é support.function.builtin",
    'print("hi")',
    "print",
    (s) => hasScope(s, "support.function.builtin"),
    "scope contém support.function.builtin"
  );

  check(
    "extern é keyword.other.extern",
    "extern c fn strlen(s: String) -> Int",
    "extern",
    (s) => hasScope(s, "keyword.other.extern"),
    "scope contém keyword.other.extern"
  );

  if (results.length !== 22) {
    console.error(`internal error: expected 22 checks, got ${results.length}`);
    process.exit(1);
  }

  let passed = 0;
  for (const r of results) {
    if (r.ok) {
      passed++;
      console.log(`PASS  ${r.name}`);
    } else {
      console.log(`FAIL  ${r.name}`);
      console.log(`      line:     ${JSON.stringify(r.line)}`);
      console.log(`      token:    ${JSON.stringify(r.text)}`);
      console.log(`      expected: ${r.expectedDesc}`);
      console.log(`      scopes:   ${r.scopes.join(", ") || "(none)"}`);
    }
  }

  console.log("");
  console.log(`${passed}/${results.length} passed`);
  process.exit(passed === results.length ? 0 : 1);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
