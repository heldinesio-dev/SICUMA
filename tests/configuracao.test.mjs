// Execução: node --test tests/*.test.mjs
import { test, afterEach } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { guardarConfiguracaoCap } from "../src/js/services/sistema-nativo.js";
import { dadosDaCap, validarCap, campoDoErroCap } from "../src/js/utils/cap.js";

afterEach(() => { delete globalThis.__TAURI__; });

const cap = { codigo: "CAP0002", provincia: "P", municipio: "M", divisao: "D", responsavel: "R" };
const itens = Object.entries(cap).map(([c, valor]) => ({ chave: `cap.${c}`, valor }));

test("a CAP só está completa com os cinco dados", () => {
  assert.deepEqual(dadosDaCap(itens), { cap, completa: true });
  assert.equal(dadosDaCap([{ chave: "cap.codigo", valor: "CAP0001" }]).completa, false);
  for (const falta of itens) assert.equal(dadosDaCap(itens.filter((i) => i !== falta)).completa, false);
});

test("validação da CAP", () => {
  assert.deepEqual(validarCap(cap), {});
  for (const codigo of ["", "cap0001", "CAP1", "CAP00012"]) assert.deepEqual(Object.keys(validarCap({ ...cap, codigo })), ["codigo"]);
  for (const c of ["provincia", "municipio", "divisao", "responsavel"]) {
    assert.deepEqual(Object.keys(validarCap({ ...cap, [c]: "" })), [c]);
    assert.deepEqual(validarCap({ ...cap, [c]: "ã".repeat(80) }), {});
    assert.match(validarCap({ ...cap, [c]: "a".repeat(81) })[c], /80/);
  }
});

test("todos os códigos de erro da CAP no Rust têm um campo no ecrã", () => {
  const rust = readFileSync(new URL("../src-tauri/src/database/configuracao.rs", import.meta.url), "utf8");
  const codigos = new Set(rust.match(/"CAP_[A-Z_]+"/g).map((c) => c.slice(1, -1)));
  assert.equal(codigos.size, 6);
  for (const c of codigos) assert.ok(campoDoErroCap(c), c);
});

test("guardar envia os dados em `cap`", async () => {
  let recebido;
  globalThis.__TAURI__ = { core: { invoke: async (...a) => { recebido = a; return null; } } };
  await guardarConfiguracaoCap(cap);
  assert.deepEqual(recebido, ["guardar_configuracao_cap", { cap }]);
});
