import { obterPainel, obterCodigoCap } from "../services/sistema-nativo.js";
import { fmtDataCurta } from "../utils/dom.js";
import { ultimaInscricao } from "../utils/painel.js";

const fmt = new Intl.NumberFormat("pt-AO");

export async function init(root) {
  const view = root.querySelector(".dashboard");
  const set = (key, value) => (view.querySelector(`[data-stat="${key}"]`).textContent = value);
  const nota = view.querySelector("[data-nota]");
  for (const key of ["total", "today", "month", "last"]) set(key, "—");
  obterCodigoCap().then((cap) => { view.querySelector('[data-summary="cap"]').textContent = cap; });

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
    row.insertCell().textContent = r.numeroInscricao;
    row.cells[0].className = "table__num";
    row.insertCell().textContent = r.nomeCompleto;
    row.insertCell().textContent = fmtDataCurta(new Date(`${r.dataRegisto}T00:00:00`));
  }
  nota.textContent = painel.total ? "" : "Ainda não há inscritos registados.";
  nota.hidden = painel.total > 0;
}
