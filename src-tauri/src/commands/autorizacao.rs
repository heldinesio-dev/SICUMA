//! Commands do código que autoriza alterar a configuração da CAP. Os códigos só entram: nenhuma
//! resposta, erro ou registo os contém.

use super::base_dados::em_bloco;
use crate::codigo_autorizacao::{self, EstadoCodigo};
use crate::database::Estado;
use crate::errors::{registar, ErroApp};
use tauri::State;

fn texto_estado(e: EstadoCodigo) -> &'static str {
    match e {
        EstadoCodigo::NaoDefinido => "nao_definido",
        EstadoCodigo::Definido => "definido",
        EstadoCodigo::Invalido => "invalido",
    }
}

/// `nao_definido`, `definido` ou `invalido` (ficheiro em falta ou alterado).
#[tauri::command]
pub async fn obter_estado_autorizacao(estado: State<'_, Estado>) -> Result<&'static str, ErroApp> {
    registar("IPC: obter_estado_autorizacao");
    let bd = estado.disponivel()?;
    em_bloco(move || codigo_autorizacao::estado(&bd).map(texto_estado)).await
}

/// Só na primeira vez; depois é preciso `alterar_codigo_autorizacao`.
#[tauri::command]
pub async fn definir_codigo_autorizacao(
    novo: String,
    estado: State<'_, Estado>,
) -> Result<(), ErroApp> {
    registar("IPC: definir_codigo_autorizacao");
    let bd = estado.disponivel()?;
    em_bloco(move || codigo_autorizacao::definir(&bd, &novo)).await
}

#[tauri::command]
pub async fn alterar_codigo_autorizacao(
    actual: String,
    novo: String,
    estado: State<'_, Estado>,
) -> Result<(), ErroApp> {
    registar("IPC: alterar_codigo_autorizacao");
    let bd = estado.disponivel()?;
    em_bloco(move || codigo_autorizacao::alterar(&bd, &actual, &novo)).await
}
