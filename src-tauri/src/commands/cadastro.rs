//! Command de cadastro. Recebe dados, fotografia e BI num único corpo binário (sem Base64):
//!
//! `[u32 LE: bytes do JSON][u32 LE: bytes da fotografia][JSON][fotografia][BI]`
//!
//! O BI é tudo o que sobra. Os limites e o conteúdo dos ficheiros são validados em `cadastro`.

use crate::cadastro::{self, DadosInscrito};
use crate::database::{BaseDados, Estado};
use crate::errors::{registar, ErroApp, ErroBd};
use crate::models::CadastroConfirmado;
use tauri::ipc::{InvokeBody, Request};
use tauri::State;

fn pedido_invalido() -> ErroBd {
    // Sem o erro do `serde_json`: a mensagem dele pode citar os dados recebidos.
    ErroBd::Validacao {
        codigo: "PEDIDO_INVALIDO",
        mensagem: "Os dados do cadastro chegaram incompletos. Nada foi registado.".into(),
    }
}

/// Só aceita o corpo binário original. Quando a resposta de um pedido falha, o Tauri reenvia-o
/// sozinho em JSON (`ipc-protocol.js`); o primeiro pode já ter ficado registado, e aceitar o
/// reenvio duplicaria um registo imutável.
fn corpo_original(corpo: &InvokeBody) -> Result<&[u8], ErroBd> {
    match corpo {
        InvokeBody::Raw(bytes) => Ok(bytes),
        InvokeBody::Json(_) => Err(ErroBd::DocEstadoIncerto(
            "pedido de cadastro reenviado pelo canal alternativo",
        )),
    }
}

/// Separa o corpo em (dados, fotografia, BI).
fn separar(corpo: &[u8]) -> Option<(DadosInscrito, &[u8], &[u8])> {
    let (tam_json, resto) = corpo.split_first_chunk::<4>()?;
    let (tam_foto, resto) = resto.split_first_chunk::<4>()?;
    let tamanho = |b: &[u8; 4]| usize::try_from(u32::from_le_bytes(*b)).ok();
    let fim_json = tamanho(tam_json)?;
    let (json, resto) = (resto.get(..fim_json)?, resto.get(fim_json..)?);
    let fim_foto = tamanho(tam_foto)?;
    let (fotografia, bi) = (resto.get(..fim_foto)?, resto.get(fim_foto..)?);
    Some((serde_json::from_slice(json).ok()?, fotografia, bi))
}

fn executar(bd: &BaseDados, corpo: &[u8]) -> Result<CadastroConfirmado, ErroBd> {
    let (dados, fotografia, bi) = separar(corpo).ok_or_else(pedido_invalido)?;
    let c = cadastro::cadastrar(bd, &dados, fotografia, bi)?;
    Ok(CadastroConfirmado {
        inscrito_id: c.inscrito_id,
        numero_inscricao: c.numero_inscricao,
        data_registo: c.data_registo,
    })
}

