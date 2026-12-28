// Janela de impressão do sistema, onde se guarda em PDF. Em macOS o Tauri substitui `window.print` por
// um command assíncrono, que pode falhar; em Windows é a impressão nativa do WebView2.
export async function imprimir(folha) {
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
  try {
    await window.print();
  } catch (erro) {
    terminar();
    throw erro;
  }
}
