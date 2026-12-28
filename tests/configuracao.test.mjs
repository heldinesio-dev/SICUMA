// Execução: node --test tests/*.test.mjs
import { test, afterEach } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { guardarConfiguracaoCap, definirCodigoAutorizacao, alterarCodigoAutorizacao } from "../src/js/services/sistema-nativo.js";
import { dadosDaCap, validarCap, campoDoErroCap, validarCodigoNovo } from "../src/js/utils/cap.js";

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

test("guardar envia os dados em `cap` e o código", async () => {
  let recebido;
  globalThis.__TAURI__ = { core: { invoke: async (...a) => { recebido = a; return null; } } };
  await guardarConfiguracaoCap(cap, "código-fictício");
  assert.deepEqual(recebido, ["guardar_configuracao_cap", { cap, autorizacao: "código-fictício" }]);
});

test("código novo: tamanho em caracteres, espaços e repetição", () => {
  assert.deepEqual(validarCodigoNovo("ção-çãõé", "ção-çãõé"), {});
  assert.deepEqual(validarCodigoNovo("a".repeat(128), "a".repeat(128)), {});
  for (const mau of ["", "1234567", "a".repeat(129), " 12345678", "12345678 "]) assert.ok(validarCodigoNovo(mau, mau).novo, mau);
  assert.deepEqual(Object.keys(validarCodigoNovo("12345678", "12345679")), ["repetido"]);
});

test("mudar o código: resposta perdida avisa para experimentar o novo; erro do Rust passa intacto", async () => {
  const consola = console.error; console.error = () => {};
  globalThis.__TAURI__ = { core: { invoke: async () => { throw "canal fechado"; } } };
  try {
    for (const pedido of [() => definirCodigoAutorizacao("12345678"), () => alterarCodigoAutorizacao("12345678", "87654321")]) {
      await assert.rejects(pedido, (e) => e.codigo === "AUTORIZACAO_INCERTA" && e.message.includes("Experimente o código novo"));
    }
  } finally { console.error = consola; }
  globalThis.__TAURI__ = { core: { invoke: async () => { throw { tipo: "validacao", codigo: "AUTORIZACAO_RECUSADA", mensagem: "m" }; } } };
  await assert.rejects(alterarCodigoAutorizacao("a", "b"), (e) => e.codigo === "AUTORIZACAO_RECUSADA");
});
