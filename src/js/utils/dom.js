export const el = (tag, className, text) => Object.assign(document.createElement(tag), { className: className ?? "", textContent: text ?? "" });
export const fmtData = (d) => new Intl.DateTimeFormat("pt-AO", { dateStyle: "long" }).format(d);
export const fmtDataCurta = (d) => new Intl.DateTimeFormat("pt-AO", { day: "2-digit", month: "2-digit", year: "numeric" }).format(d);
