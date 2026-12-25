import { calcularIdade, validarCadastro, validarFotografia, validarBi, validarNascimento, MAIORIDADE } from "../utils/validacoes.js";
import { renderResultado } from "./inscricao-resultado.js";
import { registoDeFormulario } from "../utils/registo.js";

// Ordem dos campos no ecrã, para focar o primeiro erro.
const ORDEM = ["fotografia", "nome", "nascimento", "estudante", "classe", "escola", "telefone", "telefoneAlt", "responsavel", "bi"];
const FOCO = { fotografia: "#foto-escolher", estudante: 'input[name="estudante"]', bi: "#bi-escolher" };

export function init(root) {
  const $ = (sel) => root.querySelector(sel);
  const form = $("#form-cadastro");
  const resultado = $("#resultado");
  const campo = (nome) => form.elements[nome];
  const estudante = () => form.elements.estudante.value;

  // ---- erros ----
  function mostrarErro(nome, mensagem) {
    const p = $(`[data-error="${nome}"]`);
    p.textContent = mensagem ?? "";
    p.hidden = !mensagem;
    const input = campo(nome);
    if (input?.type) input.setAttribute("aria-invalid", mensagem ? "true" : "false");
  }
  const limparErros = () => ORDEM.forEach((n) => mostrarErro(n, null));

  // ---- ficheiros (fotografia e BI): seleccionar, substituir, remover ----
  let fotoUrl = null;
  const foto = { input: campo("fotografia"), escolher: $("#foto-escolher"), remover: $("#foto-remover") };
  const bi = { input: campo("bi"), escolher: $("#bi-escolher"), remover: $("#bi-remover"), estado: $("#bi-estado") };

  function atualizarFoto() {
    const ficheiro = foto.input.files[0];
    if (fotoUrl) URL.revokeObjectURL(fotoUrl);
    fotoUrl = ficheiro ? URL.createObjectURL(ficheiro) : null;
    const img = $("#foto-preview");
    img.hidden = !fotoUrl;
    if (fotoUrl) img.src = fotoUrl; else img.removeAttribute("src");
    $(".photo__placeholder").style.display = fotoUrl ? "none" : "";
    foto.escolher.textContent = ficheiro ? "Substituir" : "Seleccionar fotografia";
    foto.remover.hidden = !ficheiro;
  }
  function atualizarBi() {
    const ficheiro = bi.input.files[0];
    bi.estado.textContent = ficheiro ? `${ficheiro.name} — seleccionado` : "Nenhum ficheiro seleccionado.";
    bi.estado.classList.toggle("is-set", Boolean(ficheiro));
    bi.escolher.textContent = ficheiro ? "Substituir" : "Seleccionar PDF";
    bi.remover.hidden = !ficheiro;
  }
  function ligarFicheiro(parte, nome, validar, atualizar) {
    parte.escolher.addEventListener("click", () => parte.input.click());
    parte.remover.addEventListener("click", () => { parte.input.value = ""; mostrarErro(nome, null); atualizar(); });
    parte.input.addEventListener("change", () => {
      const erro = parte.input.files[0] ? validar(parte.input.files[0]) : null;
      if (erro) parte.input.value = ""; // ficheiro inválido não fica seleccionado
      mostrarErro(nome, erro);
      atualizar();
    });
  }
  ligarFicheiro(foto, "fotografia", validarFotografia, atualizarFoto);
  ligarFicheiro(bi, "bi", validarBi, atualizarBi);

  // ---- idade e menoridade ----
  const valorNascimento = () => (campo("nascimento").validity.badInput ? "invalido" : campo("nascimento").value);
  function atualizarIdade() {
    const iso = valorNascimento();
    const idade = validarNascimento(iso) ? null : calcularIdade(iso);
    $("#idade").value = idade === null ? "—" : `${idade} ${idade === 1 ? "ano" : "anos"}`;
    const menor = idade !== null && idade < MAIORIDADE;
    $("#campo-responsavel").hidden = !menor;
    if (!menor) { campo("responsavel").value = ""; mostrarErro("responsavel", null); }
  }
  campo("nascimento").addEventListener("input", atualizarIdade);
  campo("nascimento").addEventListener("change", atualizarIdade);

  // ---- condição de estudante ----
  function atualizarEstudante() {
    const sim = estudante() === "sim";
    $("#sec-escolar").hidden = !sim;
    if (!sim) for (const n of ["classe", "escola"]) { campo(n).value = ""; mostrarErro(n, null); }
  }
  form.querySelectorAll('input[name="estudante"]').forEach((r) => r.addEventListener("change", atualizarEstudante));

  // ---- limpar ----
  const dialogo = $("#dlg-limpar");
  const preenchido = () => [...new FormData(form).values()].some((v) => (v instanceof File ? v.size > 0 : String(v).trim() !== ""));
  function repor() {
    form.reset();
    limparErros();
    atualizarFoto(); atualizarBi(); atualizarIdade(); atualizarEstudante();
  }
  $("#btn-limpar").addEventListener("click", () => (preenchido() ? dialogo.showModal() : repor()));
  dialogo.addEventListener("close", () => { if (dialogo.returnValue === "limpar") repor(); dialogo.returnValue = ""; });

  // ---- cadastrar ----
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    const dados = {
      nome: campo("nome").value, fotografia: foto.input.files[0] ?? null, nascimento: valorNascimento(), estudante: estudante(),
      classe: campo("classe").value, escola: campo("escola").value, profissao: campo("profissao").value, morada: campo("morada").value,
      telefone: campo("telefone").value, telefoneAlt: campo("telefoneAlt").value, responsavel: campo("responsavel").value, bi: bi.input.files[0] ?? null,
    };
    const erros = validarCadastro(dados);
    ORDEM.forEach((n) => mostrarErro(n, erros[n]));

    const primeiro = ORDEM.find((n) => erros[n]);
    if (primeiro) {
      (form.querySelector(FOCO[primeiro] ?? `#${primeiro}`))?.focus();
      return;
    }

    form.hidden = true;
    resultado.hidden = false;
    renderResultado(resultado, registoDeFormulario(dados), { fotografiaUrl: fotoUrl }, () => {
      resultado.hidden = true;
      resultado.replaceChildren();
      repor();
      form.hidden = false;
    });
    resultado.scrollIntoView();
  });

  repor();
}
