// Pesquisa, filtros, ordenação e paginação sobre a lista de inscritos (funções puras).
export const TAMANHO_PAGINA = 10;

const normalizar = (t) => (t ?? "").normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();

/** Acrescenta a cada inscrito a `chave` de pesquisa (nome e número sem acentos). Faz-se uma só vez, ao
 *  carregar: retirar os acentos a cada tecla era lento com milhares de inscritos. */
export const prepararPesquisa = (lista) => lista.map((r) => ({ ...r, chave: `${normalizar(r.nomeCompleto)}\n${normalizar(r.numeroInscricao)}` }));

/** `lista` vem de `prepararPesquisa`. filtros: { termo, condicao: "todos"|"estudantes"|"nao-estudantes", de, ate } com datas ISO (AAAA-MM-DD) ou "". */
export function filtrarInscritos(lista, { termo = "", condicao = "todos", de = "", ate = "" } = {}) {
  const t = normalizar(termo);
  return lista.filter((r) => {
    if (t && !r.chave.includes(t)) return false;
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

/** `ano` "2026" e `mes` "01" a "12". */
export const inscritosDoMes = (lista, ano, mes) => lista.filter((r) => r.dataRegisto.startsWith(`${ano}-${mes}-`));

/** Anos a oferecer, do mais recente para o mais antigo; inclui sempre o actual. */
export const anosComInscritos = (lista, anoActual) => [...new Set([String(anoActual), ...lista.map((r) => r.dataRegisto.slice(0, 4))])].sort().reverse();

/** Divide `total` em partes de `tamanho`: `[{ inicio, fim }]`, com índices para `slice`. */
export const dividirEmPartes = (total, tamanho) =>
  Array.from({ length: Math.ceil(total / tamanho) }, (_, i) => ({ inicio: i * tamanho, fim: Math.min((i + 1) * tamanho, total) }));
