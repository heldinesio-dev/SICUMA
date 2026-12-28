// Execução: node --test tests/*.test.mjs
import { test, afterEach } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { cadastrarInscrito, CADASTRO_INCERTO } from "../src/js/services/sistema-nativo.js";
import { dadosDoInscrito, registoConfirmado, campoDoErro } from "../src/js/utils/registo.js";
import { validarFotografia, validarBi, validarCadastro, CAMPOS_POR_PASSO, passoDoCampo } from "../src/js/utils/validacoes.js";

const instalar = (invoke) => { globalThis.__TAURI__ = { core: { invoke } }; };
afterEach(() => { delete globalThis.__TAURI__; });

const formulario = {
  nome: " Pessoa Fictícia ", nascimento: "1990-05-10", estudante: "nao", classe: "9.ª", escola: "Escola",
  profissao: "", morada: "", telefone: " 900 000 000 ", telefoneAlt: "", responsavel: "",
};
const foto = new Blob([new Uint8Array([1, 2, 3])]);
const bi = new Blob([new Uint8Array([4, 5])]);

test("os campos enviados são exactamente os de DadosInscrito no Rust", () => {
  const rust = readFileSync(new URL("../src-tauri/src/cadastro.rs", import.meta.url), "utf8");
  const corpo = rust.match(/pub struct DadosInscrito \{([\s\S]*?)\n\}/)[1];
  const campos = [...corpo.matchAll(/pub (\w+):/g)].map((m) => m[1].replace(/_(\w)/g, (_, c) => c.toUpperCase()));
  assert.equal(campos.length, 10);
  assert.deepEqual(Object.keys(dadosDoInscrito(formulario)).sort(), campos.sort());
});

test("dados aparados; classe e escola só para estudantes", () => {
  const d = dadosDoInscrito(formulario);
  assert.deepEqual([d.nomeCompleto, d.telefonePrincipal, d.estudante, d.classeEscolar, d.escola], ["Pessoa Fictícia", "900 000 000", false, "", ""]);
  const r = registoConfirmado(d, { inscritoId: 1, numeroInscricao: "CAP0001/2026/00001", dataRegisto: "2026-12-28" });
  assert.deepEqual([r.estudante, r.numeroInscricao, r.dataRegisto], ["nao", "CAP0001/2026/00001", "2026-12-28"]);
});

test("corpo binário: tamanhos em bytes, JSON, fotografia e BI", async () => {
  let recebido;
  instalar(async (comando, corpo) => { recebido = [comando, corpo]; return { inscritoId: 1 }; });
  const dados = dadosDoInscrito(formulario);
  assert.deepEqual(await cadastrarInscrito(dados, foto, bi), { inscritoId: 1 });
  const [comando, corpo] = recebido;
  assert.equal(comando, "cadastrar_inscrito");
  assert.ok(corpo instanceof Uint8Array);
  const v = new DataView(corpo.buffer);
  const n = v.getUint32(0, true);
  assert.equal(v.getUint32(4, true), 3);
  assert.deepEqual(JSON.parse(new TextDecoder().decode(corpo.subarray(8, 8 + n))), dados);
  assert.deepEqual([...corpo.subarray(8 + n)], [1, 2, 3, 4, 5]);
});

test("falha do canal não sugere repetir; erro do Rust passa intacto", async () => {
  const consola = console.error; console.error = () => {};
  instalar(async () => { throw "canal fechado"; });
  try {
    await assert.rejects(cadastrarInscrito({}, foto, bi), (e) => e.codigo === CADASTRO_INCERTO && e.message.includes("Não o repita"));
  } finally { console.error = consola; }
  instalar(async () => { throw { tipo: "validacao", codigo: "DOC_IMAGEM_INVALIDA", mensagem: "m" }; });
  await assert.rejects(cadastrarInscrito({}, foto, bi), (e) => e.tipo === "validacao" && campoDoErro(e.codigo) === "fotografia");
});

test("ficheiro ilegível é recusado antes de chamar o Rust", async () => {
  let chamadas = 0;
  instalar(async () => { chamadas++; });
  const ilegivel = { arrayBuffer: async () => { throw new Error("NotReadableError"); } };
  await assert.rejects(cadastrarInscrito({}, foto, ilegivel), (e) => campoDoErro(e.codigo) === "bi");
  assert.equal(chamadas, 0);
});

test("limites de tamanho: 3 MiB para a fotografia, 4 MiB para o BI", () => {
  const MIB = 1024 * 1024;
  const png = (size) => ({ type: "image/png", name: "f.png", size });
  const pdf = (size) => ({ type: "application/pdf", name: "b.pdf", size });
  assert.equal(validarFotografia(png(3 * MIB)), null);
  assert.match(validarFotografia(png(3 * MIB + 1)), /3 MiB/);
  assert.equal(validarBi(pdf(4 * MIB)), null);
  assert.match(validarBi(pdf(4 * MIB + 1)), /4 MiB/);
  for (const erro of [validarFotografia(png(0)), validarBi(pdf(0))]) assert.match(erro, /vazio/);
});

test("todos os campos com regras pertencem a um só passo", () => {
  const campos = Object.values(CAMPOS_POR_PASSO).flat();
  assert.equal(new Set(campos).size, campos.length);
  const estudanteMenor = { estudante: "sim", nascimento: "2015-01-01", telefoneAlt: "1" };
  const comErro = new Set([...Object.keys(validarCadastro(estudanteMenor, new Date(2026, 11, 28))), ...Object.keys(validarCadastro({}))]);
  assert.deepEqual([...comErro].sort(), [...campos].sort());
  assert.deepEqual(["nome", "responsavel", "bi"].map(passoDoCampo), [1, 2, 3]);
});
