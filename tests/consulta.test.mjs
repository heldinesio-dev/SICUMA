// Execução: node --test tests/*.test.mjs
import { test, afterEach } from "node:test";
import assert from "node:assert/strict";
import { listarInscritos, consultarInscrito, lerFotografia, obterCodigoCap } from "../src/js/services/sistema-nativo.js";
import { prepararPesquisa, filtrarInscritos, ordenarPorData, paginar, inscritosDoMes, anosComInscritos, dividirEmPartes } from "../src/js/utils/pesquisa.js";
import { carregarInscrito } from "../src/js/comprovativo/carregar.js";
import { emSerie } from "../src/js/comprovativo/lote.js";
import { ultimaInscricao } from "../src/js/utils/painel.js";

const instalar = (invoke) => { globalThis.__TAURI__ = { core: { invoke } }; };
afterEach(() => { delete globalThis.__TAURI__; });

test("os commands de consulta recebem inscritoId", async () => {
  const chamadas = [];
  instalar(async (comando, args) => { chamadas.push([comando, args]); return []; });
  await listarInscritos();
  await consultarInscrito(7);
  assert.deepEqual(chamadas, [["listar_inscritos", undefined], ["consultar_inscrito", { inscritoId: 7 }]]);
});

test("fotografia: aceita ArrayBuffer e a lista de números do canal alternativo", async () => {
  for (const resposta of [new Uint8Array([1, 2, 255]).buffer, [1, 2, 255]]) {
    instalar(async () => resposta);
    const blob = await lerFotografia(1);
    assert.deepEqual([...new Uint8Array(await blob.arrayBuffer())], [1, 2, 255]);
  }
});

test("pesquisa ignora acentos e combina com filtros, ordem e página", () => {
  const r = (id, nomeCompleto, estudante, dataRegisto) => ({ id, nomeCompleto, estudante, dataRegisto, numeroInscricao: `CAP0001/2026/0000${id}` });
  const lista = prepararPesquisa([r(3, "João Conceição", "sim", "2026-12-02"), r(2, "Joao Neto", "nao", "2026-12-02"), r(1, "Ana", "sim", "2026-11-30")]);
  const ids = (l) => l.map((x) => x.id);
  assert.deepEqual(ids(filtrarInscritos(lista, { termo: "JOAO" })), [3, 2]);
  assert.deepEqual(ids(filtrarInscritos(lista, { termo: "conceicao", condicao: "estudantes" })), [3]);
  assert.deepEqual(ids(filtrarInscritos(lista, { termo: "2026/00001" })), [1]);
  assert.deepEqual(ids(filtrarInscritos(lista, { termo: "neto cap0001" })), [], "o termo não atravessa nome e número");
  assert.deepEqual(ids(filtrarInscritos(lista, { de: "2026-12-01" })), [3, 2]);
  assert.deepEqual(ids(ordenarPorData(lista, "antigos")), [1, 2, 3]);
  assert.deepEqual(paginar(lista, 9, 2), { itens: [lista[2]], pagina: 2, paginas: 2, total: 3 });
});

test("última inscrição: hora se foi hoje, data nos outros dias, traço sem inscritos", () => {
  const painel = { ultimaEm: "2026-12-28 09:05:59", recentes: [{ nomeCompleto: "Ana" }] };
  assert.deepEqual(ultimaInscricao(painel, new Date(2026, 11, 28, 23, 59)), { valor: "09:05", nota: "Hoje · Ana" });
  const ontem = ultimaInscricao(painel, new Date(2026, 11, 29, 0, 1));
  assert.match(ontem.valor, /28.*12.*2026/);
  assert.equal(ontem.nota, "09:05 · Ana");
  assert.deepEqual(ultimaInscricao({ ultimaEm: null, recentes: [] }), { valor: "—", nota: "" });
});

