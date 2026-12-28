import { obterConfiguracao, obterEstadoBaseDados, guardarConfiguracaoCap } from "../services/sistema-nativo.js";
import { dadosDaCap, validarCap, campoDoErroCap } from "../utils/cap.js";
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

  let porGuardar = null;
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    if (botao.disabled) return;
    estado.textContent = "";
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
      ? "Os comprovativos passam a mostrar estes dados, incluindo os de inscritos anteriores."
      : `Confirme o código ${cap.codigo}. Depois do primeiro inscrito já não pode ser alterado.`;
    dialogo.returnValue = "";
    dialogo.showModal();
  });

  dialogo.addEventListener("close", async () => {
    if (dialogo.returnValue !== "guardar") return;
    botao.disabled = true;
    try {
      await guardarConfiguracaoCap(porGuardar);
      campo("codigo").value = porGuardar.codigo;
      estado.textContent = "Configuração guardada.";
      actualizarCap();
    } catch (erro) {
      const nome = campoDoErroCap(erro.codigo);
      if (nome) {
        mostrarErro(nome, erro.message);
        campo(nome).focus();
      } else {
        estado.textContent = erro.message;
        estado.focus();
      }
    } finally {
      botao.disabled = false;
    }
  });

  let itens, bd;
  try {
    [itens, bd] = await Promise.all([obterConfiguracao(), obterEstadoBaseDados()]);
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
  form.hidden = false;
}
