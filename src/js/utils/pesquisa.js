// Pesquisa, filtros, ordenação e paginação sobre a lista de inscritos (funções puras).
export const TAMANHO_PAGINA = 10;

const normalizar = (t) => (t ?? "").normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();

/** filtros: { termo, condicao: "todos"|"estudantes"|"nao-estudantes", de, ate } com datas ISO (AAAA-MM-DD) ou "". */
export function filtrarInscritos(lista, { termo = "", condicao = "todos", de = "", ate = "" } = {}) {
  const t = normalizar(termo);
  return lista.filter((r) => {
    if (t && !normalizar(r.nomeCompleto).includes(t) && !normalizar(r.numeroInscricao).includes(t)) return false;
    if (condicao === "estudantes" && r.estudante !== "sim") return false;
    if (condicao === "nao-estudantes" && r.estudante === "sim") return false;
    const dia = r.dataRegisto.slice(0, 10);
    if (de && dia < de) return false;
    if (ate && dia > ate) return false;
    return true;
  });
}

/** ordem: "recentes" (mais recente primeiro) ou "antigos". Não altera a lista original. */
export function ordenarPorData(lista, ordem = "recentes") {
  const sinal = ordem === "antigos" ? 1 : -1;
  return [...lista].sort((a, b) => sinal * (a.dataRegisto.localeCompare(b.dataRegisto) || a.id - b.id));
}

export function paginar(lista, pagina, tamanho = TAMANHO_PAGINA) {
  const paginas = Math.max(1, Math.ceil(lista.length / tamanho));
  const atual = Math.min(Math.max(1, pagina), paginas);
  return { itens: lista.slice((atual - 1) * tamanho, atual * tamanho), pagina: atual, paginas, total: lista.length };
}
