//! Commands da base de dados: diagnóstico e configuração da CAP. Não devolvem caminhos
//! físicos nem dados pessoais.

use crate::codigo_autorizacao;
use crate::database::{configuracao, estado_da_ligacao, BaseDados, Estado};
use crate::errors::{registar, ErroApp, ErroBd};
use crate::models::{ConfiguracaoCap, EstadoBaseDados, ItemConfiguracao};
use tauri::State;

/// Corre trabalho síncrono (SQLite) fora do runtime assíncrono e converte os erros.
pub(super) async fn em_bloco<T: Send + 'static>(
    trabalho: impl FnOnce() -> Result<T, ErroBd> + Send + 'static,
) -> Result<T, ErroApp> {
    tauri::async_runtime::spawn_blocking(trabalho)
        .await
        .map_err(|e| ErroApp::execucao("BD_TAREFA", e))?
        .map_err(ErroApp::from)
}

#[tauri::command]
pub async fn obter_estado_base_dados(
    estado: State<'_, Estado>,
) -> Result<EstadoBaseDados, ErroApp> {
    registar("IPC: obter_estado_base_dados");
    match &*estado {
        Estado::Indisponivel(motivo) => Ok(EstadoBaseDados::indisponivel(motivo)),
        Estado::Disponivel(bd) => {
            let bd = bd.clone();
            em_bloco(move || bd.com_ligacao(|c| estado_da_ligacao(c))).await
        }
    }
}

#[tauri::command]
pub async fn obter_configuracao(
    estado: State<'_, Estado>,
) -> Result<Vec<ItemConfiguracao>, ErroApp> {
    registar("IPC: obter_configuracao");
    match &*estado {
        Estado::Indisponivel(_) => Err(ErroBd::Indisponivel.into()),
        Estado::Disponivel(bd) => {
            let bd = bd.clone();
            em_bloco(move || bd.com_ligacao(|c| configuracao::ler_todas(c))).await
        }
    }
}

/// O código é verificado antes dos dados: sem ele não se sabe sequer se os dados seriam aceites.
fn guardar_cap(bd: &BaseDados, cap: &ConfiguracaoCap, autorizacao: &str) -> Result<(), ErroBd> {
    codigo_autorizacao::verificar(bd, autorizacao)?;
    bd.com_ligacao(|c| configuracao::guardar_cap(c, cap))
}

/// `autorizacao`: código de autorização, exigido em cada gravação. Repetir o pedido é inofensivo.
#[tauri::command]
pub async fn guardar_configuracao_cap(
    cap: ConfiguracaoCap,
    autorizacao: String,
    estado: State<'_, Estado>,
) -> Result<(), ErroApp> {
    registar("IPC: guardar_configuracao_cap");
    let bd = estado.disponivel()?;
    em_bloco(move || guardar_cap(&bd, &cap, &autorizacao)).await
}

#[cfg(test)]
mod testes {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn a_cap_so_se_grava_com_o_codigo_de_autorizacao() {
        let t = TempDir::new().unwrap();
        let bd = BaseDados::abrir(t.path()).unwrap();
        let cap = configuracao::cap_de_teste("CAP0042");
        let gravada = || {
            bd.com_ligacao(|c| configuracao::cap_configurada(c))
                .unwrap()
        };
        let cod = |r: Result<(), ErroBd>| r.unwrap_err().codigo();

        let sem_codigo = guardar_cap(&bd, &cap, "");
        assert_eq!(cod(sem_codigo), "AUTORIZACAO_NAO_DEFINIDA");
        codigo_autorizacao::definir(&bd, "código-fictício").unwrap();
        for errado in ["", "CAP0042", "Código-fictício"] {
            assert_eq!(cod(guardar_cap(&bd, &cap, errado)), "AUTORIZACAO_RECUSADA");
        }
        assert!(!gravada());

        // Com o código certo continuam a valer as regras dos dados.
        let mut ma = cap.clone();
        ma.divisao.clear();
        let r = guardar_cap(&bd, &ma, "código-fictício");
        assert_eq!(cod(r), "CAP_DIVISAO_INVALIDA");
        assert!(!gravada());
        guardar_cap(&bd, &cap, "código-fictício").unwrap();
        assert!(gravada());

        std::fs::remove_dir_all(t.path().join("config")).unwrap();
        let r = guardar_cap(&bd, &cap, "código-fictício");
        assert_eq!(cod(r), "AUTORIZACAO_INVALIDA");
    }
}