test("código da CAP vem da configuração e nunca rejeita", async () => {
  const itens = ["codigo:CAP0042", "provincia:P", "municipio:M", "divisao:D", "responsavel:R"].map((t) => ({ chave: `cap.${t.split(":")[0]}`, valor: t.split(":")[1] }));
  instalar(async () => itens);
  assert.equal(await obterCodigoCap(), "CAP0042");
  instalar(async () => itens.slice(0, 1)); // só o valor inicial da migração
  assert.equal(await obterCodigoCap(), "Por configurar");
  instalar(async () => { throw { tipo: "indisponivel", codigo: "BD_INDISPONIVEL", mensagem: "m" }; });
  assert.equal(await obterCodigoCap(), "Indisponível");
});

test("inscritos de um mês e anos disponíveis", () => {
  const lista = ["2025-12-31", "2026-01-01", "2026-01-31", "2026-02-01", "2026-12-15"].map((dataRegisto, id) => ({ id, dataRegisto }));
  assert.deepEqual(inscritosDoMes(lista, "2026", "01").map((r) => r.id), [1, 2]);
  assert.deepEqual(inscritosDoMes(lista, "2026", "03"), []);
  assert.deepEqual(anosComInscritos(lista, 2027), ["2027", "2026", "2025"]);
  assert.deepEqual(anosComInscritos([], 2026), ["2026"]);
});

test("carregar inscrito: fotografia que falha não impede a ficha", async () => {
  const ficha = (fotografia) => ({ id: 1, numeroInscricao: "CAP0001/2026/00001", dataRegisto: "2026-12-28", dados: { nomeCompleto: "Ana", estudante: true }, fotografia, bi: "disponivel", unidade: null });
  const comFoto = (resposta) => instalar(async (c) => (c === "consultar_inscrito" ? ficha("disponivel") : resposta()));
  comFoto(() => [1, 2]);
  const bom = await carregarInscrito(1);
  assert.deepEqual([bom.fotografia.size, bom.registo.nomeCompleto, bom.registo.estudante, bom.unidade], [2, "Ana", "sim", {}]);
  for (const [codigo, estado] of [["DOC_INCONSISTENTE", "divergente"], ["BD_ERRO_IO", "ilegivel"]]) {
    comFoto(() => { throw { tipo: "execucao", codigo, mensagem: "m" }; });
    const r = await carregarInscrito(1);
    assert.deepEqual([r.fotografia, r.ficha.fotografia], [null, estado]);
  }
  instalar(async (c) => { assert.equal(c, "consultar_inscrito"); return ficha("em_falta"); });
  assert.equal((await carregarInscrito(1)).fotografia, null);
});

test("partes de 100 cobrem todos, sem repetir", () => {
  assert.deepEqual(dividirEmPartes(0, 100), []);
  assert.deepEqual(dividirEmPartes(100, 100), [{ inicio: 0, fim: 100 }]);
  assert.deepEqual(dividirEmPartes(250, 100), [{ inicio: 0, fim: 100 }, { inicio: 100, fim: 200 }, { inicio: 200, fim: 250 }]);
});

test("preparação em série: ordem, progresso, cancelamento e erro", async () => {
  const progresso = [];
  const opcoes = (sinal) => ({ sinal, aoProgredir: (n, total) => progresso.push(`${n}/${total}`) });
  assert.deepEqual(await emSerie([1, 2, 3], async (n) => n * 10, opcoes(new AbortController().signal)), [10, 20, 30]);
  assert.deepEqual(progresso, ["1/3", "2/3", "3/3"]);
  for (const paragem of [2, 3]) {
    const c = new AbortController();
    const vistos = [];
    assert.equal(await emSerie([1, 2, 3], async (n) => { vistos.push(n); if (n === paragem) c.abort(); }, opcoes(c.signal)), null);
    assert.equal(vistos.length, paragem);
  }
  await assert.rejects(emSerie([1], async () => { throw new Error("x"); }, opcoes(new AbortController().signal)), /x/);
});
