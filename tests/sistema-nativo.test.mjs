// Execução: node --test tests/*.test.mjs
import { test, afterEach } from "node:test";
import assert from "node:assert/strict";
import { ErroNativo, obterEstadoSistema, obterVersaoSistema, testarComunicacao, obterEstadoBaseDados, obterConfiguracao } from "../src/js/services/sistema-nativo.js";

const instalar = (invoke) => { globalThis.__TAURI__ = { core: { invoke } }; };
afterEach(() => { delete globalThis.__TAURI__; });

test("fora do Tauri: operação indisponível, sem lançar erro genérico", async () => {
  await assert.rejects(obterEstadoSistema(), (e) => e instanceof ErroNativo && e.tipo === "indisponivel" && e.codigo === "FORA_DA_APLICACAO");
});

test("devolve o resultado do invoke e usa o nome do command", async () => {
  const chamadas = [];
  instalar(async (comando, args) => { chamadas.push([comando, args]); return "1.0.0"; });
  assert.equal(await obterVersaoSistema(), "1.0.0");
  assert.deepEqual(chamadas, [["obter_versao_sistema", undefined]]);
});

test("testarComunicacao envia mensagem e simularErro", async () => {
  let recebido;
  instalar(async (_c, args) => { recebido = args; return { mensagem: "ola", comprimento: 3 }; });
  await testarComunicacao("ola", { simularErro: "validacao" });
  assert.deepEqual(recebido, { mensagem: "ola", simularErro: "validacao" });
});

test("erro estruturado do Rust mantém tipo, código e mensagem", async () => {
  instalar(async () => { throw { tipo: "validacao", codigo: "MENSAGEM_VAZIA", mensagem: "Indique uma mensagem." }; });
  await assert.rejects(testarComunicacao(""), (e) => e.tipo === "validacao" && e.codigo === "MENSAGEM_VAZIA" && e.message === "Indique uma mensagem.");
});

test("falha não estruturada vira erro de comunicação sem expor o detalhe técnico", async () => {
  const consola = console.error; console.error = () => {};
  instalar(async () => { throw "command foo not allowed: /caminho/interno"; });
  try {
    await assert.rejects(obterEstadoSistema(), (e) => e.tipo === "comunicacao" && !e.message.includes("/caminho/interno"));
  } finally { console.error = consola; }
});

test("estado da base de dados e configuração usam os commands de leitura", async () => {
  const chamadas = [];
  instalar(async (comando) => { chamadas.push(comando); return comando === "obter_configuracao" ? [{ chave: "cap.codigo", valor: "CAP0001" }] : { disponivel: true }; });
  assert.deepEqual(await obterEstadoBaseDados(), { disponivel: true });
  assert.deepEqual(await obterConfiguracao(), [{ chave: "cap.codigo", valor: "CAP0001" }]);
  assert.deepEqual(chamadas, ["obter_estado_base_dados", "obter_configuracao"]);
});

test("BD indisponível (erro estruturado do Rust) mantém o tipo e o código", async () => {
  instalar(async () => { throw { tipo: "indisponivel", codigo: "BD_INDISPONIVEL", mensagem: "A base de dados não está disponível." }; });
  await assert.rejects(obterConfiguracao(), (e) => e.tipo === "indisponivel" && e.codigo === "BD_INDISPONIVEL");
});
