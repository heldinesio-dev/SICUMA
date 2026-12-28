import { listarInscritos } from "../services/sistema-nativo.js";
import { carregarInscrito } from "../comprovativo/carregar.js";
import { prepararPesquisa, filtrarInscritos, ordenarPorData, paginar } from "../utils/pesquisa.js";
import { el, fmtDataCurta, linhaClicavel } from "../utils/dom.js";
import { renderDetalhe, renderFichaDialogo, iniciais } from "./consulta-detalhe.js";

// Fora de `init`: a página não é avisada quando se sai dela, por isso liberta-se ao voltar a entrar.
let fotografiaUrl = null;
function trocarFotografia(blob) {
  if (fotografiaUrl) URL.revokeObjectURL(fotografiaUrl);
  fotografiaUrl = blob ? URL.createObjectURL(blob) : null;
}

/** `termo`: pesquisa inicial. `inscritoId`: abre logo a ficha desse inscrito. */
export async function init(root, { termo = "", inscritoId = null } = {}) {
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
    const f = filtros();
    const activos = [f.condicao !== "todos", f.de, f.ate].filter(Boolean).length;
    $("#mais-texto").textContent = activos ? `Mais filtros (${activos} em uso)` : "Mais filtros";
    $("#btn-limpar-filtros").hidden = !activos && !f.termo && $("#ordem").value === "recentes";
    const resultado = ordenarPorData(filtrarInscritos(inscritos, f), $("#ordem").value);
    const pag = paginar(resultado, estado.pagina);
    estado.pagina = pag.pagina;

    $("#res-total").textContent = `(${pag.total})`;
    if (pag.total > 0) mostrarMensagem("");
    else mostrarMensagem(inscritos.length ? "Nenhum inscrito encontrado. Verifique o nome ou carregue em «Limpar filtros»." : "Ainda não há inscritos. Registe o primeiro em «Nova Inscrição».");
    $("#pag-info").textContent = `Página ${pag.pagina} de ${pag.paginas}`;
    $("#pag-anterior").disabled = pag.pagina <= 1;
    $("#pag-seguinte").disabled = pag.pagina >= pag.paginas;

    const corpo = $("#res-corpo");
    corpo.replaceChildren(...pag.itens.map((r) => {
      const tr = el("tr");
      const pessoa = el("div", "pessoa");
      pessoa.append(Object.assign(el("span", "avatar", iniciais(r.nomeCompleto)), { ariaHidden: "true" }), el("span", "", r.nomeCompleto));
      const acao = el("button", "btn btn--secondary btn--small", "Abrir");
      acao.setAttribute("aria-label", `Abrir a ficha de ${r.nomeCompleto}`);
      acao.type = "button";
      acao.addEventListener("click", () => abrirDetalhe(r.id, acao));
      const celulas = [pessoa, el("span", "table__num", r.numeroInscricao), fmtDataCurta(new Date(r.dataRegisto + "T00:00:00")), r.estudante === "sim" ? "Sim" : "Não", acao];
      for (const c of celulas) tr.insertCell().append(c);
      linhaClicavel(tr, acao);
      return tr;
    }));
  }

  let aAbrir = false;
  async function abrirDetalhe(id, botao) {
    if (aAbrir) return;
    aAbrir = true;
    if (botao) botao.disabled = true;
    erroDetalhe.hidden = true;
    let ficha, r, unidade, fotografia;
    try {
      ({ ficha, registo: r, unidade, fotografia } = await carregarInscrito(id));
    } catch (erro) {
      erroDetalhe.textContent = erro.message;
      erroDetalhe.hidden = false;
      return;
    } finally {
      aAbrir = false;
      if (botao) botao.disabled = false;
    }
    if (!root.contains(detalhe)) return; // saiu-se da página entretanto
    trocarFotografia(fotografia);
    renderDetalhe(detalhe, r, {
      documentos: ficha,
      fotografiaUrl,
      aoVoltar: () => { detalhe.hidden = true; lista.hidden = false; detalhe.replaceChildren(); $("#dlg-ficha-corpo").replaceChildren(); trocarFotografia(null); (botao?.isConnected ? botao : $("#termo")).focus(); },
      aoVerFicha: () => { renderFichaDialogo($("#dlg-ficha-corpo"), r, { fotografiaUrl, unidade }); $("#dlg-ficha").showModal(); },
    });
    lista.hidden = true;
    detalhe.hidden = false;
    detalhe.querySelector("h2").focus({ preventScroll: true });
    window.scrollTo({ top: 0 });
  }

  $("#filtros").addEventListener("submit", (e) => e.preventDefault());
  $("#termo").value = termo;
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
  $("#btn-limpar-filtros").addEventListener("click", () => { $("#filtros").reset(); refiltrar(); $("#termo").focus(); });
  $("#pag-anterior").addEventListener("click", () => { estado.pagina--; renderLista(); });
  $("#pag-seguinte").addEventListener("click", () => { estado.pagina++; renderLista(); });

  renderLista();
  if (inscritoId !== null) abrirDetalhe(inscritoId);
  else $("#termo").focus();
}
