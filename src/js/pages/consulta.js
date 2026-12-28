import { listarInscritos, consultarInscrito, lerFotografia, obterConfiguracao } from "../services/sistema-nativo.js";
import { registoConfirmado } from "../utils/registo.js";
import { dadosDaCap } from "../utils/cap.js";
import { prepararPesquisa, filtrarInscritos, ordenarPorData, paginar } from "../utils/pesquisa.js";
import { el, fmtDataCurta } from "../utils/dom.js";
import { renderDetalhe, renderFichaDialogo, iniciais } from "./consulta-detalhe.js";

// Fora de `init`: a página não é avisada quando se sai dela, por isso liberta-se ao voltar a entrar.
let fotografiaUrl = null;
function trocarFotografia(blob) {
  if (fotografiaUrl) URL.revokeObjectURL(fotografiaUrl);
  fotografiaUrl = blob ? URL.createObjectURL(blob) : null;
}

export async function init(root) {
  trocarFotografia(null);
  const $ = (s) => root.querySelector(s);
  const lista = $("#vista-lista");
  const detalhe = $("#vista-detalhe");
  const estado = { pagina: 1 };
  let inscritos = [];

  const erroDetalhe = el("p", "results__vazio");
  erroDetalhe.setAttribute("role", "alert");
  erroDetalhe.hidden = true;
  $(".results .table").before(erroDetalhe);

  function mostrarMensagem(texto) {
    $("#res-vazio").textContent = texto;
    $("#res-vazio").hidden = !texto;
    $(".results .table").hidden = Boolean(texto);
    $(".pager").hidden = Boolean(texto);
  }

  const filtros = () => ({ termo: $("#termo").value, condicao: root.querySelector('input[name="condicao"]:checked').value, de: $("#de").value, ate: $("#ate").value });

  function renderLista() {
    const resultado = ordenarPorData(filtrarInscritos(inscritos, filtros()), $("#ordem").value);
    const pag = paginar(resultado, estado.pagina);
    estado.pagina = pag.pagina;

    $("#res-total").textContent = `(${pag.total})`;
    if (pag.total > 0) mostrarMensagem("");
    else mostrarMensagem(inscritos.length ? "Nenhum inscrito encontrado para a pesquisa e os filtros seleccionados." : "Ainda não há inscritos registados.");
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
      acao.addEventListener("click", () => abrirDetalhe(r.id, acao));
      const celulas = [pessoa, el("span", "table__num", r.numeroInscricao), fmtDataCurta(new Date(r.dataRegisto + "T00:00:00")), r.estudante === "sim" ? "Sim" : "Não", acao];
      for (const c of celulas) tr.insertCell().append(c);
      return tr;
    }));
  }

  let aAbrir = false;
  async function abrirDetalhe(id, botao) {
    if (aAbrir) return;
    aAbrir = botao.disabled = true;
    erroDetalhe.hidden = true;
    let ficha, unidade;
    let fotografia = null;
    try {
      ficha = await consultarInscrito(id);
      unidade = dadosDaCap(await obterConfiguracao()).cap;
      if (ficha.fotografia === "disponivel") {
        // O estado é uma verificação rápida; só a leitura confirma o conteúdo.
        fotografia = await lerFotografia(id).catch((erro) => {
          ficha.fotografia = erro.codigo === "DOC_INCONSISTENTE" ? "divergente" : "ilegivel";
          return null;
        });
      }
    } catch (erro) {
      erroDetalhe.textContent = erro.message;
      erroDetalhe.hidden = false;
      return;
    } finally {
      aAbrir = botao.disabled = false;
    }
    if (!root.contains(detalhe)) return; // saiu-se da página entretanto
    trocarFotografia(fotografia);
    const r = registoConfirmado(ficha.dados, ficha);
    renderDetalhe(detalhe, r, {
      documentos: ficha,
      fotografiaUrl,
      aoVoltar: () => { detalhe.hidden = true; lista.hidden = false; detalhe.replaceChildren(); $("#dlg-ficha-corpo").replaceChildren(); trocarFotografia(null); },
      aoVerFicha: () => { renderFichaDialogo($("#dlg-ficha-corpo"), r, { fotografiaUrl, unidade }); $("#dlg-ficha").showModal(); },
    });
    lista.hidden = true;
    detalhe.hidden = false;
    window.scrollTo({ top: 0 });
  }

  $("#filtros").addEventListener("submit", (e) => e.preventDefault());
  mostrarMensagem("A carregar…");
  try {
    inscritos = prepararPesquisa(await listarInscritos());
  } catch (erro) {
    if (root.contains(lista)) mostrarMensagem(erro.message);
    return;
  }
  if (!root.contains(lista)) return; // saiu-se da página entretanto

  const refiltrar = () => { estado.pagina = 1; renderLista(); };
  $("#filtros").addEventListener("input", refiltrar);
  $("#btn-limpar-filtros").addEventListener("click", () => { $("#filtros").reset(); refiltrar(); });
  $("#pag-anterior").addEventListener("click", () => { estado.pagina--; renderLista(); });
  $("#pag-seguinte").addEventListener("click", () => { estado.pagina++; renderLista(); });

  renderLista();
}
