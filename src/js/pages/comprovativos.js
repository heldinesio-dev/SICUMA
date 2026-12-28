import { listarInscritos } from "../services/sistema-nativo.js";
import { carregarInscrito } from "../comprovativo/carregar.js";
import { prepararLote } from "../comprovativo/lote.js";
import { imprimir } from "../comprovativo/impressao.js";
import { renderVisualizador } from "../comprovativo/visualizador.js";
import { inscritosDoMes, anosComInscritos, dividirEmPartes, ordenarPorData, paginar } from "../utils/pesquisa.js";
import { el, fmtDataCurta, linhaClicavel } from "../utils/dom.js";

const POR_PAGINA = 25;
const POR_PDF = 100; // acima disto o ficheiro fica pesado e a janela do sistema demora a abrir
const MESES = Array.from({ length: 12 }, (_, m) => {
  const nome = new Intl.DateTimeFormat("pt-AO", { month: "long" }).format(new Date(2026, m, 1));
  return nome[0].toUpperCase() + nome.slice(1);
});

// Fora de `init`: a página não é avisada quando se sai dela, por isso liberta-se ao voltar a entrar.
let fotografiaUrl = null;
function trocarFotografia(blob) {
  if (fotografiaUrl) URL.revokeObjectURL(fotografiaUrl);
  fotografiaUrl = blob ? URL.createObjectURL(blob) : null;
}

