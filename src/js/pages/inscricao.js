import { calcularIdade, validarCadastro, validarFotografia, validarBi, validarNascimento, MAIORIDADE, CAMPOS_POR_PASSO, passoDoCampo } from "../utils/validacoes.js";
import { renderResultado } from "./inscricao-resultado.js";
import { dadosDoInscrito, registoConfirmado, campoDoErro } from "../utils/registo.js";
import { cadastrarInscrito, obterConfiguracao, CADASTRO_INCERTO } from "../services/sistema-nativo.js";
import { dadosDaCap } from "../utils/cap.js";
import { bloquearNavegacao } from "../core/navigation.js";
import { el, fmtData } from "../utils/dom.js";

// Ordem dos campos no ecrã, para focar o primeiro erro.
const ORDEM = Object.values(CAMPOS_POR_PASSO).flat();
const ULTIMO_PASSO = 3;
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
  // Erros que não pertencem a um só campo.
  const erroGeral = el("p", "field__error");
  erroGeral.setAttribute("role", "alert");
  erroGeral.tabIndex = -1;
  erroGeral.hidden = true;
  $(".form__actions").before(erroGeral);
  function mostrarErroGeral(mensagem) {
    erroGeral.textContent = mensagem ?? "";
    erroGeral.hidden = !mensagem;
  }
  const limparErros = () => { ORDEM.forEach((n) => mostrarErro(n, null)); mostrarErroGeral(null); };
  const focar = (nome) => form.querySelector(FOCO[nome] ?? `#${nome}`)?.focus();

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
  $("#foto-frame").addEventListener("click", () => foto.input.click()); // atalho de rato; o botão serve o teclado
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

  // ---- passos ----
  let passo = 1;
  const btnVoltar = $("#btn-voltar");
  function irPara(n, { focar: comFoco = true } = {}) {
    passo = n;
    for (const div of form.querySelectorAll("[data-passo]")) div.hidden = Number(div.dataset.passo) !== n;
    for (const b of form.querySelectorAll(".passos [data-ir]")) {
      const p = Number(b.dataset.ir);
      b.disabled = p >= n; // só se volta atrás; em frente é com «Continuar», que valida
      b.classList.toggle("is-feito", p < n);
      if (p === n) b.setAttribute("aria-current", "step"); else b.removeAttribute("aria-current");
    }
    btnVoltar.hidden = n === 1;
    btnCadastrar.textContent = n === ULTIMO_PASSO ? "Cadastrar" : "Continuar";
    if (n === ULTIMO_PASSO) renderRevisao();
    if (comFoco) {
      form.querySelector(`[data-passo="${n}"] h2`).focus({ preventScroll: true });
      window.scrollTo({ top: 0 });
    }
  }
  form.addEventListener("click", (e) => {
    const b = e.target.closest("[data-ir]");
    if (b) irPara(Number(b.dataset.ir));
  });
  btnVoltar.addEventListener("click", () => irPara(passo - 1));

  const recolher = () => ({
    nome: campo("nome").value, fotografia: foto.input.files[0] ?? null, nascimento: valorNascimento(), estudante: estudante(),
    classe: campo("classe").value, escola: campo("escola").value, profissao: campo("profissao").value, morada: campo("morada").value,
    telefone: campo("telefone").value, telefoneAlt: campo("telefoneAlt").value, responsavel: campo("responsavel").value, bi: bi.input.files[0] ?? null,
  });

  function renderRevisao() {
    const d = dadosDoInscrito(recolher());
    const grupo = (titulo, destino, pares) => {
      const g = el("div", "revisao__grupo");
      const topo = el("div", "revisao__topo");
      const alterar = el("button", "btn btn--ghost", "Alterar");
      alterar.type = "button";
      alterar.dataset.ir = destino;
      alterar.setAttribute("aria-label", `Alterar: ${titulo}`);
      topo.append(el("h3", "", titulo), alterar);
      const dl = el("dl");
      for (const [rotulo, valor] of pares) {
        const bloco = el("div");
        bloco.append(el("dt", "", rotulo), el("dd", "", valor || "—"));
        dl.append(bloco);
      }
      g.append(topo, dl);
      return g;
    };
    const dados = el("div");
    dados.append(
      grupo("Pessoa", 1, [
        ["Nome completo", d.nomeCompleto],
        ["Data de nascimento", `${fmtData(new Date(`${d.dataNascimento}T00:00:00`))} (${$("#idade").value})`],
        ["É estudante?", d.estudante ? "Sim" : "Não"],
        ...(d.estudante ? [["Classe escolar", d.classeEscolar], ["Escola", d.escola]] : []),
      ]),
      grupo("Contactos e morada", 2, [
        ["Telefone principal", d.telefonePrincipal],
        ["Telefone alternativo", d.telefoneAlternativo],
        ...(d.telefoneResponsavel ? [["Telefone do responsável", d.telefoneResponsavel]] : []),
        ["Profissão", d.profissao],
        ["Morada", d.morada],
      ])
    );
    $("#revisao").replaceChildren(Object.assign(el("img"), { src: fotoUrl, alt: "Fotografia escolhida" }), dados);
  }

  // Ao sair de um campo preenchido, avisa logo; um erro à vista desaparece assim que é corrigido.
  const erroDoCampo = (nome) => validarCadastro(recolher())[nome];
  form.addEventListener("focusout", ({ target }) => {
    if (ORDEM.includes(target.name) && target.matches("input:not([type=file]):not([type=radio])") && (target.value.trim() || target.validity.badInput)) mostrarErro(target.name, erroDoCampo(target.name));
  });
  form.addEventListener("input", ({ target }) => {
    if (ORDEM.includes(target.name) && target.type !== "file" && !$(`[data-error="${target.name}"]`).hidden && !erroDoCampo(target.name)) mostrarErro(target.name, null);
  });

  // ---- limpar ----
  const dialogo = $("#dlg-limpar");
  const preenchido = () => [...new FormData(form).values()].some((v) => (v instanceof File ? v.size > 0 : String(v).trim() !== ""));
  function repor() {
    form.reset();
    limparErros();
    btnCadastrar.disabled = false;
    atualizarFoto(); atualizarBi(); atualizarIdade(); atualizarEstudante();
    irPara(1, { focar: false });
  }
  $("#btn-limpar").addEventListener("click", () => (preenchido() ? dialogo.showModal() : repor()));
  dialogo.addEventListener("close", () => { if (dialogo.returnValue === "limpar") repor(); dialogo.returnValue = ""; });

  // ---- cadastrar ----
  const btnCadastrar = $('.form__actions [type="submit"]');
  let aGravar = false;
  function ocupar(sim) {
    aGravar = sim;
    bloquearNavegacao(sim);
    form.inert = sim;
    void form.offsetWidth; // o WebKit só volta a aceitar `focus()` depois de recalcular o `inert`
    btnCadastrar.disabled = sim;
    btnCadastrar.textContent = sim ? "A registar…" : "Cadastrar";
    $("#btn-limpar").disabled = btnVoltar.disabled = sim;
  }
  function mostrarFalha(erro) {
    const nome = erro.tipo === "validacao" ? campoDoErro(erro.codigo) : null;
    if (nome) {
      if (passoDoCampo(nome) !== passo) irPara(passoDoCampo(nome));
      mostrarErro(nome, erro.message);
      focar(nome);
      return;
    }
    const ficheiros = erro.tipo === "validacao" && erro.codigo.startsWith("DOC_");
    mostrarErroGeral(ficheiros ? `${erro.message} Verifique a fotografia e o BI.` : erro.message);
    // Pode já estar registado: só um formulário limpo volta a permitir cadastrar.
    if (erro.codigo === CADASTRO_INCERTO) btnCadastrar.disabled = true;
    erroGeral.focus();
  }

  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (aGravar || btnCadastrar.disabled) return;
    mostrarErroGeral(null);
    const dados = recolher();
    const erros = validarCadastro(dados);
    // Antes do último passo só contam os campos já vistos.
    const vistos = ORDEM.filter((n) => passoDoCampo(n) <= passo);
    vistos.forEach((n) => mostrarErro(n, erros[n]));
    const primeiro = vistos.find((n) => erros[n]);
    if (primeiro) {
      if (passoDoCampo(primeiro) !== passo) irPara(passoDoCampo(primeiro));
      focar(primeiro);
      return;
    }
    if (passo < ULTIMO_PASSO) {
      irPara(passo + 1);
      return;
    }

    const inscrito = dadosDoInscrito(dados);
    let confirmacao;
    ocupar(true);
    try {
      confirmacao = await cadastrarInscrito(inscrito, dados.fotografia, dados.bi);
    } catch (erro) {
      ocupar(false);
      mostrarFalha(erro);
      return;
    }
    // O cadastro já está gravado: uma falha aqui não pode esconder o resultado.
    const unidade = await obterConfiguracao().then((itens) => dadosDaCap(itens).cap, () => ({}));
    ocupar(false);

    form.hidden = true;
    resultado.hidden = false;
    renderResultado(resultado, registoConfirmado(inscrito, confirmacao), { fotografiaUrl: fotoUrl, unidade }, () => {
      resultado.hidden = true;
      resultado.replaceChildren();
      repor();
      form.hidden = false;
    });
    resultado.scrollIntoView();
  });

  repor();

  // Sem resposta da base de dados mostra-se o formulário: o Rust recusa o cadastro com o motivo.
  obterConfiguracao().then((itens) => dadosDaCap(itens).completa, () => true).then((completa) => {
    form.hidden = !completa;
    $("#cap-em-falta").hidden = completa;
  });
}
