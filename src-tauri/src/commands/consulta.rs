//! Commands de consulta de inscritos. Só de leitura; nunca devolvem caminhos físicos. O conteúdo do
//! BI não é exposto: só o seu estado, até haver autenticação.

use super::base_dados::em_bloco;
use crate::cadastro;
use crate::consulta;
use crate::database::{BaseDados, Estado};
use crate::documentos::leitura::{self, EstadoDocumento};
use crate::documentos::TipoDocumento;
use crate::errors::{registar, ErroApp, ErroBd};
use crate::models::{FichaInscrito, InscritoResumo, Painel};
use tauri::ipc::Response;
use tauri::State;

fn disponivel(estado: &Estado) -> Result<BaseDados, ErroApp> {
    match estado {
        Estado::Disponivel(bd) => Ok(bd.clone()),
        Estado::Indisponivel(_) => Err(ErroBd::Indisponivel.into()),
    }
}

fn texto_estado(e: EstadoDocumento) -> &'static str {
    match e {
        EstadoDocumento::Disponivel { .. } => "disponivel",
        EstadoDocumento::NaoRegistado => "nao_registado",
        EstadoDocumento::EmFalta => "em_falta",
        EstadoDocumento::Divergente => "divergente",
        EstadoDocumento::Ilegivel => "ilegivel",
    }
}

fn ficha(bd: &BaseDados, inscrito_id: i64) -> Result<FichaInscrito, ErroBd> {
    let i = cadastro::consultar(bd, inscrito_id)?;
    Ok(FichaInscrito {
        id: i.id,
        numero_inscricao: i.numero_inscricao,
        data_registo: i.data_registo,
        dados: i.dados,
        fotografia: texto_estado(i.fotografia),
        bi: texto_estado(i.bi),
    })
}

#[tauri::command]
pub async fn listar_inscritos(estado: State<'_, Estado>) -> Result<Vec<InscritoResumo>, ErroApp> {
    registar("IPC: listar_inscritos");
    let bd = disponivel(&estado)?;
    em_bloco(move || consulta::listar(&bd)).await
}

#[tauri::command]
pub async fn consultar_inscrito(
    inscrito_id: i64,
    estado: State<'_, Estado>,
) -> Result<FichaInscrito, ErroApp> {
    registar("IPC: consultar_inscrito");
    let bd = disponivel(&estado)?;
    em_bloco(move || ficha(&bd, inscrito_id)).await
}

/// Bytes da fotografia, já verificados (validação completa e SHA-256). Chegam como `ArrayBuffer`.
#[tauri::command]
pub async fn ler_fotografia(
    inscrito_id: i64,
    estado: State<'_, Estado>,
) -> Result<Response, ErroApp> {
    registar("IPC: ler_fotografia");
    let bd = disponivel(&estado)?;
    em_bloco(move || leitura::ler(&bd, inscrito_id, TipoDocumento::Fotografia))
        .await
        .map(|d| Response::new(d.bytes))
}

#[tauri::command]
pub async fn obter_painel(estado: State<'_, Estado>) -> Result<Painel, ErroApp> {
    registar("IPC: obter_painel");
    let bd = disponivel(&estado)?;
    em_bloco(move || consulta::painel(&bd)).await
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cadastro::DadosInscrito;
    use crate::database::configuracao;
    use tempfile::TempDir;

    #[test]
    fn ficha_serializa_dados_e_estado_sem_caminhos() {
        let t = TempDir::new().unwrap();
        let bd = BaseDados::abrir(t.path()).unwrap();
        bd.com_ligacao(|c| configuracao::guardar_cap(c, &configuracao::cap_de_teste("CAP0001")))
            .unwrap();
        let dados = DadosInscrito {
            nome_completo: "Pessoa Fictícia".into(),
            data_nascimento: "1990-05-10".into(),
            telefone_principal: "900000000".into(),
            ..Default::default()
        };
        let c = cadastro::cadastrar(
            &bd,
            &dados,
            include_bytes!("../../tests/fixtures/imagens/rgb8.png"),
            include_bytes!("../../tests/fixtures/pdf/quartz_texto.pdf"),
        )
        .unwrap();
        std::fs::remove_file(
            bd.raiz()
                .join("documentos")
                .join(&c.documentos[1].caminho_relativo),
        )
        .unwrap();
        let json = serde_json::to_value(ficha(&bd, c.inscrito_id).unwrap()).unwrap();
        assert_eq!(json["numeroInscricao"], c.numero_inscricao);
        assert_eq!(json["dataRegisto"], c.data_registo);
        assert_eq!(json["dados"]["nomeCompleto"], "Pessoa Fictícia");
        assert_eq!(json["dados"]["estudante"], false);
        assert_eq!(json["fotografia"], "disponivel");
        assert_eq!(json["bi"], "em_falta");
        assert_eq!(json.as_object().unwrap().len(), 6);
        assert!(!json.to_string().contains("pdf_cap"));

        let e = ficha(&bd, 999).err().unwrap();
        assert_eq!(e.codigo(), "INSCRITO_INEXISTENTE");
    }

    #[test]
    fn base_indisponivel_e_um_erro_e_nao_uma_lista_vazia() {
        let e = disponivel(&Estado::Indisponivel("BD_CORROMPIDA"))
            .err()
            .unwrap();
        assert_eq!(e.codigo, "BD_INDISPONIVEL");
    }
}
