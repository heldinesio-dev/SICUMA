export const el = (tag, className, text) => Object.assign(document.createElement(tag), { className: className ?? "", textContent: text ?? "" });
export const fmtData = (d) => new Intl.DateTimeFormat("pt-AO", { dateStyle: "long" }).format(d);
export const fmtDataCurta = (d) => new Intl.DateTimeFormat("pt-AO", { day: "2-digit", month: "2-digit", year: "numeric" }).format(d);

/** Clicar em qualquer ponto da linha faz o mesmo que o seu botão. É só um atalho de rato: o teclado e os
 *  leitores de ecrã usam o botão. Seleccionar texto (por exemplo, para copiar o número) não abre nada. */
export function linhaClicavel(tr, botao) {
  tr.classList.add("linha-clicavel");
  tr.addEventListener("click", (e) => {
    if (!e.target.closest("button") && !String(getSelection())) botao.click();
  });
}
