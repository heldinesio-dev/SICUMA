//! Commands expostos ao frontend. Cada módulo agrupa uma área; a lógica fica em funções
//! puras (testáveis) e os `#[tauri::command]` são só a casca.

pub mod base_dados;
pub mod sistema;

/// Commands registados. Têm de coincidir com `build.rs` (manifesto) e `capabilities/default.json`.
#[cfg(test)]
const COMANDOS: [(&str, &str); 5] = [
    ("sistema", "obter_estado_sistema"),
    ("sistema", "obter_versao_sistema"),
    ("sistema", "testar_comunicacao"),
    ("base_dados", "obter_estado_base_dados"),
    ("base_dados", "obter_configuracao"),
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
        assert!(
            !capability.contains("core:") && !capability.contains("fs:"),
            "permissões extra na capability"
        );
    }
}
