// Validações puras (sem DOM) do cadastro. Idade e maioridade calculam-se sempre a partir da data de nascimento.
export const MAIORIDADE = 18;
const TIPOS_IMAGEM = ["image/jpeg", "image/png", "image/webp"];
// Os mesmos limites do Rust (documentos/mod.rs), que volta a verificá-los.
const LIMITE_FOTOGRAFIA_MIB = 3;
const LIMITE_BI_MIB = 4;

function validarTamanho(file, limiteMib) {
  if (file.size === 0) return "O ficheiro está vazio.";
  return file.size > limiteMib * 1024 * 1024 ? `O ficheiro excede o limite de ${limiteMib} MiB.` : null;
}

export function parseData(iso) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(iso ?? "")) return null;
  const [y, m, d] = iso.split("-").map(Number);
  const data = new Date(y, m - 1, d);
  const coerente = data.getFullYear() === y && data.getMonth() === m - 1 && data.getDate() === d;
  return coerente ? data : null;
}

export function calcularIdade(iso, ref = new Date()) {
  const nasc = parseData(iso);
  if (!nasc) return null;
  const antesDoAniversario =
    ref.getMonth() < nasc.getMonth() || (ref.getMonth() === nasc.getMonth() && ref.getDate() < nasc.getDate());
  return ref.getFullYear() - nasc.getFullYear() - (antesDoAniversario ? 1 : 0);
}

export function validarNascimento(iso, ref = new Date()) {
  if (!iso) return "Indique a data de nascimento.";
  const nasc = parseData(iso);
  if (!nasc || nasc.getFullYear() < 1900) return "Data de nascimento inválida.";
  if (nasc > ref) return "A data de nascimento não pode ser futura.";
  return null;
}

export function validarFotografia(file) {
  if (!file) return "Seleccione uma fotografia.";
  return TIPOS_IMAGEM.includes(file.type) ? validarTamanho(file, LIMITE_FOTOGRAFIA_MIB) : "A fotografia deve ser JPG, PNG ou WebP.";
}

export function validarBi(file) {
  if (!file) return "Anexe a cópia do BI em PDF.";
  const pdf = file.type === "application/pdf" || /\.pdf$/i.test(file.name);
  return pdf ? validarTamanho(file, LIMITE_BI_MIB) : "O documento deve estar em formato PDF.";
}

// 9 ou mais dígitos, com apenas + espaço - ( ) como separadores. A mesma regra de `telefone_valido` (cadastro.rs).
export function validarTelefone(valor) {
  const v = (valor ?? "").trim();
  if (!/^[+\d][\d\s\-()]*$/.test(v) || v.replace(/\D/g, "").length < 9) return "Número de telefone inválido.";
  return null;
}

/** @returns {Record<string,string>} erros por campo; vazio se o cadastro for válido. */
export function validarCadastro(d, ref = new Date()) {
  const erros = {};
  const falha = (campo, msg) => msg && (erros[campo] ??= msg);

  falha("nome", d.nome?.trim() ? null : "Indique o nome completo.");
  falha("fotografia", validarFotografia(d.fotografia));
  const erroNasc = validarNascimento(d.nascimento, ref);
  falha("nascimento", erroNasc);
  if (!["sim", "nao"].includes(d.estudante)) falha("estudante", "Indique se é estudante.");

  if (d.estudante === "sim") {
    falha("classe", d.classe?.trim() ? null : "Indique a classe escolar.");
    falha("escola", d.escola?.trim() ? null : "Indique a escola.");
  }

  falha("telefone", d.telefone?.trim() ? validarTelefone(d.telefone) : "Indique o telefone principal.");
  if (d.telefoneAlt?.trim()) falha("telefoneAlt", validarTelefone(d.telefoneAlt));

  const idade = erroNasc ? null : calcularIdade(d.nascimento, ref);
  if (idade !== null && idade < MAIORIDADE) {
    falha("responsavel", d.responsavel?.trim() ? validarTelefone(d.responsavel) : "Indique o telefone do responsável.");
  }

  falha("bi", validarBi(d.bi));
  return erros;
}

/** Campos de cada passo do cadastro, pela ordem do ecrã (a do foco no primeiro erro). */
export const CAMPOS_POR_PASSO = {
  1: ["fotografia", "nome", "nascimento", "estudante", "classe", "escola"],
  2: ["telefone", "telefoneAlt", "responsavel"],
  3: ["bi"],
};
export const passoDoCampo = (campo) => Number(Object.keys(CAMPOS_POR_PASSO).find((p) => CAMPOS_POR_PASSO[p].includes(campo)));
