const texto = (v) => (v ?? "").trim();

/** Dados do formulário → campos de `DadosInscrito` (cadastro.rs), que recusa nomes desconhecidos ou em falta. */
export function dadosDoInscrito(d) {
  const estudante = d.estudante === "sim";
  return {
    nomeCompleto: texto(d.nome),
    dataNascimento: d.nascimento,
    estudante,
    classeEscolar: estudante ? texto(d.classe) : "",
    escola: estudante ? texto(d.escola) : "",
    profissao: texto(d.profissao),
    morada: texto(d.morada),
    telefonePrincipal: texto(d.telefone),
    telefoneAlternativo: texto(d.telefoneAlt),
    telefoneResponsavel: texto(d.responsavel),
  };
}

/** Registo no modelo `inscritos` (o mesmo usado pela consulta). O número e a data vêm da camada nativa. */
export function registoConfirmado(dados, { numeroInscricao, dataRegisto }) {
  return { ...dados, estudante: dados.estudante ? "sim" : "nao", numeroInscricao, dataRegisto, estado: "Registado" };
}

const CAMPO_POR_CODIGO = {
  NOME_OBRIGATORIO: "nome",
  DATA_NASCIMENTO_INVALIDA: "nascimento",
  DATA_NASCIMENTO_FUTURA: "nascimento",
  CLASSE_OBRIGATORIA: "classe",
  ESCOLA_OBRIGATORIA: "escola",
  TELEFONE_OBRIGATORIO: "telefone",
  TELEFONE_INVALIDO: "telefone",
  TELEFONE_ALTERNATIVO_INVALIDO: "telefoneAlt",
  TELEFONE_RESPONSAVEL_INVALIDO: "responsavel",
  RESPONSAVEL_OBRIGATORIO: "responsavel",
  FOTOGRAFIA_ILEGIVEL: "fotografia",
  DOC_IMAGEM_INVALIDA: "fotografia",
  BI_ILEGIVEL: "bi",
  DOC_PDF_ENCRIPTADO: "bi",
  DOC_PDF_CONTEUDO_ACTIVO: "bi",
  DOC_PDF_NAO_VERIFICAVEL: "bi",
};

/** Campo do formulário a que um erro nativo diz respeito, ou null (códigos comuns aos dois ficheiros, falhas internas). */
export const campoDoErro = (codigo) => CAMPO_POR_CODIGO[codigo] ?? null;
