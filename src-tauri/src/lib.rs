mod commands;
mod errors;
mod models;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::sistema::obter_estado_sistema,
            commands::sistema::obter_versao_sistema,
            commands::sistema::testar_comunicacao,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao executar o SICUMA");
}
