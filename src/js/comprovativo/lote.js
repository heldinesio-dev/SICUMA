import { carregarInscrito } from "./carregar.js";
import { criarComprovativo } from "./comprovativo.js";

// Moldura do comprovativo (34 × 45 mm) a 300 pontos por polegada.
const LARGURA = 402;
const ALTURA = 532;

/** Cópia da fotografia no tamanho em que é impressa, com o mesmo corte do ecrã (`object-fit: cover`).
 *  O original não muda. */
async function reduzirFotografia(blob) {
  const url = URL.createObjectURL(blob);
  try {
    // `Image`, e não `createImageBitmap`: respeita a orientação gravada pela câmara.
    const img = new Image();
    img.src = url;
    await img.decode();
    const escala = Math.max(LARGURA / img.naturalWidth, ALTURA / img.naturalHeight);
    const [corteL, corteA] = [LARGURA / escala, ALTURA / escala];
    const saida = Math.min(1, escala); // uma fotografia pequena não se amplia
    const tela = document.createElement("canvas");
    tela.width = Math.round(corteL * saida);
    tela.height = Math.round(corteA * saida);
    const ctx = tela.getContext("2d");
    ctx.fillStyle = "#fff"; // o JPEG não tem transparência
    ctx.fillRect(0, 0, tela.width, tela.height);
    ctx.drawImage(img, (img.naturalWidth - corteL) / 2, (img.naturalHeight - corteA) / 2, corteL, corteA, 0, 0, tela.width, tela.height);
    return await new Promise((ok, falha) => tela.toBlob((b) => (b ? ok(b) : falha(new Error("toBlob"))), "image/jpeg", 0.85));
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** Um item de cada vez, para não ter muitas fotografias originais em memória. Devolve null se for cancelado. */
export async function emSerie(lista, preparar, { sinal, aoProgredir }) {
  const feitos = [];
  for (const item of lista) {
    if (sinal.aborted) return null;
    aoProgredir(feitos.length + 1, lista.length);
    feitos.push(await preparar(item));
  }
  return sinal.aborted ? null : feitos;
}

/** Comprovativos de vários inscritos. `semFotografia`: números dos que não a puderam mostrar.
 *  Chamar `libertar` depois de imprimir. Devolve null se for cancelado; rejeita se uma ficha falhar. */
export async function prepararLote(inscritos, opcoes) {
  const urls = [];
  const libertar = () => urls.splice(0).forEach((u) => URL.revokeObjectURL(u));
  const semFotografia = [];
  try {
    const folhas = await emSerie(inscritos, async ({ id }) => {
      const { registo, unidade, fotografia } = await carregarInscrito(id);
      const reduzida = fotografia && (await reduzirFotografia(fotografia).catch(() => null));
      if (reduzida) urls.push(URL.createObjectURL(reduzida));
      else semFotografia.push(registo.numeroInscricao);
      return criarComprovativo(registo, { unidade, fotografiaUrl: reduzida ? urls.at(-1) : null });
    }, opcoes);
    if (!folhas) libertar();
    return folhas && { folhas, semFotografia, libertar };
  } catch (erro) {
    libertar();
    throw erro;
  }
}
