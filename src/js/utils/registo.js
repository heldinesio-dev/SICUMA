import { demoContext } from "../core/context.js";

const isoLocal = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

/** Dados do formulário → registo no modelo `inscritos` (o mesmo usado pela consulta).
 *  O número é DEMONSTRATIVO: o definitivo será gerado pela camada nativa, com unicidade garantida. */
export function registoDeFormulario(d, hoje = new Date()) {
  return {
    numeroInscricao: `${demoContext.capCodigo}/${hoje.getFullYear()}/00001`,
    nomeCompleto: d.nome.trim(),
    dataNascimento: d.nascimento,
    estudante: d.estudante,
    classeEscolar: d.estudante === "sim" ? d.classe.trim() : "",
    escola: d.estudante === "sim" ? d.escola.trim() : "",
    profissao: d.profissao.trim(),
    morada: d.morada.trim(),
    telefonePrincipal: d.telefone.trim(),
    dataRegisto: isoLocal(hoje),
    estado: "Registado",
  };
}
