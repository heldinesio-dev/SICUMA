import { el } from "../utils/dom.js";
import { criarComprovativo } from "./comprovativo.js";
import { imprimir } from "./impressao.js";

/** Pré-visualização A4 com acções. `accoesExtra` são botões adicionais da página que o usa. */
export function renderVisualizador(container, registo, opcoes = {}, accoesExtra = []) {
  const folha = criarComprovativo(registo, opcoes);

  const nota = el("span", "comp-barra__nota", "Na janela que se abre, escolha guardar como PDF.");
  nota.setAttribute("role", "status");
  const btnPdf = el("button", "btn btn--primary", "Salvar PDF");
  btnPdf.type = "button";
  btnPdf.addEventListener("click", async () => {
    try {
      await imprimir(folha);
    } catch (erro) {
      console.error("[SICUMA] Falha ao abrir a janela de impressão:", erro);
      nota.textContent = "Não foi possível abrir a janela para guardar o PDF. O cadastro não é afectado.";
    }
  });

  const barra = el("div", "comp-barra");
  barra.append(nota, btnPdf, ...accoesExtra);

  const palco = el("div", "comp-palco");
  palco.append(folha);
  container.replaceChildren(barra, palco);
  return folha;
}
