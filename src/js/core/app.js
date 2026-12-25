import { navigate, isAvailable, onNavigate } from "./navigation.js";
import { initSidebar, setActive, markUnavailable } from "../components/sidebar.js";
import { initHeader, setHeaderPage } from "../components/header.js";
import { obterEstadoSistema, obterEstadoBaseDados } from "../services/sistema-nativo.js";

addEventListener("DOMContentLoaded", () => {
  initSidebar(navigate, isAvailable);
  initHeader();
  onNavigate((name, route) => {
    setActive(name);
    markUnavailable(document.querySelector("#view"), isAvailable);
    setHeaderPage(route);
  });
  navigate("dashboard");

  // Diagnóstico do canal JavaScript–Rust (Etapa 01): só consola, sem efeito visual nem impacto no arranque.
  obterEstadoSistema().then(
    (estado) => console.info("[SICUMA] Estado do sistema:", estado),
    (erro) => console.info("[SICUMA] Canal nativo indisponível:", erro.codigo)
  );
  obterEstadoBaseDados().then(
    (estado) => console.info("[SICUMA] Base de dados:", estado),
    (erro) => console.info("[SICUMA] Base de dados indisponível:", erro.codigo)
  );
});
