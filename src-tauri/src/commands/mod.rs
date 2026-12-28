//! Commands expostos ao frontend. Cada módulo agrupa uma área; a lógica fica em funções
//! puras (testáveis) e os `#[tauri::command]` são só a casca.

pub mod autorizacao;
pub mod base_dados;
pub mod cadastro;
pub mod consulta;
pub mod sistema;

/// Commands registados. Têm de coincidir com `build.rs` (manifesto) e `capabilities/default.json`.
#[cfg(test)]
const COMANDOS: [(&str, &str); 14] = [
    ("sistema", "obter_estado_sistema"),
    ("sistema", "obter_versao_sistema"),
    ("sistema", "testar_comunicacao"),
    ("base_dados", "obter_estado_base_dados"),
    ("base_dados", "obter_configuracao"),
    ("base_dados", "guardar_configuracao_cap"),
    ("autorizacao", "obter_estado_autorizacao"),
    ("autorizacao", "definir_codigo_autorizacao"),
    ("autorizacao", "alterar_codigo_autorizacao"),
    ("cadastro", "cadastrar_inscrito"),
    ("consulta", "listar_inscritos"),
    ("consulta", "consultar_inscrito"),
    ("consulta", "ler_fotografia"),
    ("consulta", "obter_painel"),
];

#[cfg(test)]
mod testes {
    use super::COMANDOS;

    #[test]
    fn manifesto_capability_e_handler_estao_sincronizados() {
        let build = include_str!("../../build.rs");
        let capability = include_str!("../../capabilities/default.json");
        let lib = include_str!("../lib.rs");
        for (modulo, nome) in COMANDOS {
            let permissao = format!("allow-{}", nome.replace('_', "-"));
            assert!(
                build.contains(&format!("\"{nome}\"")),
                "{nome} falta em build.rs"
            );
            assert!(
                capability.contains(&format!("\"{permissao}\"")),
                "{permissao} falta na capability"
            );
            assert!(
                lib.contains(&format!("{modulo}::{nome}")),
                "{nome} falta no handler"
            );
        }
        // Nenhuma permissão além das dos commands acima.
        assert_eq!(capability.matches("\"allow-").count(), COMANDOS.len());
        // Única permissão do Tauri: em macOS o `window.print` passa por este command.
        let sem_impressao = capability.replacen("\"core:webview:allow-print\"", "", 1);
        assert!(
            !sem_impressao.contains("core:") && !sem_impressao.contains("fs:"),
            "permissões extra na capability"
        );
    }
}
