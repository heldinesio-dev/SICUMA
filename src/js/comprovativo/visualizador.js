import { el } from "../utils/dom.js";
import { criarComprovativo } from "./comprovativo.js";
import { imprimir } from "./impressao.js";

/** Pré-visualização A4 com acções. `accoesExtra` são botões adicionais da página que o usa. */
export function renderVisualizador(container, registo, opcoes = {}, accoesExtra = []) {
  const folha = criarComprovativo(registo, opcoes);

  const btnImprimir = el("button", "btn btn--primary", "Imprimir");
  btnImprimir.type = "button";
  btnImprimir.addEventListener("click", () => imprimir(folha));

  const btnPdf = el("button", "btn btn--secondary", "Gerar PDF");
  btnPdf.type = "button";
  btnPdf.setAttribute("aria-disabled", "true");
  btnPdf.title = "Disponível na integração com o Tauri";

  const nota = el("span", "comp-barra__nota", "A geração de PDF local (offline) será integrada com o Tauri.");
  const barra = el("div", "comp-barra");
  barra.append(nota, btnPdf, btnImprimir, ...accoesExtra);

  const palco = el("div", "comp-palco");
  palco.append(folha);
  container.replaceChildren(barra, palco);
  return folha;
}
