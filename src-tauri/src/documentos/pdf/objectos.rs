//! Parser PDF orientado a eventos, com avaliação local dos dicionários.
//!
//! Cada valor é lido e contado no orçamento (L1 por objecto, G1 global) e descartado logo a seguir.
//! Nenhuma árvore é materializada: um dicionário devolve ao pai apenas um `InfoDic` com as marcas
//! tipadas de que a política e a estrutura precisam. A avaliação (regras A1–A9 locais) acontece
//! quando o dicionário FECHA, por isso a ordem das chaves não altera o resultado. As referências
//! em posições relevantes vão para a tabela de referências de contexto (G3).

use super::lexico::{self, Lexico, Nome, Token};
use super::politica::{motivo_accao, motivo_anotacao, Papel, RefContexto, MOTIVO_JS};
use super::{limites, Falha, Orcamento};

/// Papel que o pai atribui ao valor que está a ser lido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Contexto {
    Nenhum,
    /// Posição de acção certa (`/A`, `/OpenAction`).
    Accao,
    /// `/Next`: só é acção se o dicionário que o contém for uma acção (decidido ao fechar o pai).
    AccaoCondicional,
    /// Dicionário de gatilhos (`/AA`).
    Gatilhos,
    /// Valor de um dicionário de gatilhos: posição de acção certa.
    ValorGatilho,
    /// Array `/Annots`.
    Annots,
    /// Membro de um array `/Annots`: contexto de anotação.
    MembroAnnots,
    /// Valor de `/FS`: especificação de ficheiro.
    Fs,
    /// Array no topo de um objecto: o papel só é conhecido na resolução.
    ListaTopo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Comprimento {
    Directo(i64),
    Indirecto(u32, u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Filtro {
    #[default]
    Nenhum,
    Flate,
    /// Outro filtro, cadeia de filtros ou valor inválido: não suportado nas streams estruturais.
    NaoSuportado,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Parametros {
    pub predictor: i64,
    pub colors: i64,
    pub bpc: i64,
    pub columns: i64,
    pub invalidos: bool,
}

impl Default for Parametros {
    fn default() -> Self {
        Self {
            predictor: 1,
            colors: 1,
            bpc: 8,
            columns: 1,
            invalidos: false,
        }
    }
}

/// Campos estruturais tipados (streams, XRef, trailers). `/W` e `/Index` são intervalos de bytes.
#[derive(Debug, Clone, Default)]
pub(super) struct Campos {
    pub length: Option<Comprimento>,
    pub filtro: Filtro,
    pub parametros: Parametros,
    pub n: Option<i64>,
    pub first: Option<i64>,
    pub size: Option<i64>,
    pub prev: Option<i64>,
    pub root: Option<(u32, u16)>,
    pub encrypt: bool,
    pub xrefstm: Option<i64>,
    pub w: Option<(usize, usize)>,
    pub index: Option<(usize, usize)>,
}

/// Resumo de um dicionário fechado.
#[derive(Debug, Default)]
pub(super) struct InfoDic {
    pub tipo: Option<Nome>,
    pub e_accao: bool,
    pub tem_ef: bool,
    pub chave_javascript: bool,
    pub chave_embeddedfiles: bool,
    pub chave_xfa: bool,
    /// `/Names` em linha com `/JavaScript` ou `/EmbeddedFiles`; `/AcroForm` em linha com `/XFA`
    /// (só contam se este dicionário for o catálogo).
    pub names_js: bool,
    pub names_ef: bool,
    pub acroform_xfa: bool,
    /// Como dicionário de gatilhos: tem pelo menos um valor em linha que é uma acção.
    pub aa_com_accao: bool,
    /// Motivo (A1/A2, incluindo a cadeia `/Next` em linha) se estiver numa posição de acção.
    pub perigo_accao: Option<Falha>,
    /// Motivo A9 se estiver num contexto de anotação.
    pub perigo_anot: Option<Falha>,
    /// Referências condicionais, válidas só se o dicionário vier a ser acção / catálogo / gatilhos.
    pub refs_se_accao: Vec<RefContexto>,
    pub refs_se_catalogo: Vec<RefContexto>,
    pub refs_se_gatilhos: Vec<RefContexto>,
    pub campos: Campos,
    // marcas locais
    subtipo: Option<Nome>,
    s: Option<Nome>,
    tem_s_ref: bool,
    tem_rect: bool,
    tem_js: bool,
    perigo_next: Option<Falha>,
}

/// Resumo de um array fechado.
#[derive(Debug, Default)]
pub(super) struct InfoLista {
    pub tamanho: usize,
    pub primeiro_nome: Option<Nome>,
    pub primeiro_parametros: Option<Parametros>,
    pub so_nulos: bool,
    /// Membros em linha perigosos se a lista for uma cadeia de acções ou um array `/Annots`.
    pub perigo_accao: Option<Falha>,
    pub perigo_anot: Option<Falha>,
    /// Referências dos membros (só recolhidas quando o papel da lista o exige).
    pub membros: Vec<(u32, u16)>,
    /// Referências condicionais dos dicionários membros (se a lista for uma cadeia de acções).
    pub refs_se_accao: Vec<RefContexto>,
}

#[derive(Debug)]
pub(super) enum Info {
    Nulo,
    Inteiro(i64),
    Nome(Nome),
    Ref(u32, u16),
    Dic(Box<InfoDic>),
    Lista(Box<InfoLista>),
    Outro,
}

pub(super) struct Parser<'a, 'e> {
    pub lex: Lexico<'a>,
    orc: &'e mut Orcamento,
    /// Referências absolutas (processadas sempre na resolução).
    refs: &'e mut Vec<RefContexto>,
    /// Primeiro conteúdo activo detectado localmente.
    achado: &'e mut Option<Falha>,
}

impl<'a, 'e> Parser<'a, 'e> {
    pub fn new(
        lex: Lexico<'a>,
        orc: &'e mut Orcamento,
        refs: &'e mut Vec<RefContexto>,
        achado: &'e mut Option<Falha>,
    ) -> Self {
        Self {
            lex,
            orc,
            refs,
            achado,
        }
    }

    fn achar(&mut self, motivo: Falha) {
        self.achado.get_or_insert(motivo);
    }

    fn ref_absoluta(&mut self, papel: Papel, (alvo, ger): (u32, u16)) -> Result<(), Falha> {
        let r = self.orc.nova_ref(papel, alvo, ger)?;
        self.refs.push(r);
        Ok(())
    }

    /// Valor no topo de um objecto (ou de um trailer). Profundidade 0.
    pub fn valor_topo(&mut self) -> Result<Info, Falha> {
        let t = self.lex.proximo()?.ok_or("objecto PDF truncado")?;
        self.valor(t, Contexto::ListaTopo, 0)
    }

    /// Valor a partir de um token já lido. Os contentores abertos aumentam a profundidade.
    fn valor(&mut self, t: Token<'a>, ctx: Contexto, prof: usize) -> Result<Info, Falha> {
        self.orc.no()?;
        Ok(match t {
            Token::Inteiro(n) => match self.referencia()? {
                Some(g) => {
                    let num = u32::try_from(n).map_err(|_| "referência PDF inválida")?;
                    let ger = u16::try_from(g).map_err(|_| "referência PDF inválida")?;
                    Info::Ref(num, ger)
                }
                None => Info::Inteiro(n),
            },
            Token::Nome(n) => Info::Nome(n),
            Token::Palavra(b"null") => Info::Nulo,
            Token::Real | Token::Texto | Token::Palavra(b"true") | Token::Palavra(b"false") => {
                Info::Outro
            }
            Token::AbreDic => Info::Dic(Box::new(self.dicionario(dic_ctx(ctx), prof + 1)?)),
            Token::AbreLista => Info::Lista(Box::new(self.lista(ctx, prof + 1)?)),
            _ => return Err("valor PDF inválido"),
        })
    }

    /// Depois de um inteiro: se seguem `g R`, consome-os e devolve `g`. A decisão é tomada pelos
    /// bytes (dígito a seguir; `R` isolado depois do segundo inteiro), sem reler tokens à toa.
    fn referencia(&mut self) -> Result<Option<i64>, Falha> {
        let mut l = self.lex.clone();
        l.saltar_espacos();
        if !l.byte().is_some_and(|c| c.is_ascii_digit()) {
            return Ok(None);
        }
        let Some(Token::Inteiro(g)) = l.proximo()? else {
            return Ok(None);
        };
        l.saltar_espacos();
        if l.byte() == Some(b'R') && l.byte_em(1).map_or(true, |c| !lexico::e_regular(c)) {
            l.pos += 1;
            self.lex = l;
            return Ok(Some(g));
        }
        Ok(None)
    }

    fn proximo_obrigatorio(&mut self) -> Result<Token<'a>, Falha> {
        self.lex.proximo()?.ok_or("estrutura PDF truncada")
    }

    fn dicionario(&mut self, ctx: Contexto, prof: usize) -> Result<InfoDic, Falha> {
        if prof > limites::PROFUNDIDADE {
            return Err("profundidade máxima de aninhamento excedida");
        }
        let mut d = InfoDic::default();
        loop {
            let chave = match self.proximo_obrigatorio()? {
                Token::FechaDic => break,
                Token::Nome(n) => n,
                _ => return Err("chave de dicionário PDF inválida"),
            };
            let filho_ctx = match chave {
                _ if ctx == Contexto::Gatilhos => Contexto::ValorGatilho,
                Nome::A | Nome::OpenAction => Contexto::Accao,
                Nome::Next => Contexto::AccaoCondicional,
                Nome::AA => Contexto::Gatilhos,
                Nome::Annots => Contexto::Annots,
                Nome::FS => Contexto::Fs,
                _ => Contexto::Nenhum,
            };
            self.lex.saltar_espacos();
            let inicio = self.lex.pos;
            let t = self.proximo_obrigatorio()?;
            let v = self.valor(t, filho_ctx, prof)?;
            let intervalo = (inicio, self.lex.pos);
            // No topo de um objecto o papel de gatilhos só se sabe na resolução: guardam-se as
            // referências e as acções em linha das chaves de gatilho, como condicionais.
            let topo = prof == 1 && ctx == Contexto::Nenhum;
            self.registar_chave(&mut d, ctx, topo, chave, v, intervalo)?;
        }
        self.fechar_dicionario(&mut d, ctx)?;
        Ok(d)
    }

    fn registar_chave(
        &mut self,
        d: &mut InfoDic,
        ctx: Contexto,
        topo: bool,
        chave: Nome,
        v: Info,
        intervalo: (usize, usize),
    ) -> Result<(), Falha> {
        if ctx == Contexto::Gatilhos || (topo && chave == Nome::Gatilho) {
            match &v {
                Info::Dic(f) if f.e_accao => d.aa_com_accao = true,
                Info::Ref(n, g) => {
                    let r = self.orc.nova_ref(Papel::SeGatilhosValor, *n, *g)?;
                    d.refs_se_gatilhos.push(r);
                }
                _ => {}
            }
        }
        match (chave, v) {
            (Nome::Type, Info::Nome(n)) => d.tipo = Some(n),
            (Nome::Type, Info::Ref(n, g)) => self.ref_absoluta(Papel::TipoIndirecto, (n, g))?,
            (Nome::Subtype, Info::Nome(n)) => d.subtipo = Some(n),
            (Nome::Subtype, Info::Ref(n, g)) => {
                self.ref_absoluta(Papel::SubtipoIndirecto, (n, g))?
            }
            (Nome::S, Info::Nome(n)) => d.s = Some(n),
            (Nome::S, Info::Ref(n, g)) => {
                d.tem_s_ref = true;
                let r = self.orc.nova_ref(Papel::SeAccaoS, n, g)?;
                d.refs_se_accao.push(r);
            }
            (Nome::Rect, _) => d.tem_rect = true,
            (Nome::EF, _) => d.tem_ef = true,
            (Nome::JS, _) => d.tem_js = true,
            (Nome::JavaScript, _) => d.chave_javascript = true,
            (Nome::EmbeddedFiles, _) => d.chave_embeddedfiles = true,
            (Nome::Xfa, _) => d.chave_xfa = true,
            // Os dicionários em linha de /A, /OpenAction, /AA e /FS já se avaliaram ao fechar.
            (Nome::A | Nome::OpenAction, Info::Ref(n, g)) => {
                self.ref_absoluta(Papel::Accao, (n, g))?
            }
            (Nome::AA, Info::Ref(n, g)) => self.ref_absoluta(Papel::Gatilhos, (n, g))?,
            (Nome::FS, Info::Ref(n, g)) => self.ref_absoluta(Papel::Fs, (n, g))?,
            (Nome::Annots, Info::Ref(n, g)) => self.ref_absoluta(Papel::Annots, (n, g))?,
            (Nome::Annots, Info::Lista(l)) => {
                for &m in &l.membros {
                    self.ref_absoluta(Papel::MembroAnnots, m)?;
                }
            }
            (Nome::Next, Info::Dic(mut f)) => {
                d.perigo_next = d.perigo_next.or(f.perigo_accao);
                d.refs_se_accao.append(&mut f.refs_se_accao);
            }
            (Nome::Next, Info::Ref(n, g)) => {
                let r = self.orc.nova_ref(Papel::SeAccaoNext, n, g)?;
                d.refs_se_accao.push(r);
            }
            (Nome::Next, Info::Lista(mut l)) => {
                d.perigo_next = d.perigo_next.or(l.perigo_accao);
                d.refs_se_accao.append(&mut l.refs_se_accao);
                for &(n, g) in &l.membros {
                    let r = self.orc.nova_ref(Papel::SeAccaoNext, n, g)?;
                    d.refs_se_accao.push(r);
                }
            }
            (Nome::Names, Info::Dic(f)) => {
                d.names_js |= f.chave_javascript;
                d.names_ef |= f.chave_embeddedfiles;
            }
            (Nome::Names, Info::Ref(n, g)) => {
                let r = self.orc.nova_ref(Papel::SeCatalogoNames, n, g)?;
                d.refs_se_catalogo.push(r);
            }
            (Nome::AcroForm, Info::Dic(f)) => d.acroform_xfa |= f.chave_xfa,
            (Nome::AcroForm, Info::Ref(n, g)) => {
                let r = self.orc.nova_ref(Papel::SeCatalogoAcroForm, n, g)?;
                d.refs_se_catalogo.push(r);
            }
            // campos estruturais
            (Nome::Length, Info::Inteiro(n)) => d.campos.length = Some(Comprimento::Directo(n)),
            (Nome::Length, Info::Ref(n, g)) => d.campos.length = Some(Comprimento::Indirecto(n, g)),
            (Nome::Filter, v) => d.campos.filtro = filtro(&v),
            (Nome::DecodeParms, v) => d.campos.parametros = parametros(&v),
            (Nome::N, Info::Inteiro(n)) => d.campos.n = Some(n),
            (Nome::First, Info::Inteiro(n)) => d.campos.first = Some(n),
            (Nome::Size, Info::Inteiro(n)) => d.campos.size = Some(n),
            (Nome::Prev, Info::Inteiro(n)) => d.campos.prev = Some(n),
            (Nome::XRefStm, Info::Inteiro(n)) => d.campos.xrefstm = Some(n),
            (Nome::Root, Info::Ref(n, g)) => d.campos.root = Some((n, g)),
            (Nome::Encrypt, Info::Nulo) => {}
            (Nome::Encrypt, _) => d.campos.encrypt = true,
            (Nome::W, _) => d.campos.w = Some(intervalo),
            (Nome::Index, _) => d.campos.index = Some(intervalo),
            (Nome::Predictor, Info::Inteiro(n)) => d.campos.parametros.predictor = n,
            (Nome::Colors, Info::Inteiro(n)) => d.campos.parametros.colors = n,
            (Nome::BitsPerComponent, Info::Inteiro(n)) => d.campos.parametros.bpc = n,
            (Nome::Columns, Info::Inteiro(n)) => d.campos.parametros.columns = n,
            (Nome::Predictor | Nome::Colors | Nome::BitsPerComponent | Nome::Columns, _) => {
                d.campos.parametros.invalidos = true
            }
            _ => {}
        }
        Ok(())
    }

    /// Avaliação local, com todas as chaves conhecidas.
    fn fechar_dicionario(&mut self, d: &mut InfoDic, ctx: Contexto) -> Result<(), Falha> {
        d.e_accao = d.s.is_some() || d.tem_s_ref || d.tipo == Some(Nome::Action);
        d.perigo_accao =
            d.s.and_then(motivo_accao)
                .or(d.tem_js.then_some(MOTIVO_JS))
                .or(d.perigo_next);
        d.perigo_anot = d.subtipo.and_then(motivo_anotacao);

        // Acção certa: posição de acção ou /Type /Action auto-declarado.
        if matches!(ctx, Contexto::Accao | Contexto::ValorGatilho) || d.tipo == Some(Nome::Action) {
            if let Some(m) = d.perigo_accao {
                self.achar(m);
            }
            for r in d.refs_se_accao.drain(..) {
                self.refs.push(r.confirmar_accao());
            }
        }
        // A9: anotação perigosa.
        let anotacao = d.tipo == Some(Nome::Annot) || d.tem_rect || ctx == Contexto::MembroAnnots;
        if anotacao {
            if let Some(m) = d.perigo_anot {
                self.achar(m);
            }
        }
        // A8: especificação de ficheiro com ficheiro embutido.
        if d.tem_ef && (d.tipo == Some(Nome::Filespec) || ctx == Contexto::Fs) {
            self.achar("/EF numa especificação de ficheiro (anexo)");
        }
        // A7: ficheiro embutido.
        if d.tipo == Some(Nome::EmbeddedFile) {
            self.achar("/Type /EmbeddedFile (ficheiro embutido)");
        }
        // A3: dicionário de gatilhos com acções.
        if ctx == Contexto::Gatilhos {
            if d.aa_com_accao {
                self.achar("/AA com acção automática");
            }
            for r in d.refs_se_gatilhos.drain(..) {
                self.refs.push(r.confirmar_gatilho());
            }
        }
        Ok(())
    }

    fn lista(&mut self, ctx: Contexto, prof: usize) -> Result<InfoLista, Falha> {
        if prof > limites::PROFUNDIDADE {
            return Err("profundidade máxima de aninhamento excedida");
        }
        let membro_ctx = match ctx {
            Contexto::Annots => Contexto::MembroAnnots,
            Contexto::AccaoCondicional => Contexto::AccaoCondicional,
            _ => Contexto::Nenhum,
        };
        let recolher = matches!(
            ctx,
            Contexto::Annots | Contexto::AccaoCondicional | Contexto::ListaTopo
        );
        let mut l = InfoLista {
            so_nulos: true,
            ..Default::default()
        };
        loop {
            let t = match self.proximo_obrigatorio()? {
                Token::FechaLista => break,
                t => t,
            };
            let v = self.valor(t, membro_ctx, prof)?;
            l.tamanho += 1;
            if !matches!(v, Info::Nulo) {
                l.so_nulos = false;
            }
            match v {
                Info::Nome(n) if l.tamanho == 1 => l.primeiro_nome = Some(n),
                // Contadas em G3 quando passam a referências de contexto.
                Info::Ref(n, g) if recolher => l.membros.push((n, g)),
                Info::Dic(mut f) => {
                    if l.tamanho == 1 {
                        l.primeiro_parametros = Some(f.campos.parametros);
                    }
                    l.perigo_accao = l.perigo_accao.or(f.perigo_accao);
                    l.perigo_anot = l.perigo_anot.or(f.perigo_anot);
                    if recolher {
                        l.refs_se_accao.append(&mut f.refs_se_accao);
                    }
                }
                _ => {}
            }
        }
        Ok(l)
    }
}

/// Um array no topo de um objecto pode vir a ser `/Annots` ou `/Next`; um dicionário no topo
/// não tem papel conhecido até à resolução.
fn dic_ctx(ctx: Contexto) -> Contexto {
    if ctx == Contexto::ListaTopo {
        Contexto::Nenhum
    } else {
        ctx
    }
}

fn filtro(v: &Info) -> Filtro {
    match v {
        Info::Nulo => Filtro::Nenhum,
        Info::Nome(Nome::FlateDecode) => Filtro::Flate,
        Info::Lista(l) if l.tamanho == 0 => Filtro::Nenhum,
        Info::Lista(l) if l.tamanho == 1 && l.primeiro_nome == Some(Nome::FlateDecode) => {
            Filtro::Flate
        }
        _ => Filtro::NaoSuportado,
    }
}

fn parametros(v: &Info) -> Parametros {
    match v {
        Info::Nulo => Parametros::default(),
        Info::Dic(d) => d.campos.parametros,
        Info::Lista(l) if l.tamanho == 0 || (l.tamanho == 1 && l.so_nulos) => Parametros::default(),
        Info::Lista(l) if l.tamanho == 1 => l.primeiro_parametros.unwrap_or(Parametros {
            invalidos: true,
            ..Parametros::default()
        }),
        _ => Parametros {
            invalidos: true,
            ..Parametros::default()
        },
    }
}