#[tauri::command]
pub async fn cadastrar_inscrito(
    pedido: Request<'_>,
    estado: State<'_, Estado>,
) -> Result<CadastroConfirmado, ErroApp> {
    registar("IPC: cadastrar_inscrito"); // os dados recebidos não são registados
    let corpo = corpo_original(pedido.body())?.to_vec();
    let Estado::Disponivel(bd) = &*estado else {
        return Err(ErroBd::Indisponivel.into());
    };
    let bd = bd.clone();
    tauri::async_runtime::spawn_blocking(move || executar(&bd, &corpo))
        .await
        // A tarefa pode ter parado depois do COMMIT: nunca sugerir repetir.
        .map_err(|_| ErroBd::DocEstadoIncerto("a tarefa de cadastro terminou sem resposta"))?
        .map_err(ErroApp::from)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::database::configuracao;
    use tempfile::TempDir;

    const PNG: &[u8] = include_bytes!("../../tests/fixtures/imagens/rgb8.png");
    const PDF: &[u8] = include_bytes!("../../tests/fixtures/pdf/quartz_texto.pdf");
    const DADOS: &str = r#"{"nomeCompleto":"Pessoa Fictícia","dataNascimento":"1990-05-10",
        "estudante":false,"classeEscolar":"","escola":"","profissao":"","morada":"",
        "telefonePrincipal":"900 000 000","telefoneAlternativo":"","telefoneResponsavel":""}"#;

    fn montar(json: &str, foto: &[u8], bi: &[u8]) -> Vec<u8> {
        let mut v = (json.len() as u32).to_le_bytes().to_vec();
        v.extend((foto.len() as u32).to_le_bytes());
        for parte in [json.as_bytes(), foto, bi] {
            v.extend(parte);
        }
        v
    }

    fn bd_nova() -> (TempDir, BaseDados) {
        let t = TempDir::new().unwrap();
        let bd = BaseDados::abrir(t.path()).unwrap();
        bd.com_ligacao(|c| configuracao::guardar_cap(c, &configuracao::cap_de_teste("CAP0001")))
            .unwrap();
        (t, bd)
    }

    fn total(bd: &BaseDados) -> i64 {
        bd.com_ligacao(|c| Ok(c.query_row("SELECT count(*) FROM inscritos", [], |r| r.get(0))?))
            .unwrap()
    }

    #[test]
    fn corpo_binario_regista_dados_e_documentos_intactos() {
        use crate::documentos::{leitura, TipoDocumento};
        let (_t, bd) = bd_nova();
        let r = executar(&bd, &montar(DADOS, PNG, PDF)).unwrap();
        assert!(
            r.numero_inscricao.starts_with("CAP0001/") && r.numero_inscricao.ends_with("/00001")
        );
        let i = cadastro::consultar(&bd, r.inscrito_id).unwrap();
        assert_eq!(i.dados.nome_completo, "Pessoa Fictícia");
        assert_eq!(i.dados.telefone_principal, "900 000 000");
        assert_eq!(i.data_registo, r.data_registo);
        for (tipo, original) in [(TipoDocumento::Fotografia, PNG), (TipoDocumento::Bi, PDF)] {
            assert!(leitura::ler(&bd, r.inscrito_id, tipo).unwrap().bytes == original);
        }
        let json = serde_json::to_value(&r).unwrap();
        let mut chaves: Vec<_> = json.as_object().unwrap().keys().collect();
        chaves.sort();
        assert_eq!(chaves, ["dataRegisto", "inscritoId", "numeroInscricao"]);
    }

    #[test]
    fn corpo_truncado_ou_json_invalido_nao_regista_nada() {
        let (_t, bd) = bd_nova();
        let bom = montar(DADOS, PNG, PDF);
        let fim_foto = 8 + DADOS.len() + PNG.len();
        let mut casos: Vec<Vec<u8>> = [0, 3, 7, 8, 8 + DADOS.len() - 1, fim_foto - 1]
            .iter()
            .map(|n| bom[..*n].to_vec())
            .collect();
        casos.push([&[0xff; 8][..], &bom[8..]].concat()); // tamanhos absurdos
        casos.push(montar("{}", PNG, PDF));
        casos.push(montar(&DADOS.replace("\"escola\"", "\"extra\""), PNG, PDF));
        casos.push(montar(&DADOS.replace("false", "\"nao\""), PNG, PDF));
        for (n, caso) in casos.iter().enumerate() {
            let e = executar(&bd, caso).unwrap_err();
            assert_eq!(e.codigo(), "PEDIDO_INVALIDO", "caso {n}");
        }
        // Estrutura correcta, mas sem um dos ficheiros.
        for caso in [montar(DADOS, &[], PDF), montar(DADOS, PNG, &[])] {
            assert_eq!(executar(&bd, &caso).unwrap_err().codigo(), "DOC_VAZIO");
        }
        assert_eq!(total(&bd), 0);
    }

    #[test]
    fn reenvio_em_json_e_recusado_sem_sugerir_repetir() {
        let bytes = montar(DADOS, PNG, PDF);
        assert!(corpo_original(&InvokeBody::Raw(bytes.clone())).unwrap() == bytes);
        // É assim que o canal alternativo entrega um Uint8Array: uma lista de números.
        let reenvio = InvokeBody::Json(serde_json::json!(bytes));
        let e: ErroApp = corpo_original(&reenvio).unwrap_err().into();
        assert_eq!(e.codigo, "DOC_ESTADO_INCERTO");
        assert!(e.mensagem.contains("Não a repita"));
    }
}
