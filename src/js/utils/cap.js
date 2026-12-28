const CAMPOS = ["codigo", "provincia", "municipio", "divisao", "responsavel"];
const LIMITE = 80; // o mesmo de `MAX_VALOR_CAP` (configuracao.rs)

/** Pares chave/valor da configuração → dados da CAP. `completa`: já foi configurada (a migração só cria o código). */
export function dadosDaCap(itens) {
  const cap = Object.fromEntries(CAMPOS.map((c) => [c, itens.find((i) => i.chave === `cap.${c}`)?.valor ?? ""]));
  return { cap, completa: CAMPOS.every((c) => cap[c]) };
}

const PEDIDOS = {
  provincia: "Indique a província.",
  municipio: "Indique o município ou distrito.",
  divisao: "Indique a divisão.",
  responsavel: "Indique o responsável.",
};

/** @returns {Record<string,string>} erros por campo; vazio se for válida. Espera os valores já aparados. */
export function validarCap(cap) {
  const erros = {};
  if (!/^CAP\d{4}$/.test(cap.codigo)) erros.codigo = "O código da CAP deve ter o formato CAP0001.";
  for (const [campo, pedido] of Object.entries(PEDIDOS)) {
    if (!cap[campo]) erros[campo] = pedido;
    else if ([...cap[campo]].length > LIMITE) erros[campo] = `Use no máximo ${LIMITE} caracteres.`;
  }
  return erros;
}

const CAMPO_POR_CODIGO = {
  CAP_CODIGO_INVALIDO: "codigo",
  CAP_CODIGO_BLOQUEADO: "codigo",
  CAP_PROVINCIA_INVALIDA: "provincia",
  CAP_MUNICIPIO_INVALIDO: "municipio",
  CAP_DIVISAO_INVALIDA: "divisao",
  CAP_RESPONSAVEL_INVALIDO: "responsavel",
};
export const campoDoErroCap = (codigo) => CAMPO_POR_CODIGO[codigo] ?? null;

/** Código de autorização novo. As mesmas regras de `preparar` (codigo_autorizacao.rs). */
export function validarCodigoNovo(novo, repetido) {
  const n = [...novo].length;
  if (n < 8 || n > 128) return { novo: "O código deve ter entre 8 e 128 caracteres." };
  if (novo.trim() !== novo) return { novo: "O código não pode começar nem acabar com espaços." };
  return novo === repetido ? {} : { repetido: "Os dois códigos não são iguais." };
}
