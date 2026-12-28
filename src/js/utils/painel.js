import { fmtDataCurta } from "./dom.js";

/** Cartão "Última inscrição": a hora se foi hoje, senão a data; por baixo, o nome. */
export function ultimaInscricao({ ultimaEm, recentes }, agora = new Date()) {
  if (!ultimaEm) return { valor: "—", nota: "" };
  const data = new Date(ultimaEm.replace(" ", "T")); // sem fuso: hora local, como foi gravada
  const hora = ultimaEm.slice(11, 16);
  const nome = recentes[0].nomeCompleto;
  return data.toDateString() === agora.toDateString()
    ? { valor: hora, nota: `Hoje · ${nome}` }
    : { valor: fmtDataCurta(data), nota: `${hora} · ${nome}` };
}
