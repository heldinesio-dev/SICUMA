pub mod cadastro;
pub mod codigo_autorizacao;
mod commands;
pub mod consulta;
pub mod database;
pub mod documentos;
mod errors;
mod models;

use tauri::Manager;

pub fn run() {
    let aplicacao = tauri::Builder::default()
        .setup(|app| {
            // Em debug, SICUMA_DATA_DIR redirecciona os dados; um valor inválido deixa a BD indisponível
            // (nunca se recua para a pasta real). Em produção a variável é ignorada.
            let raiz = app
                .path()
                .app_data_dir()
                .map_err(|e| errors::ErroBd::Io(e.to_string()))
                .and_then(|dados| {
                    database::connection::resolver_raiz(
                        cfg!(debug_assertions),
                        std::env::var_os("SICUMA_DATA_DIR").as_deref(),
                        dados,
                    )
                });
            app.manage(database::iniciar(raiz));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::sistema::obter_estado_sistema,
            commands::sistema::obter_versao_sistema,
            commands::sistema::testar_comunicacao,
            commands::base_dados::obter_estado_base_dados,
            commands::base_dados::obter_configuracao,
            commands::base_dados::guardar_configuracao_cap,
            commands::autorizacao::obter_estado_autorizacao,
            commands::autorizacao::definir_codigo_autorizacao,
            commands::autorizacao::alterar_codigo_autorizacao,
            commands::cadastro::cadastrar_inscrito,
            commands::consulta::listar_inscritos,
            commands::consulta::consultar_inscrito,
            commands::consulta::ler_fotografia,
            commands::consulta::obter_painel,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao construir o SICUMA");

    aplicacao.run(|handle, evento| {
        if let tauri::RunEvent::Exit = evento {
            if let Some(database::Estado::Disponivel(bd)) =
                handle.try_state::<database::Estado>().as_deref()
            {
                bd.fechar();
            }
        }
    });
}
