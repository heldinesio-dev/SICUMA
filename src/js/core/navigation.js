// Registo de páginas. Para adicionar uma página: criar pages/<x>.html, js/pages/<x>.js (opcional)
// e css/pages/<x>.css (opcional), e acrescentar uma linha aqui.
const routes = {
  consulta: {
    title: "Consultar Inscritos",
    description: "Procure uma pessoa e abra a sua ficha.",
    html: "pages/consulta.html",
    css: "css/pages/consulta.css",
    js: "../pages/consulta.js",
  },
  inscricao: {
    title: "Nova Inscrição",
    description: "Três passos: pessoa, contactos e BI.",
    html: "pages/inscricao.html",
    css: "css/pages/inscricao.css",
    js: "../pages/inscricao.js",
  },
  comprovativos: {
    title: "Comprovativos",
    description: "Escolha o mês para ver e guardar os comprovativos.",
    html: "pages/comprovativos.html",
    css: "css/pages/consulta.css", // a mesma lista, com outros filtros
    js: "../pages/comprovativos.js",
  },
  definicoes: {
    title: "Definições",
    description: "Dados da CAP e código de autorização.",
    html: "pages/definicoes.html",
    css: "css/pages/inscricao.css", // os mesmos componentes de formulário
    js: "../pages/definicoes.js",
  },
  dashboard: {
    title: "Painel Principal",
    description: "Registe uma pessoa ou procure um inscrito.",
    html: "pages/dashboard.html",
    css: "css/pages/dashboard.css",
    js: "../pages/dashboard.js",
  },
};

const view = document.querySelector("#view");
const listeners = [];
let bloqueada = false;

export const isAvailable = (name) => name in routes;
export const onNavigate = (fn) => listeners.push(fn);
/** Impede sair da página enquanto uma gravação decorre: o resultado perder-se-ia. */
export const bloquearNavegacao = (sim) => { bloqueada = sim; };

/** `opcoes`: entregues ao `init` da página, por exemplo o termo a pesquisar. */
export async function navigate(name, opcoes = {}) {
  const route = routes[name];
  if (!route || bloqueada) return;

  const [html, page] = await Promise.all([
    fetch(route.html).then((r) => r.text()),
    route.js ? import(route.js) : null,
  ]);

  document.querySelector("#page-css")?.remove();
  if (route.css) {
    const link = Object.assign(document.createElement("link"), { rel: "stylesheet", href: route.css, id: "page-css" });
    const loaded = new Promise((done) => ((link.onload = done), (link.onerror = done)));
    document.head.append(link);
    await loaded; // evita mostrar a página sem estilos
  }

  if (bloqueada) return; // a gravação começou enquanto a página carregava
  view.innerHTML = html;
  page?.init?.(view, opcoes);
  window.scrollTo({ top: 0 });
  listeners.forEach((fn) => fn(name, route));
}
