fn main() {
    // Só os comandos listados aqui existem para o frontend; cada um exige permissão explícita
    // em capabilities/default.json. Manter sincronizado com commands::COMANDOS (há um teste que verifica).
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "obter_estado_sistema",
            "obter_versao_sistema",
            "testar_comunicacao",
            "obter_estado_base_dados",
            "obter_configuracao",
            "guardar_configuracao_cap",
            "obter_estado_autorizacao",
            "definir_codigo_autorizacao",
            "alterar_codigo_autorizacao",
            "cadastrar_inscrito",
            "listar_inscritos",
            "consultar_inscrito",
            "ler_fotografia",
            "obter_painel",
        ]),
    ))
    .expect("falha no tauri-build");
}
