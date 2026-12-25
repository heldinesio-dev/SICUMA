import { inscritosDemo } from "../data/inscritos-demo.js";
import { filtrarInscritos, ordenarPorData, paginar } from "../utils/pesquisa.js";
import { el, fmtDataCurta } from "../utils/dom.js";
import { renderDetalhe, renderFichaDialogo, iniciais } from "./consulta-detalhe.js";

export function init(root) {
  const $ = (s) => root.querySelector(s);
  const lista = $("#vista-lista");
  const detalhe = $("#vista-detalhe");
  const estado = { pagina: 1 };

  const filtros = () => ({ termo: $("#termo").value, condicao: root.querySelector('input[name="condicao"]:checked').value, de: $("#de").value, ate: $("#ate").value });

  function renderLista() {
    const resultado = ordenarPorData(filtrarInscritos(inscritosDemo, filtros()), $("#ordem").value);
    const pag = paginar(resultado, estado.pagina);
    estado.pagina = pag.pagina;

    $("#res-total").textContent = `(${pag.total})`;
    $("#res-vazio").hidden = pag.total > 0;
    $(".results .table").hidden = pag.total === 0;
    $(".pager").hidden = pag.total === 0;
    $("#pag-info").textContent = `Página ${pag.pagina} de ${pag.paginas}`;
    $("#pag-anterior").disabled = pag.pagina <= 1;
    $("#pag-seguinte").disabled = pag.pagina >= pag.paginas;

    const corpo = $("#res-corpo");
    corpo.replaceChildren(...pag.itens.map((r) => {
      const tr = el("tr");
      const pessoa = el("div", "pessoa");
      pessoa.append(Object.assign(el("span", "avatar", iniciais(r.nomeCompleto)), { ariaHidden: "true" }), el("span", "", r.nomeCompleto));
      const acao = el("button", "btn btn--secondary btn--small", "Consultar detalhes");
      acao.type = "button";
      acao.addEventListener("click", () => abrirDetalhe(r));
      const celulas = [pessoa, el("span", "table__num", r.numeroInscricao), fmtDataCurta(new Date(r.dataRegisto + "T00:00:00")), r.estudante === "sim" ? "Sim" : "Não", acao];
      for (const c of celulas) tr.insertCell().append(c);
      return tr;
    }));
  }

  function abrirDetalhe(r) {
    renderDetalhe(detalhe, r, {
      aoVoltar: () => { detalhe.hidden = true; lista.hidden = false; detalhe.replaceChildren(); },
      aoConsultarBi: () => $("#dlg-protegido").showModal(),
      aoVerFicha: () => { renderFichaDialogo($("#dlg-ficha-corpo"), r); $("#dlg-ficha").showModal(); },
    });
    lista.hidden = true;
    detalhe.hidden = false;
    window.scrollTo({ top: 0 });
  }

  const refiltrar = () => { estado.pagina = 1; renderLista(); };
  $("#filtros").addEventListener("input", refiltrar);
  $("#filtros").addEventListener("submit", (e) => e.preventDefault());
  $("#btn-limpar-filtros").addEventListener("click", () => { $("#filtros").reset(); refiltrar(); });
  $("#pag-anterior").addEventListener("click", () => { estado.pagina--; renderLista(); });
  $("#pag-seguinte").addEventListener("click", () => { estado.pagina++; renderLista(); });

  renderLista();
}
