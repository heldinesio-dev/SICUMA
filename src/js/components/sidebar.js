const items = () => document.querySelectorAll(".sidebar [data-route]");

// Itens sem página registada ficam visíveis mas inactivos.
export function initSidebar(navigate, isAvailable) {
  // Um único listener serve a sidebar e as acções rápidas das páginas.
  document.addEventListener("click", (e) => {
    const btn = e.target.closest("[data-route]");
    if (btn && isAvailable(btn.dataset.route)) navigate(btn.dataset.route);
  });
  markUnavailable(document, isAvailable);
}

export function markUnavailable(root, isAvailable) {
  for (const el of root.querySelectorAll("[data-route]")) {
    if (isAvailable(el.dataset.route)) continue;
    el.setAttribute("aria-disabled", "true");
    el.title = "Disponível numa etapa seguinte";
  }
}

export function setActive(name) {
  for (const item of items()) {
    const active = item.dataset.route === name;
    item.classList.toggle("is-active", active);
    active ? item.setAttribute("aria-current", "page") : item.removeAttribute("aria-current");
  }
}
