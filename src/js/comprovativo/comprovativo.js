import { el, fmtData } from "../utils/dom.js";
import { parseData, calcularIdade } from "../utils/validacoes.js";

const INSIGNIA = "assets/img/icones/insignia.png";
const LOGO = "assets/img/icones/sicuma_logo.png";
const ENTIDADE = ["República de Angola", "Ministério da República", "Juventude do Movimento Popular de Libertação"];

const imagem = (src, alt, classe) => Object.assign(el("img", classe), { src, alt });
const diaLocal = (iso) => new Date(`${iso}T00:00:00`);

function campo(rotulo, valor) {
  const bloco = el("div", "comp__campo");
  bloco.append(el("dt", "", rotulo), el("dd", "", valor));
  return bloco;
}

/** Cria o documento A4 do comprovativo a partir de um registo (modelo `inscritos`).
 *  `unidade`: dados da CAP (`dadosDaCap`). Só lê dados: não altera nem cria registos. Nunca recebe nem mostra o BI. */
export function criarComprovativo(r, { fotografiaUrl = null, emitidoEm = new Date(), unidade = {} } = {}) {
  const registo = diaLocal(r.dataRegisto);
  const idade = calcularIdade(r.dataNascimento, registo);
  const estudante = r.estudante === "sim";
  const cap = r.numeroInscricao.split("/")[0]; // CAP/ANO/SEQUÊNCIA, garantido pela base de dados
  const da = (campo) => unidade[campo] || "Por configurar"; // inscritos anteriores à configuração da CAP

  const folha = el("article", "comprovativo");
  folha.setAttribute("aria-label", "Comprovativo de Cadastro");

  // A. Cabeçalho institucional
  const cab = el("header", "comp__cab");
  cab.append(imagem(INSIGNIA, "Insígnia da República de Angola", "comp__insignia"), ...ENTIDADE.map((linha) => el("p", "", linha)));
  folha.append(imagem(LOGO, "", "comp__marca"), cab, el("div", "comp__filete"), el("h2", "comp__titulo", "Comprovativo de Cadastro"));

  // B. Identificação do cadastro
  const ident = el("section", "comp__ident");
  ident.setAttribute("aria-label", "Identificação do cadastro");
  const numero = el("div", "comp__ident-num");
  numero.append(el("span", "comp__rotulo", "Número de inscrição"), el("strong", "", r.numeroInscricao));
  const data = el("div");
  data.append(el("span", "comp__rotulo", "Data do cadastro"), el("strong", "", fmtData(registo)));
  const estado = el("div");
  estado.append(el("span", "comp__rotulo", "Estado"), el("strong", "comp__estado", r.estado.toUpperCase()));
  const emissora = el("div", "comp__ident-unidade");
  emissora.append(
    el("span", "comp__rotulo", "Unidade emissora"),
    el("span", "", `Província: ${da("provincia")} · Município/Distrito: ${da("municipio")} · Divisão: ${da("divisao")} · CAP: ${cap}`)
  );
  ident.append(numero, data, estado, emissora);
  folha.append(ident);

  // C. Dados do inscrito (campos opcionais vazios não são apresentados)
  const dados = el("section", "comp__dados");
  dados.setAttribute("aria-label", "Dados do inscrito");
  const foto = el("div", "comp__foto");
  if (fotografiaUrl) foto.append(imagem(fotografiaUrl, `Fotografia de ${r.nomeCompleto}`));
  else foto.append(el("span", "", "Fotografia indisponível"));
  const lista = el("dl", "comp__lista");
  lista.append(
    campo("Nome completo", r.nomeCompleto),
    campo("Data de nascimento", fmtData(parseData(r.dataNascimento))),
    campo("Idade (à data do cadastro)", `${idade} anos`),
    campo("Condição de estudante", estudante ? "Sim" : "Não")
  );
  if (estudante) lista.append(campo("Classe escolar", r.classeEscolar), campo("Escola", r.escola));
  if (r.profissao) lista.append(campo("Profissão", r.profissao));
  if (r.morada) lista.append(campo("Morada", r.morada));
  lista.append(campo("Telefone principal", r.telefonePrincipal));
  dados.append(foto, lista);
  folha.append(dados);

  // D. Declaração institucional (apenas recepção e registo administrativo)
  const declaracao = el("section", "comp__declaracao");
  declaracao.append(
    el("h3", "", "Declaração"),
    el("p", "", `Declara-se que os dados de ${r.nomeCompleto}, com data de nascimento ${fmtData(parseData(r.dataNascimento))}, foram recebidos e registados no Sistema Interno de Cadastramento (SICUMA) pela unidade emissora, com o número de inscrição ${r.numeroInscricao}, em ${fmtData(registo)}.`),
    el("p", "comp__ressalva", "O presente comprovativo atesta apenas a recepção e o registo administrativo dos dados. Não constitui validação jurídica, aprovação nem reconhecimento por qualquer entidade externa."),
    el("p", "comp__lema", "«Aos filhos da Pátria, ela não pede; a Pátria ordena!»")
  );
  folha.append(declaracao);

  // E. Rodapé
  const assinatura = el("div", "comp__assinatura");
  assinatura.append(el("span", "comp__linha"), el("span", "", "Assinatura / validação administrativa"));
  const rodape = el("footer", "comp__rodape");
  const emissao = el("p", "", `Emitido por ${cap}, ${da("responsavel")}, em ${fmtData(emitidoEm)}.`);
  rodape.append(assinatura, emissao, el("p", "comp__sicuma", "SICUMA - Sistema Interno de Cadastramento para Militantes em Angola"));
  folha.append(rodape);

  return folha;
}
