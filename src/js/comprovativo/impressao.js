// Impressão pelo motor do sistema. O PDF local e offline será feito pela camada nativa (Tauri); aqui não há geração de PDF.
export function imprimir(folha) {
  const raiz = Object.assign(document.createElement("div"), { id: "print-root" });
  raiz.append(folha.cloneNode(true)); // só o documento é impresso: o resto da interface fica oculto (ver comprovativo.css)
  document.body.append(raiz);
  document.body.classList.add("is-printing");
  const terminar = () => {
    raiz.remove();
    document.body.classList.remove("is-printing");
    removeEventListener("afterprint", terminar);
  };
  addEventListener("afterprint", terminar);
  window.print();
}
