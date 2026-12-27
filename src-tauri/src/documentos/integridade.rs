//! Relatório de integridade entre a BD e o disco (F5). SÓ DE LEITURA.
//!
//! Na BD só há `SELECT`; no disco só `read_dir`, `symlink_metadata` e aberturas de leitura que não
//! seguem symlinks nem reparse points. Nada é apagado, movido ou corrigido. O Mutex da BD fica
//! preso durante toda a verificação (R4): uma gravação a meio não gera falsas anomalias.
//! O relatório só contém caminhos relativos a `documentos/` (nunca absolutos nem conteúdo).

use super::caminhos::{self, NumeroInscricao};
use super::leitura::{examinar, Problema, Registo};
use super::{plataforma, TipoDocumento};
use crate::database::BaseDados;
use crate::errors::ErroBd;
use std::collections::BTreeMap;
use std::fs;

/// Máximo de anomalias listadas (R3); as contagens por tipo são sempre completas.
pub const LIMITE_ANOMALIAS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profundidade {
    /// Metadados, tamanho e assinatura.
    Rapida,
    /// Lê e valida cada ficheiro (como a leitura e a gravação).
    Completa,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TipoAnomalia {
    RegistoSemFicheiro,
    /// Metadados incoerentes com o número de inscrição (só por adulteração da BD).
    RegistoIncoerente,
    FicheiroSemRegisto,
    PastaDesconhecida,
    PastaIncompleta,
    TemporarioAbandonado,
    TamanhoDivergente,
    FormatoDivergente,
    EstruturaInvalida,
    /// Conteúdo diferente do gravado (SHA-256). Só na verificação `Completa`.
    ConteudoDivergente,
    /// Gravado antes da migração 0002: o conteúdo não pode ser confirmado.
    RegistoSemHash,
    LeituraFalhou,
    ElementoNaoRegular,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anomalia {
    pub tipo: TipoAnomalia,
    /// Relativo a `documentos/` (com `/`).
    pub caminho_relativo: String,
    pub inscrito_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct RelatorioIntegridade {
    /// Documentos registados na BD.
    pub registos: u64,
    /// Ficheiros regulares encontrados em `documentos/`.
    pub ficheiros: u64,
    pub contagens: BTreeMap<TipoAnomalia, u64>,
    pub anomalias: Vec<Anomalia>,
    /// A lista foi cortada em `LIMITE_ANOMALIAS` (as contagens não).
    pub truncado: bool,
}

impl RelatorioIntegridade {
    pub fn sem_anomalias(&self) -> bool {
        self.contagens.is_empty()
    }

    pub fn contagem(&self, tipo: TipoAnomalia) -> u64 {
        self.contagens.get(&tipo).copied().unwrap_or(0)
    }

    fn registar(&mut self, tipo: TipoAnomalia, caminho_relativo: String, inscrito_id: Option<i64>) {
        *self.contagens.entry(tipo).or_insert(0) += 1;
        if self.anomalias.len() < LIMITE_ANOMALIAS {
            self.anomalias.push(Anomalia {
                tipo,
                caminho_relativo,
                inscrito_id,
            });
        } else {
            self.truncado = true;
        }
    }
}

pub fn verificar(bd: &BaseDados, p: Profundidade) -> Result<RelatorioIntegridade, ErroBd> {
    bd.com_ligacao(|c| {
        // Só SELECT.
        let registos: Vec<Registo> = {
            let mut st = c.prepare(
                "SELECT d.inscrito_id, d.tipo_documento, i.numero_inscricao, d.nome_arquivo,
                        d.caminho_relativo, d.formato, d.tamanho_original, d.sha256
                   FROM documentos d JOIN inscritos i ON i.id = d.inscrito_id
                  ORDER BY d.caminho_relativo",
            )?;
            let linhas = st.query_map([], |r| {
                let tipo: String = r.get(1)?;
                Ok(Registo {
                    inscrito_id: r.get(0)?,
                    tipo: if tipo == "BI" {
                        TipoDocumento::Bi
                    } else {
                        TipoDocumento::Fotografia
                    },
                    numero: r.get(2)?,
                    nome_arquivo: r.get(3)?,
                    caminho_relativo: r.get(4)?,
                    formato: r.get(5)?,
                    tamanho: r.get(6)?,
                    sha256: r.get(7)?,
                })
            })?;
            linhas.collect::<Result<_, _>>()?
        };
        let mut pastas_inscritos: Vec<String> = {
            let mut st = c.prepare("SELECT numero_inscricao FROM inscritos")?;
            let linhas = st.query_map([], |r| r.get::<_, String>(0))?;
            linhas
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .map(|n| n.replace('/', "_"))
                .collect()
        };
        pastas_inscritos.sort();

        let mut rel = RelatorioIntegridade {
            registos: registos.len() as u64,
            ..Default::default()
        };

        // 1. Cada registo da BD contra o seu ficheiro.
        let completo = p == Profundidade::Completa;
        for r in &registos {
            if r.sha256.is_none() {
                rel.registar(
                    TipoAnomalia::RegistoSemHash,
                    r.caminho_relativo.clone(),
                    Some(r.inscrito_id),
                );
            }
            if let Err(problema) = examinar(bd, r, completo) {
                let tipo = match problema {
                    Problema::EmFalta => TipoAnomalia::RegistoSemFicheiro,
                    Problema::RegistoIncoerente => TipoAnomalia::RegistoIncoerente,
                    Problema::PastaInvalida | Problema::NaoRegular => {
                        TipoAnomalia::ElementoNaoRegular
                    }
                    Problema::Tamanho => TipoAnomalia::TamanhoDivergente,
                    Problema::Formato => TipoAnomalia::FormatoDivergente,
                    Problema::Estrutura => TipoAnomalia::EstruturaInvalida,
                    Problema::Conteudo => TipoAnomalia::ConteudoDivergente,
                    Problema::Leitura(_) => TipoAnomalia::LeituraFalhou,
                };
                rel.registar(tipo, r.caminho_relativo.clone(), Some(r.inscrito_id));
            }
        }

        // 2. O disco: o que existe e não corresponde a nenhum registo.
        let conhecidos: Vec<&str> = registos
            .iter()
            .map(|r| r.caminho_relativo.as_str())
            .collect();
        let documentos = caminhos::pasta_documentos(bd);
        match plataforma::e_pasta_real(&documentos) {
            Ok(true) => {}
            Ok(false) => {
                rel.registar(TipoAnomalia::ElementoNaoRegular, String::new(), None);
                return Ok(rel);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(rel),
            Err(e) => return Err(e.into()),
        }
        for entrada in fs::read_dir(&documentos)? {
            let entrada = entrada?;
            let nome = entrada.file_name().to_string_lossy().into_owned();
            let caminho = entrada.path();
            if !plataforma::e_pasta_real(&caminho).unwrap_or(false) {
                if plataforma::e_ficheiro_real(&caminho).unwrap_or(false) {
                    rel.ficheiros += 1;
                    rel.registar(TipoAnomalia::FicheiroSemRegisto, nome, None);
                } else {
                    rel.registar(TipoAnomalia::ElementoNaoRegular, nome, None);
                }
                continue;
            }
            let valida = nome.contains('_')
                && NumeroInscricao::analisar(&nome.replace('_', "/")).is_ok()
                && pastas_inscritos.binary_search(&nome).is_ok();
            if !valida {
                rel.registar(TipoAnomalia::PastaDesconhecida, nome, None);
                continue; // nunca se percorre uma pasta desconhecida
            }
            let mut registados = 0usize;
            for f in fs::read_dir(&caminho)? {
                let f = f?;
                let fnome = f.file_name().to_string_lossy().into_owned();
                let relativo = format!("{nome}/{fnome}");
                if conhecidos.binary_search(&relativo.as_str()).is_ok() {
                    registados += 1; // já examinado no passo 1
                    if plataforma::e_ficheiro_real(&f.path()).unwrap_or(false) {
                        rel.ficheiros += 1;
                    }
                    continue;
                }
                let regular = plataforma::e_ficheiro_real(&f.path()).unwrap_or(false);
                if regular {
                    rel.ficheiros += 1;
                }
                let tipo = match (regular, fnome.starts_with(".tmp_")) {
                    (true, true) => TipoAnomalia::TemporarioAbandonado,
                    (true, false) => TipoAnomalia::FicheiroSemRegisto,
                    (false, _) => TipoAnomalia::ElementoNaoRegular,
                };
                rel.registar(tipo, relativo, None);
            }
            if registados == 0 {
                rel.registar(TipoAnomalia::PastaIncompleta, nome, None);
            }
        }
        Ok(rel)
    })
}
