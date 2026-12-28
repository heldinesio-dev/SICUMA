//! Commands da base de dados: diagnóstico e configuração da CAP. Não devolvem caminhos
//! físicos nem dados pessoais.

use crate::database::{configuracao, estado_da_ligacao, Estado};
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

/// Repetir o pedido é inofensivo: grava os mesmos valores.
#[tauri::command]
pub async fn guardar_configuracao_cap(
    cap: ConfiguracaoCap,
    estado: State<'_, Estado>,
) -> Result<(), ErroApp> {
    registar("IPC: guardar_configuracao_cap");
    match &*estado {
        Estado::Indisponivel(_) => Err(ErroBd::Indisponivel.into()),
        Estado::Disponivel(bd) => {
            let bd = bd.clone();
            em_bloco(move || bd.com_ligacao(|c| configuracao::guardar_cap(c, &cap))).await
        }
    }
}
