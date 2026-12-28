import { dadosDaCap } from "../utils/cap.js";

// Única camada que conhece o Tauri. As páginas importam daqui e nunca chamam `invoke` directamente.

const TIPOS_RUST = ["validacao", "execucao", "indisponivel"];
const MENSAGEM_COMUNICACAO = "Não foi possível comunicar com o sistema. Reinicie a aplicação e tente novamente.";

/** Código do Rust para "não se sabe se ficou registado". */
export const CADASTRO_INCERTO = "DOC_ESTADO_INCERTO";
const MENSAGEM_INCERTO = "Não foi possível confirmar se o cadastro ficou registado. Não o repita: reinicie a aplicação e consulte o registo antes de continuar.";

/** `tipo`: validacao | execucao | indisponivel (vêm do Rust) | comunicacao (falha do canal). */
export class ErroNativo extends Error {
  constructor(tipo, codigo, mensagem) {
    super(mensagem);
    this.name = "ErroNativo";
    this.tipo = tipo;
    this.codigo = codigo;
  }
}

function normalizar(erro) {
  if (erro instanceof ErroNativo) return erro;
  if (erro && typeof erro === "object" && TIPOS_RUST.includes(erro.tipo) && typeof erro.mensagem === "string") {
    return new ErroNativo(erro.tipo, String(erro.codigo ?? ""), erro.mensagem);
  }
  console.error("[SICUMA] Falha de comunicação com a camada nativa:", erro); // detalhe técnico só na consola
  return new ErroNativo("comunicacao", "COMUNICACAO", MENSAGEM_COMUNICACAO);
}

async function invocar(comando, args) {
  const invoke = globalThis.__TAURI__?.core?.invoke;
  if (typeof invoke !== "function") {
    throw new ErroNativo("indisponivel", "FORA_DA_APLICACAO", "Esta operação só está disponível na aplicação SICUMA instalada.");
  }
  try {
    return await invoke(comando, args);
  } catch (erro) {
    throw normalizar(erro);
  }
}

export const obterEstadoSistema = () => invocar("obter_estado_sistema");
export const obterVersaoSistema = () => invocar("obter_versao_sistema");
/** `simularErro` (validacao | execucao | indisponivel) só tem efeito em builds de desenvolvimento. */
export const testarComunicacao = (mensagem, { simularErro } = {}) => invocar("testar_comunicacao", { mensagem, simularErro });

/** Estado da base de dados (versão do esquema, integridade, total). Sem caminhos nem dados pessoais. */
export const obterEstadoBaseDados = () => invocar("obter_estado_base_dados");
export const obterConfiguracao = () => invocar("obter_configuracao");
/** `cap`: `{ codigo, provincia, municipio, divisao, responsavel }`. Grava os cinco ou nenhum, só com o código certo. */
export const guardarConfiguracaoCap = (cap, autorizacao) => invocar("guardar_configuracao_cap", { cap, autorizacao });

/** `nao_definido`, `definido` ou `invalido`. */
export const obterEstadoAutorizacao = () => invocar("obter_estado_autorizacao");
const mudarCodigo = (comando, args) => invocar(comando, args).catch((erro) => {
  if (erro.tipo !== "comunicacao") throw erro;
  throw new ErroNativo("execucao", "AUTORIZACAO_INCERTA", "Não foi possível confirmar se o código ficou gravado. Experimente o código novo antes de repetir.");
});
export const definirCodigoAutorizacao = (novo) => mudarCodigo("definir_codigo_autorizacao", { novo });
export const alterarCodigoAutorizacao = (actual, novo) => mudarCodigo("alterar_codigo_autorizacao", { actual, novo });

async function lerFicheiro(ficheiro, codigo) {
  try {
    return new Uint8Array(await ficheiro.arrayBuffer());
  } catch {
    // Movido, apagado ou alterado depois de seleccionado. Ainda nada foi enviado.
    throw new ErroNativo("validacao", codigo, "Não foi possível ler o ficheiro. Seleccione-o novamente.");
  }
}

/** Regista o inscrito numa única operação. Corpo binário, descrito em `commands/cadastro.rs`:
 *  [u32 LE: bytes do JSON][u32 LE: bytes da fotografia][JSON][fotografia][BI].
 *  @returns {Promise<{inscritoId:number, numeroInscricao:string, dataRegisto:string}>} */
export async function cadastrarInscrito(dados, fotografia, bi) {
  const json = new TextEncoder().encode(JSON.stringify(dados));
  const foto = await lerFicheiro(fotografia, "FOTOGRAFIA_ILEGIVEL");
  const documento = await lerFicheiro(bi, "BI_ILEGIVEL");
  const corpo = new Uint8Array(8 + json.length + foto.length + documento.length);
  const tamanhos = new DataView(corpo.buffer);
  tamanhos.setUint32(0, json.length, true);
  tamanhos.setUint32(4, foto.length, true);
  corpo.set(json, 8);
  corpo.set(foto, 8 + json.length);
  corpo.set(documento, 8 + json.length + foto.length);
  try {
    return await invocar("cadastrar_inscrito", corpo);
  } catch (erro) {
    if (erro.tipo !== "comunicacao") throw erro;
    // O pedido pode ter sido executado sem que a resposta chegasse: nunca sugerir repetir.
    throw new ErroNativo("execucao", CADASTRO_INCERTO, MENSAGEM_INCERTO);
  }
}

/** Lista resumida (sem contactos nem morada), do mais recente para o mais antigo. */
export const listarInscritos = () => invocar("listar_inscritos");
/** Ficha completa: `{ id, numeroInscricao, dataRegisto, dados, fotografia, bi, unidade }`. `fotografia` e `bi` são
 *  estados; `unidade` são os dados da CAP à data do registo, ou null. */
export const consultarInscrito = (inscritoId) => invocar("consultar_inscrito", { inscritoId });
/** Fotografia já verificada pelo Rust, como `Blob`. */
export const lerFotografia = async (inscritoId) => new Blob([new Uint8Array(await invocar("ler_fotografia", { inscritoId }))]);
/** `{ total, hoje, mes, ultimaEm: "AAAA-MM-DD HH:MM:SS" | null, recentes }`. */
export const obterPainel = () => invocar("obter_painel");
/** Código da CAP para mostrar no ecrã. Nunca falha: sem base de dados devolve "Indisponível". */
export const obterCodigoCap = () => obterConfiguracao().then(
  (itens) => { const { cap, completa } = dadosDaCap(itens); return completa ? cap.codigo : "Por configurar"; },
  () => "Indisponível"
);
