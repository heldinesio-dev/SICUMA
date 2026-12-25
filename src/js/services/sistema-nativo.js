// Única camada que conhece o Tauri. As páginas importam daqui e nunca chamam `invoke` directamente.

const TIPOS_RUST = ["validacao", "execucao", "indisponivel"];
const MENSAGEM_COMUNICACAO = "Não foi possível comunicar com o sistema. Reinicie a aplicação e tente novamente.";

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
