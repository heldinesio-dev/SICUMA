import { demoContext } from "../core/context.js";

const $ = (id) => document.querySelector(id);

export function initHeader() {
  $("#header-date").textContent = new Intl.DateTimeFormat("pt-AO", { dateStyle: "long" }).format(new Date());
  $("#header-cap").textContent = demoContext.cap;
  $("#header-role").textContent = demoContext.role;
}

export function setHeaderPage({ title, description }) {
  $("#header-title").textContent = title;
  $("#header-description").textContent = description;
  document.title = `${title} — SICUMA`;
}
