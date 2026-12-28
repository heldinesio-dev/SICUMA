import { el } from "../utils/dom.js";
import { renderVisualizador } from "../comprovativo/visualizador.js";

// Confirmação do cadastro com o comprovativo gerado a partir do registo.
export function renderResultado(container, registo, { fotografiaUrl }, aoNovo) {
  const aviso = el("div", "aviso");
  const texto = el("div");
  texto.append(
    el("strong", "", "Cadastro concluído"),
    el("span", "", `O registo ${registo.numeroInscricao} foi guardado e não pode ser editado.`)
  );
  aviso.append(texto);

  const novo = el("button", "btn btn--secondary", "Novo cadastro");
  novo.type = "button";
  novo.addEventListener("click", aoNovo);

  const visualizador = el("div");
  renderVisualizador(visualizador, registo, { fotografiaUrl }, [novo]);
  container.replaceChildren(aviso, visualizador);
}
