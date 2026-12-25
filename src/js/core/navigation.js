// Registo de páginas. Para adicionar uma página: criar pages/<x>.html, js/pages/<x>.js (opcional)
// e css/pages/<x>.css (opcional), e acrescentar uma linha aqui.
const routes = {
  consulta: {
    title: "Consultar Inscritos",
    description: "Pesquisar e consultar os registos cadastrados.",
    html: "pages/consulta.html",
    css: "css/pages/consulta.css",
    js: "../pages/consulta.js",
  },
  inscricao: {
    title: "Nova Inscrição",
    description: "Preencha os dados e anexe os documentos para concluir o cadastro.",
    html: "pages/inscricao.html",
    css: "css/pages/inscricao.css",
    js: "../pages/inscricao.js",
  },
  dashboard: {
    title: "Painel Principal",
    description: "Resumo da actividade de inscrições.",
    html: "pages/dashboard.html",
    css: "css/pages/dashboard.css",
    js: "../pages/dashboard.js",
  },
};

const view = document.querySelector("#view");
const listeners = [];

export const isAvailable = (name) => name in routes;
export const onNavigate = (fn) => listeners.push(fn);

export async function navigate(name) {
  const route = routes[name];
  if (!route) return;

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

  view.innerHTML = html;
  page?.init?.(view);
  listeners.forEach((fn) => fn(name, route));
}
