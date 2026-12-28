import { consultarInscrito, lerFotografia } from "../services/sistema-nativo.js";
import { registoConfirmado } from "../utils/registo.js";

/** Lê a ficha e a fotografia de um inscrito. `fotografia`: `Blob`, ou null se não puder ser lida
 *  (o motivo fica em `ficha.fotografia`). Só rejeita se a própria ficha falhar. */
export async function carregarInscrito(id) {
  const ficha = await consultarInscrito(id);
  let fotografia = null;
  if (ficha.fotografia === "disponivel") {
    // O estado é uma verificação rápida; só a leitura confirma o conteúdo.
    try {
      fotografia = await lerFotografia(id);
    } catch (erro) {
      ficha.fotografia = erro.codigo === "DOC_INCONSISTENTE" ? "divergente" : "ilegivel";
    }
  }
  return { ficha, registo: registoConfirmado(ficha.dados, ficha), unidade: ficha.unidade ?? {}, fotografia };
}