export async function init(root) {
  trocarFotografia(null);
  const $ = (s) => root.querySelector(s);
  const vista = $(".consulta");
  const [mes, ano, dialogo] = [$("#mes"), $("#ano"), $("#dlg-comp")];
  const hoje = new Date();
  let inscritos = [];
  let doMes = [];
  let pagina = 1;

  // `type="month"` não existe no WebKit do macOS: duas listas funcionam igual em todos os sistemas.
  const opcao = (valor, texto) => Object.assign(el("option", "", texto), { value: valor });
  mes.append(...MESES.map((nome, m) => opcao(String(m + 1).padStart(2, "0"), nome)));
  mes.selectedIndex = hoje.getMonth();

  function mostrarErro(mensagem) {
    $("#comp-erro").textContent = mensagem ?? "";
    $("#comp-erro").hidden = !mensagem;
  }
  function mostrarMensagem(texto) {
    $("#comp-vazio").textContent = texto;
    $("#comp-vazio").hidden = !texto;
    $(".table").hidden = $(".pager").hidden = Boolean(texto);
  }

  function renderLista() {
    doMes = ordenarPorData(inscritosDoMes(inscritos, ano.value, mes.value), "antigos");
    const pag = paginar(doMes, pagina, POR_PAGINA);
    pagina = pag.pagina;
    $("#comp-mes").textContent = `${MESES[mes.selectedIndex]} de ${ano.value}`;
    $("#comp-total").textContent = `(${pag.total})`;
    mostrarErro(null);
    mostrarMensagem(pag.total ? "" : "Não há inscritos neste mês. Escolha outro mês ou ano.");
    $("#pag-info").textContent = `Página ${pag.pagina} de ${pag.paginas}`;
    $("#pag-anterior").disabled = pag.pagina <= 1;
    $("#pag-seguinte").disabled = pag.pagina >= pag.paginas;
    $("#comp-corpo").replaceChildren(...pag.itens.map((r) => {
      const tr = el("tr");
      const ver = el("button", "btn btn--secondary btn--small", "Ver comprovativo");
      ver.type = "button";
      ver.setAttribute("aria-label", `Ver comprovativo de ${r.nomeCompleto}`);
      ver.addEventListener("click", () => abrir(r.id, ver));
      const celulas = [r.nomeCompleto, el("span", "table__num", r.numeroInscricao), fmtDataCurta(new Date(`${r.dataRegisto}T00:00:00`)), ver];
      for (const c of celulas) tr.insertCell().append(c);
      linhaClicavel(tr, ver);
      return tr;
    }));
  }

  // ---- todos os do mês num só PDF ----
  const parte = $("#lote-parte");
  const dlgLote = $("#dlg-lote");
  const estadoLote = $("#lote-estado");
  let controlo = null; // AbortController enquanto se prepara

  function mostrarEstadoLote(texto) {
    estadoLote.textContent = texto ?? "";
    estadoLote.hidden = !texto;
  }
  function renderPartes() {
    const partes = dividirEmPartes(doMes.length, POR_PDF);
    $("#lote").hidden = !partes.length;
    parte.hidden = partes.length < 2;
    parte.replaceChildren(...partes.map((p, i) => opcao(String(i), `${p.inicio + 1} a ${p.fim}`)));
    $("#lote-salvar").textContent = partes.length > 1 ? "Salvar esta parte em PDF" : "Salvar todos em PDF";
    mostrarEstadoLote(null);
  }
  const escolhidos = () => {
    const { inicio, fim } = dividirEmPartes(doMes.length, POR_PDF)[Number(parte.value)];
    return doMes.slice(inicio, fim);
  };
  function faseLote(aPreparar) {
    $("#lote-aviso").hidden = $("#lote-continuar").hidden = aPreparar;
    $("#lote-progresso").hidden = !aPreparar;
    $("#lote-cancelar").disabled = false;
  }

  $("#lote-salvar").addEventListener("click", () => {
    const n = escolhidos().length;
    $("#dlg-lote-titulo").textContent = n === 1 ? "Salvar 1 comprovativo em PDF?" : `Salvar ${n} comprovativos num só PDF?`;
    faseLote(false);
    dlgLote.showModal();
  });
  const cancelarLote = () => { if (controlo) controlo.abort(); else dlgLote.close(); };
  $("#lote-cancelar").addEventListener("click", cancelarLote);
  dlgLote.addEventListener("cancel", (e) => { e.preventDefault(); if (!$("#lote-cancelar").disabled) cancelarLote(); });

  $("#lote-continuar").addEventListener("click", async () => {
    if (controlo) return;
    controlo = new AbortController();
    mostrarEstadoLote(null);
    mostrarErro(null);
    faseLote(true);
    $("#lote-cancelar").focus();
    try {
      const lote = await prepararLote(escolhidos(), {
        sinal: controlo.signal,
        aoProgredir: (n, total) => {
          Object.assign($("#lote-barra"), { max: total, value: n - 1 });
          $("#lote-texto").textContent = `A preparar ${n} de ${total}`;
        },
      });
      if (!lote) {
        mostrarEstadoLote("Operação cancelada. Nenhum ficheiro foi criado.");
        return;
      }
      $("#lote-texto").textContent = "A abrir a janela do sistema. Escolha guardar como PDF.";
      $("#lote-barra").value = lote.folhas.length;
      $("#lote-cancelar").disabled = true;
      addEventListener("afterprint", lote.libertar, { once: true });
      try {
        await imprimir(lote.folhas);
      } catch (erro) {
        lote.libertar();
        console.error("[SICUMA] Falha ao abrir a janela de impressão:", erro);
        mostrarErro("Não foi possível abrir a janela para guardar o PDF.");
        return;
      }
      mostrarEstadoLote(lote.semFotografia.length ? `Comprovativos sem fotografia, por estar em falta ou alterada: ${lote.semFotografia.join(", ")}.` : null);
    } catch (erro) {
      mostrarErro(`${erro.message} Nenhum ficheiro foi criado.`);
    } finally {
      controlo = null;
      dlgLote.close();
    }
  });

  let aAbrir = false;
  async function abrir(id, botao) {
    if (aAbrir) return;
    aAbrir = botao.disabled = true;
    mostrarErro(null);
    try {
      const { registo, unidade, fotografia } = await carregarInscrito(id);
      if (!root.contains(vista)) return; // saiu-se da página entretanto
      trocarFotografia(fotografia);
      renderVisualizador($("#dlg-comp-corpo"), registo, { fotografiaUrl, unidade });
      dialogo.showModal();
    } catch (erro) {
      if (root.contains(vista)) mostrarErro(erro.message);
    } finally {
      aAbrir = botao.disabled = false;
    }
  }
  dialogo.addEventListener("close", () => $("#dlg-comp-corpo").replaceChildren());

  $("#periodo").addEventListener("submit", (e) => e.preventDefault());
  mostrarMensagem("A carregar…");
  try {
    inscritos = await listarInscritos();
  } catch (erro) {
    if (root.contains(vista)) mostrarMensagem(erro.message);
    return;
  }
  if (!root.contains(vista)) return;

  ano.append(...anosComInscritos(inscritos, hoje.getFullYear()).map((a) => opcao(a, a)));
  ano.value = String(hoje.getFullYear());
  $("#periodo").addEventListener("change", () => { pagina = 1; renderLista(); renderPartes(); });
  $("#pag-anterior").addEventListener("click", () => { pagina--; renderLista(); });
  $("#pag-seguinte").addEventListener("click", () => { pagina++; renderLista(); });
  renderLista();
  renderPartes();
}
