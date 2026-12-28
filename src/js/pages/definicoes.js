import {
  obterConfiguracao, obterEstadoBaseDados, guardarConfiguracaoCap,
  obterEstadoAutorizacao, definirCodigoAutorizacao, alterarCodigoAutorizacao,
} from "../services/sistema-nativo.js";
import { dadosDaCap, validarCap, campoDoErroCap, validarCodigoNovo } from "../utils/cap.js";
import { actualizarCap } from "../components/header.js";

export async function init(root) {
  const $ = (s) => root.querySelector(s);
  const form = $("#form-cap");
  const dialogo = $("#dlg-cap");
  const estado = $("#cap-estado");
  const botao = form.querySelector('[type="submit"]');
  const nomes = [...form.querySelectorAll("[data-error]")].map((p) => p.dataset.error); // pela ordem do ecrã
  const campo = (nome) => form.elements[nome];

  function mostrarErro(nome, mensagem) {
    const p = $(`[data-error="${nome}"]`);
    p.textContent = mensagem ?? "";
    p.hidden = !mensagem;
    campo(nome).setAttribute("aria-invalid", mensagem ? "true" : "false");
  }

  function mostrarEstado(p, mensagem, falhou = false) {
    p.textContent = mensagem;
    p.classList.toggle("estado--erro", falhou);
  }

  // Campos fora do formulário da CAP: o erro fica em `#err-<id>`.
  function erroEm(id, mensagem) {
    const p = $(`#err-${id}`);
    p.textContent = mensagem ?? "";
    p.hidden = !mensagem;
    $(`#${id}`).setAttribute("aria-invalid", mensagem ? "true" : "false");
  }

  // ---- dados da CAP ----
  const autorizacao = $("#autorizacao");
  let porGuardar = null;
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    if (botao.disabled) return;
    mostrarEstado(estado, "");
    const cap = Object.fromEntries(nomes.map((n) => [n, campo(n).value.trim()]));
    cap.codigo = cap.codigo.toUpperCase();
    const erros = validarCap(cap);
    nomes.forEach((n) => mostrarErro(n, erros[n]));
    const primeiro = nomes.find((n) => erros[n]);
    if (primeiro) {
      campo(primeiro).focus();
      return;
    }
    porGuardar = cap;
    $("#dlg-cap-texto").textContent = campo("codigo").readOnly
      ? "Estes dados passam a constar dos comprovativos dos próximos inscritos. Os anteriores mantêm os da sua data."
      : `Confirme o código ${cap.codigo}. Depois do primeiro inscrito já não pode ser alterado.`;
    dialogo.showModal();
    autorizacao.focus();
  });

  // O código não fica no ecrã, qualquer que seja a forma de fechar.
  dialogo.addEventListener("close", () => { autorizacao.value = ""; erroEm("autorizacao", null); });
  dialogo.addEventListener("cancel", (e) => { if (botao.disabled) e.preventDefault(); });
  $("#dlg-cap-cancelar").addEventListener("click", () => { if (!botao.disabled) dialogo.close(); });

  $("#form-autorizacao").addEventListener("submit", async (e) => {
    e.preventDefault();
    if (botao.disabled) return;
    if (!autorizacao.value) {
      erroEm("autorizacao", "Indique o código de autorização.");
      autorizacao.focus();
      return;
    }
    erroEm("autorizacao", null);
    botao.disabled = true;
    try {
      await guardarConfiguracaoCap(porGuardar, autorizacao.value);
      dialogo.close();
      campo("codigo").value = porGuardar.codigo;
      mostrarEstado(estado, "Configuração guardada.");
      actualizarCap();
    } catch (erro) {
      if (["AUTORIZACAO_RECUSADA", "AUTORIZACAO_ESPERA"].includes(erro.codigo)) {
        autorizacao.value = "";
        erroEm("autorizacao", erro.message);
        autorizacao.focus();
        return;
      }
      dialogo.close();
      const nome = campoDoErroCap(erro.codigo);
      if (nome) {
        mostrarErro(nome, erro.message);
        campo(nome).focus();
      } else {
        mostrarEstado(estado, erro.message, true);
        estado.focus();
      }
    } finally {
      botao.disabled = false;
    }
  });

  // ---- código de autorização ----
  const formCodigo = $("#form-codigo");
  const botaoCodigo = formCodigo.querySelector('[type="submit"]');
  const estadoCodigo = $("#codigo-estado");
  const [actual, novo, repetido] = ["codigo-actual", "codigo-novo", "codigo-repetido"].map((id) => $(`#${id}`));
  let definido = false;

  function mostrarAutorizacao(situacao) {
    definido = situacao === "definido";
    const invalido = situacao === "invalido";
    $("#aut-invalida").hidden = !invalido;
    form.hidden = !definido && !invalido; // o código define-se antes dos dados
    botao.hidden = botao.disabled = invalido;
    formCodigo.hidden = invalido;
    $("#campo-codigo-actual").hidden = !definido;
    $("#codigo-explicacao").textContent = definido
      ? "Pedido sempre que se guardam os dados da CAP."
      : "Defina-o antes de configurar a CAP. Guarde-o em local seguro: se o esquecer, não é possível recuperá-lo.";
    botaoCodigo.textContent = definido ? "Alterar código" : "Definir código";
  }

  formCodigo.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (botaoCodigo.disabled) return;
    mostrarEstado(estadoCodigo, "");
    const erros = validarCodigoNovo(novo.value, repetido.value);
    const faltaActual = definido && !actual.value;
    erroEm("codigo-actual", faltaActual ? "Indique o código actual." : null);
    erroEm("codigo-novo", erros.novo);
    erroEm("codigo-repetido", erros.repetido);
    const primeiro = faltaActual ? actual : erros.novo ? novo : erros.repetido ? repetido : null;
    if (primeiro) {
      primeiro.focus();
      return;
    }
    botaoCodigo.disabled = true;
    const alterar = definido;
    try {
      await (alterar ? alterarCodigoAutorizacao(actual.value, novo.value) : definirCodigoAutorizacao(novo.value));
      formCodigo.reset();
      mostrarAutorizacao("definido");
      mostrarEstado(estadoCodigo, alterar ? "Código alterado." : "Código definido. Preencha agora os dados da CAP.");
      if (!alterar) campo("codigo").focus();
    } catch (erro) {
      if (alterar && erro.codigo === "AUTORIZACAO_RECUSADA") {
        // Também acontece se a resposta de uma alteração feita se perdeu.
        erroEm("codigo-actual", `${erro.message} Se já o tinha mudado, use o novo.`);
        actual.focus();
      } else {
        mostrarEstado(estadoCodigo, erro.message, true);
        estadoCodigo.focus();
      }
    } finally {
      botaoCodigo.disabled = false;
    }
  });

  let itens, bd, situacao;
  try {
    [itens, bd, situacao] = await Promise.all([obterConfiguracao(), obterEstadoBaseDados(), obterEstadoAutorizacao()]);
  } catch (erro) {
    if (!root.contains(form)) return; // saiu-se da página entretanto
    $("#cap-indisponivel").textContent = erro.message;
    $("#cap-indisponivel").hidden = false;
    return;
  }
  if (!root.contains(form)) return;
  const { cap, completa } = dadosDaCap(itens);
  const bloqueado = bd.totalInscritos > 0;
  // Por configurar, o código fica vazio: o valor inicial da base de dados pode não ser o desta unidade.
  if (!completa && !bloqueado) cap.codigo = "";
  for (const n of nomes) campo(n).value = cap[n];
  if (bloqueado) {
    campo("codigo").readOnly = true;
    campo("codigo").classList.add("input--readonly");
    $("#hint-codigo").textContent = "Já existem inscritos: o código não pode ser alterado.";
  }
  mostrarAutorizacao(situacao);
}
