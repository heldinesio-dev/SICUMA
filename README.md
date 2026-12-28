<div align="center">

<img src="src/assets/img/icones/sicuma_logo.png" alt="Logótipo do SICUMA" width="160" />

# SICUMA

**Sistema Interno de Cadastramento para Militantes em Angola**

Aplicação de computador para registar inscritos, guardar os seus documentos e emitir comprovativos,<br />
sem Internet e com todos os dados no próprio computador.

![Versão](https://img.shields.io/badge/vers%C3%A3o-1.0.0-d71920)
![Estado](https://img.shields.io/badge/estado-em%20desenvolvimento-f2c500)
![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)
![SQLite](https://img.shields.io/badge/SQLite-003B57?logo=sqlite&logoColor=white)

</div>

![Painel principal do SICUMA](docs/imagens/painel.png)

> [!WARNING]
> **Ainda não está pronto para dados reais.** Falta validar a aplicação em Windows, cifrar as fotografias e
> os BI guardados e criar a autenticação de utilizadores. Use apenas dados fictícios.

## O que faz

- **Cadastro em três passos:** pessoa, contactos e BI, com revisão antes de gravar.
- **Regras automáticas:** calcula a idade, pede a escola a estudantes e o telefone do responsável a menores.
- **Número de inscrição único,** no formato `CAP0001/2026/00001`.
- **Consulta rápida** por nome ou número, sem se preocupar com acentos.
- **Comprovativo em A4,** guardado em PDF, para uma pessoa ou para todos os inscritos de um mês.
- **Uma instalação por CAP:** cada unidade configura os seus dados, protegidos por um código de autorização.

| Nova inscrição | Comprovativos do mês |
|---|---|
| ![Primeiro passo do cadastro](docs/imagens/nova-inscricao.png) | ![Lista de comprovativos de um mês](docs/imagens/comprovativos.png) |

<sub>Todas as pessoas e dados das imagens são fictícios.</sub>

## Como protege os dados

- **Funciona sem servidor:** os dados não saem do computador.
- **Tudo ou nada:** os dados, a fotografia e o BI gravam-se juntos. Uma falha a meio não deixa um cadastro
  incompleto.
- **Registos definitivos:** depois de gravado, um inscrito não pode ser alterado pela aplicação.
- **Documentos verificados:** a fotografia é conferida por SHA-256 antes de ser mostrada. PDF com conteúdo
  activo ou protegidos por palavra-passe são recusados.
- **Permissões mínimas:** a interface só chega aos dados através de comandos próprios em Rust.

**Limites actuais:** as fotografias e os BI não estão cifrados no disco, e qualquer pessoa que abra a
aplicação pode ver os inscritos. O código de autorização protege só a configuração da CAP.

## Tecnologia

| Camada | Escolha |
|---|---|
| Aplicação | [Tauri 2](https://tauri.app) |
| Interface | HTML, CSS e JavaScript, sem frameworks |
| Lógica e ficheiros | Rust |
| Base de dados | SQLite, incluído na aplicação |

```text
src/                 Interface: páginas, estilos e JavaScript
src-tauri/src/       Lógica em Rust: cadastro, documentos, base de dados e comandos
src-tauri/migrations Evolução da base de dados
tests/               Testes da interface
```

## Desenvolver

**Precisa de:** [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 22 ou posterior e os
[requisitos do Tauri](https://tauri.app/start/prerequisites/) para o seu sistema.

```sh
npm ci
```

Abrir a aplicação com uma pasta de dados temporária, para nunca tocar nos dados reais:

```sh
# macOS
mkdir -p /tmp/sicuma_teste
SICUMA_DATA_DIR=/tmp/sicuma_teste npm run tauri dev
```

```powershell
# Windows (PowerShell)
$env:SICUMA_DATA_DIR = Join-Path $env:TEMP 'sicuma_teste'
New-Item -ItemType Directory -Force $env:SICUMA_DATA_DIR | Out-Null
npm run tauri dev
```

> [!IMPORTANT]
> `SICUMA_DATA_DIR` só funciona em desenvolvimento. A aplicação instalada usa sempre a pasta de dados real.

### Testes

```sh
node --test tests/*.test.mjs

cd src-tauri
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Estado do projecto

- [x] Cadastro, consulta, painel e comprovativos
- [x] Configuração da CAP com código de autorização
- [x] Interface simplificada e utilizável pelo teclado
- [ ] Validação completa em Windows, o sistema de destino
- [ ] Cifragem das fotografias e dos BI
- [ ] Autenticação de utilizadores
- [ ] Cópias de segurança e relatório de integridade no ecrã

Desenvolvido e testado até agora em macOS.

## Contribuir

Antes de abrir um *issue* ou enviar alterações:

- **Nunca** inclua dados, fotografias ou documentos de pessoas reais, nem códigos de autorização.
- Corra todos os testes e descreva o que mudou.
- Não edite uma migração já publicada: crie uma nova.

## Licença

Ainda não foi definida uma licença. Até lá, todos os direitos estão reservados.
