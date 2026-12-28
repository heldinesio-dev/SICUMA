import { obterCodigoCap } from "../services/sistema-nativo.js";

const $ = (id) => document.querySelector(id);

const fmtDia = new Intl.DateTimeFormat("pt-AO", { dateStyle: "long" });
const fmtHora = new Intl.DateTimeFormat("pt-AO", { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

// A data também: a aplicação pode ficar aberta depois da meia-noite.
function actualizarRelogio() {
  const agora = new Date();
  $("#header-date").textContent = fmtDia.format(agora);
  $("#header-time").textContent = fmtHora.format(agora);
}

export function initHeader() {
  actualizarRelogio();
  setInterval(actualizarRelogio, 1000);
  actualizarCap();
}

export function actualizarCap() {
  obterCodigoCap().then((cap) => { $("#header-cap").textContent = cap; });
}

export function setHeaderPage({ title, description }) {
  $("#header-title").textContent = title;
  $("#header-description").textContent = description;
  document.title = `${title} — SICUMA`;
}
