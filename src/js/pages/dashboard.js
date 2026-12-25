// Dados de demonstração; serão substituídos pela base de dados (Tauri/SQLite) numa etapa futura.
const demo = {
  total: 1248,
  today: 7,
  month: 132,
  last: "14:32",
  lastNote: "Hoje · Maria João António",
  recent: [
    ["EX-0248", "Maria João António", "18/12/2026"],
    ["EX-0247", "João Manuel da Silva", "18/12/2026"],
    ["EX-0246", "Isabel Fernandes", "18/12/2026"],
    ["EX-0245", "Pedro Augusto Kiala", "17/12/2026"],
    ["EX-0244", "Ana Paula Gomes", "17/12/2026"],
  ],
};

import { demoContext } from "../core/context.js";

const fmt = new Intl.NumberFormat("pt-AO");

export function init(root) {
  const set = (key, value) => (root.querySelector(`[data-stat="${key}"]`).textContent = value);
  set("total", fmt.format(demo.total));
  set("today", fmt.format(demo.today));
  set("month", fmt.format(demo.month));
  set("last", demo.last);
  set("lastNote", demo.lastNote);

  root.querySelector('[data-summary="cap"]').textContent = demoContext.cap;
  root.querySelector('[data-summary="role"]').textContent = demoContext.role;

  const body = root.querySelector("[data-recent]");
  for (const [num, name, date] of demo.recent) {
    const row = body.insertRow();
    row.insertCell().textContent = num;
    row.cells[0].className = "table__num";
    row.insertCell().textContent = name;
    row.insertCell().textContent = date;
  }
}
