import { obterPainel } from "../services/sistema-nativo.js";
import { navigate } from "../core/navigation.js";
import { el, fmtDataCurta, linhaClicavel } from "../utils/dom.js";
import { ultimaInscricao } from "../utils/painel.js";

const fmt = new Intl.NumberFormat("pt-AO");

export async function init(root) {
  const view = root.querySelector(".dashboard");
  const set = (key, value) => (view.querySelector(`[data-stat="${key}"]`).textContent = value);
  const nota = view.querySelector("[data-nota]");
  for (const key of ["total", "today", "month", "last"]) set(key, "—");
  view.querySelector("#procura").addEventListener("submit", (e) => {
    e.preventDefault();
    navigate("consulta", { termo: view.querySelector("#procura-termo").value.trim() });
  });

  let painel;
  try {
    painel = await obterPainel();
  } catch (erro) {
    nota.textContent = erro.message;
    return;
  }
  set("total", fmt.format(painel.total));
  set("today", fmt.format(painel.hoje));
  set("month", fmt.format(painel.mes));
  const ultima = ultimaInscricao(painel);
  set("last", ultima.valor);
  set("lastNote", ultima.nota);

  const body = view.querySelector("[data-recent]");
  for (const r of painel.recentes) {
    const row = body.insertRow();
    row.insertCell().textContent = r.nomeCompleto;
    row.insertCell().textContent = r.numeroInscricao;
    row.cells[1].className = "table__num";
    row.insertCell().textContent = fmtDataCurta(new Date(`${r.dataRegisto}T00:00:00`));
    const abrir = el("button", "btn btn--secondary", "Abrir");
    abrir.type = "button";
    abrir.setAttribute("aria-label", `Abrir a ficha de ${r.nomeCompleto}`);
    abrir.addEventListener("click", () => navigate("consulta", { inscritoId: r.id }));
    const accao = row.insertCell();
    accao.className = "table__accao";
    accao.append(abrir);
    linhaClicavel(row, abrir);
  }
  nota.textContent = painel.total ? "" : "Ainda não há inscritos. Carregue em «Nova Inscrição» para registar o primeiro.";
  nota.hidden = painel.total > 0;
}
