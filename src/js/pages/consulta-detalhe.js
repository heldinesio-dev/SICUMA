import { el, fmtData } from "../utils/dom.js";
import { parseData, calcularIdade } from "../utils/validacoes.js";
import { renderVisualizador } from "../comprovativo/visualizador.js";

const secao = (titulo, conteudo) => {
  const card = el("section", "card");
  const cab = el("div", "card__header");
  cab.append(el("h2", "", titulo));
  card.append(cab, conteudo);
  return card;
};

const grelha = (pares) => {
  const dl = el("dl", "dl-grid");
  for (const [rotulo, valor] of pares) {
    const bloco = el("div");
    bloco.append(el("dt", "", rotulo), el("dd", "", valor || "—"));
    dl.append(bloco);
  }
  return dl;
};

const iniciais = (nome) => nome.split(/\s+/).filter(Boolean).slice(0, 2).map((p) => p[0]).join("").toUpperCase();

const ESTADO_DOCUMENTO = {
  disponivel: "Disponível",
  nao_registado: "Não registado",
  em_falta: "Ficheiro em falta. Contacte o suporte.",
  divergente: "Ficheiro alterado. Contacte o suporte.",
  ilegivel: "Não foi possível ler o ficheiro. Contacte o suporte.",
};

// Vista só de leitura: não existe nenhum controlo de edição. O BI nunca é carregado, só se mostra o seu estado.
// `documentos`: { fotografia, bi } com os estados do Rust; `fotografiaUrl`: null se a fotografia não pôde ser lida.
export function renderDetalhe(container, r, { documentos, fotografiaUrl, aoVoltar, aoVerFicha }) {
  const nasc = parseData(r.dataNascimento);
  const registo = new Date(r.dataRegisto + "T00:00:00");

  const voltar = el("button", "btn btn--secondary", "← Voltar à lista");
  voltar.type = "button";
  voltar.addEventListener("click", aoVoltar);
  const titulo = el("div", "detalhe__titulo");
  titulo.append(el("h2", "", r.nomeCompleto), el("p", "", r.numeroInscricao));
  const ficha = el("button", "btn btn--primary", "Consultar ficha de inscrição");
  ficha.type = "button";
  ficha.addEventListener("click", aoVerFicha);
  const topo = el("div", "detalhe__topo");
  topo.append(voltar, titulo, ficha);

  const aviso = el("p", "detalhe__aviso", "Registo definitivo: os dados não podem ser editados.");

  const foto = el("div", "detalhe__foto", fotografiaUrl ? "" : "Fotografia indisponível");
  if (fotografiaUrl) foto.append(Object.assign(el("img"), { src: fotografiaUrl, alt: `Fotografia de ${r.nomeCompleto}` }));
  const pessoal = el("div", "detalhe__pessoal");
  pessoal.append(
    foto,
    grelha([
      ["Nome completo", r.nomeCompleto],
      ["Data de nascimento", fmtData(nasc)],
      ["Idade", `${calcularIdade(r.dataNascimento)} anos`],
      ["Condição de estudante", r.estudante === "sim" ? "Sim" : "Não"],
    ])
  );

  const docs = el("ul", "docs");
  const itemFoto = el("li");
  itemFoto.append(el("span", "docs__nome", "Fotografia"), el("span", "docs__estado", ESTADO_DOCUMENTO[documentos.fotografia]));
  const itemBi = el("li");
  itemBi.append(el("span", "docs__nome", "Bilhete de Identidade (PDF)"), el("span", "docs__estado", ESTADO_DOCUMENTO[documentos.bi]));
  docs.append(itemFoto, itemBi);

  const blocos = [
    secao("Dados pessoais", pessoal),
    ...(r.estudante === "sim" ? [secao("Informação escolar", grelha([["Classe escolar", r.classeEscolar], ["Escola", r.escola]]))] : []),
    secao("Informação profissional e residência", grelha([["Profissão", r.profissao], ["Morada", r.morada]])),
    secao("Contactos", grelha([
      ["Telefone principal", r.telefonePrincipal],
      ["Telefone alternativo", r.telefoneAlternativo],
      ...(r.telefoneResponsavel ? [["Telefone do responsável", r.telefoneResponsavel]] : []),
    ])),
    secao("Documentação", docs),
    secao("Informação administrativa do registo", grelha([
      ["Número de inscrição", r.numeroInscricao],
      ["Data de inscrição", fmtData(registo)],
      ["Estado", r.estado],
      ["CAP", r.numeroInscricao.split("/")[0]],
    ])),
  ];
  container.replaceChildren(topo, aviso, ...blocos);
}

export function renderFichaDialogo(corpo, r, opcoes) {
  renderVisualizador(corpo, r, opcoes);
}

export { iniciais };
