# SICUMA --- Contexto do Projecto

> **Documento de contexto para agentes, colaboradores e novos membros da
> equipa.**\
> Última actualização: 18 de Dezembro de 2026\
> Estado: especificação inicial consolidada; desenho da interface ainda
> por iniciar.

## 1. O que é o SICUMA

**SICUMA** significa **Sistema Interno de Cadastramento para Militantes
em Angola**.

É uma aplicação desktop destinada a apoiar o processo administrativo de
inscrição e gestão de registos numa unidade local (CAP). O sistema
deverá permitir recolher os dados definidos para a inscrição, guardar o
registo, proteger os documentos associados e emitir automaticamente um
comprovativo em PDF.

O SICUMA deverá ser configurável para instalação em diferentes CAPs. A
mudança de unidade deve ser feita através das definições da aplicação,
sem alterações ao código-fonte.

## 2. Objectivos principais

1.  Simplificar e uniformizar o processo de inscrição.
2.  Reduzir a introdução repetida de dados administrativos da unidade.
3.  Guardar os registos numa base de dados local.
4.  Proteger fotografias e documentos de identificação.
5.  Emitir um comprovativo PDF imediatamente após a conclusão de uma
    inscrição.
6.  Permitir que a mesma aplicação seja instalada em CAPs diferentes
    através de configuração.

## 3. Decisões já tomadas

  -----------------------------------------------------------------------
  Área                                Decisão
  ----------------------------------- -----------------------------------
  Tipo de aplicação                   Desktop instalável

  Framework desktop                   Tauri 2

  Interface                           HTML, CSS e JavaScript

  Backend local                       Rust, através do Tauri

  Base de dados inicial               SQLite

  Identidade visual                   Emblema institucional; linha
                                      simbólica, minimalista e credível

  Fotografia                          Obrigatória

  Classe                              Refere-se à classe escolar

  Escola                              Campo aplicável apenas a estudantes

  BI                                  Cópia em PDF; armazenamento seguro,
                                      separado e com acesso restrito

  Idade                               Calculada automaticamente a partir
                                      da data de nascimento

  Responsável                         Contacto obrigatório quando o
                                      inscrito é menor

  Comprovativo                        Gerado imediatamente após
                                      guardar/validar a inscrição

  Cópia do BI no comprovativo         Não incluir

  Configuração da CAP                 Definida na instalação/definições,
                                      nunca fixa no código
  -----------------------------------------------------------------------

**Nota sobre a decisão "Escola: students":** significa que o campo
Escola só se aplica a inscritos identificados como estudantes. A
condição de estudante deve ser representada e validada no formulário. A
Classe corresponde à classe escolar, não a uma categoria genérica de
militante.

## 4. Fluxo principal de inscrição

O fluxo definido é:

1.  **Preencher** --- introduzir os dados e carregar a fotografia e a
    cópia do BI em PDF.
2.  **Validar** --- verificar campos obrigatórios, dados condicionais,
    idade e contacto do responsável para menores.
3.  **Guardar** --- persistir os dados na base de dados e guardar os
    documentos na área protegida.
4.  **Gerar comprovativo** --- emitir imediatamente um PDF com o número
    de inscrição, data, identificação da CAP emissora e os dados
    essenciais do inscrito.

O comprovativo serve como prova do registo/recepção administrativa. Não
deve ser apresentado como substituto de uma validação formal externa.

## 5. Dados previstos para a inscrição

  -----------------------------------------------------------------------
  Campo                               Regra actualmente definida
  ----------------------------------- -----------------------------------
  Nome completo                       Obrigatório

  Fotografia                          Obrigatória

  Data de nascimento                  Obrigatória

  Idade                               Calculada automaticamente; não
                                      introduzida manualmente

  Condição de estudante               Necessária para determinar a
                                      apresentação dos campos escolares

  Classe escolar                      Aplicável a estudantes

  Escola                              Aplicável a estudantes

  Profissão                           Campo previsto; obrigatoriedade
                                      ainda por confirmar

  Morada                              Campo previsto; obrigatoriedade
                                      ainda por confirmar

  Telefone principal                  Obrigatório

  Telefone alternativo                Opcional

  Telefone do responsável             Obrigatório se o inscrito for menor

  Cópia do BI em PDF                  Prevista; armazenamento cifrado e
                                      acesso restrito
  -----------------------------------------------------------------------

A idade não deve ser guardada como valor fixo, porque ficaria
desactualizada. Deve ser calculada a partir da data de nascimento sempre
que for apresentada ou necessária para uma validação.

### Regras condicionais

-   Se o inscrito for estudante, apresentar e validar os campos Classe
    escolar e Escola.
-   Se não for estudante, esses campos não são aplicáveis.
-   Se o inscrito for menor de idade, exigir o contacto do responsável
    antes de concluir o registo.
-   O telefone principal é obrigatório; o segundo telefone é opcional.

## 6. Configuração por CAP

A aplicação deve ter um assistente de configuração inicial e uma área de
definições protegida para administrador.

A configuração prevista inclui:

-   Província;
-   Município ou distrito;
-   Divisão;
-   CAP;
-   Responsável/unidade;
-   Identificação da unidade.

Os dados configurados devem ser herdados automaticamente pelos registos
e pelos comprovativos. O utilizador não deverá ter de voltar a preencher
a localização administrativa em cada inscrição.

Ao instalar noutra CAP, deve bastar alterar a configuração. Não se deve
exigir edição do código ou recompilação específica para cada CAP.

Os nomes e níveis administrativos definitivos ainda devem ser
confirmados com a estrutura organizacional que será efectivamente
utilizada.

## 7. Modelo de dados inicial (proposta)

O modelo abaixo é uma proposta de trabalho, não uma migração já
implementada. Deve ser refinado antes da implementação da base de dados.

### `inscritos`

Guarda os dados administrativos da inscrição:

-   `id` --- identificador único;
-   `numero_inscricao` --- número gerado automaticamente;
-   `nome_completo`;
-   `data_nascimento`;
-   `fotografia_ref` --- referência ao ficheiro protegido;
-   `condicao_estudante` --- necessária para as regras dos campos
    escolares;
-   `classe_escolar` --- aplicável a estudantes;
-   `escola` --- aplicável a estudantes;
-   `profissao`;
-   `morada`;
-   `telefone_principal`;
-   `telefone_alternativo`;
-   `telefone_responsavel` --- obrigatório para menores;
-   `data_registo` --- automática;
-   `estado` --- estado administrativo do registo.

A idade deve ser calculada, não persistida como dado fixo.

### `documentos`

Mantém os metadados/referências dos documentos separados dos dados
principais:

-   `id`;
-   `inscrito_id` --- relação com o inscrito;
-   `tipo_documento` --- por exemplo, BI ou fotografia;
-   `ficheiro_ref` --- referência interna ao conteúdo protegido;
-   `data_adicao`.

O conteúdo dos documentos não deve ser guardado directamente na tabela
`inscritos`.

### `configuracao_cap`

Guarda a configuração da instalação:

-   província;
-   município/distrito;
-   divisão;
-   CAP;
-   responsável;
-   identificação da unidade.

### Outras tabelas a considerar

Antes de fechar o esquema SQLite, avaliar a necessidade de: -
utilizadores e perfis de acesso; - registo de auditoria; - histórico de
alterações; - controlo de emissão/reemissão de comprovativos; - versões
e migrações da base de dados.

## 8. Segurança e privacidade

O sistema tratará dados pessoais, fotografia e cópia de documento de
identificação. Deve adoptar protecções proporcionais ao risco.

Requisitos técnicos definidos ou recomendados:

1.  Guardar BI e fotografia numa área de dados protegida, separada dos
    dados comuns.
2.  Cifrar os ficheiros em repouso; não confiar apenas em nomes ocultos
    ou pastas escondidas.
3.  Proteger as chaves de cifragem com mecanismos seguros do sistema
    operativo, sempre que disponíveis.
4.  Restringir o acesso aos documentos a utilizadores autorizados.
5.  Registar operações relevantes de consulta, alteração, exportação e
    eliminação.
6.  Evitar cópias desprotegidas em pastas temporárias.
7.  Não incluir a cópia do BI no comprovativo PDF.
8.  Definir política de retenção, cópias de segurança e eliminação
    segura.
9.  Não implementar reconhecimento facial ou inferência biométrica.
10. Aplicar permissões mínimas às capacidades Tauri e aos comandos Rust.

**Conformidade:** antes de produção, é indispensável validar a base
legal para recolha e tratamento dos dados, incluindo dados que revelem
filiação política, documentos de identificação e dados de menores,
segundo a legislação angolana aplicável. A cifragem não substitui essa
validação. Devem também ser definidos procedimentos de autorização do
representante legal quando aplicável.

## 9. Arquitectura técnica prevista

-   **Frontend:** HTML, CSS e JavaScript.
-   **Aplicação desktop:** Tauri 2.
-   **Backend local:** Rust, para operações privilegiadas, validações
    críticas e acesso aos ficheiros.
-   **Base de dados:** SQLite.
-   **Documentos:** armazenamento local protegido e cifrado.
-   **Comprovativos:** geração de PDF após a conclusão da inscrição.

A base de dados e os documentos devem ficar na localização de dados da
aplicação, fora da pasta de instalação, para que uma actualização do
programa não apague os dados.

Não está decidido que a primeira versão terá servidor central, API,
sincronização entre CAPs ou PostgreSQL. Não assumir essas
funcionalidades sem decisão explícita.

## 10. Estrutura inicial de pastas

Estrutura indicativa, ainda não necessariamente criada:

``` text
SICUMA/
├── src/
│   ├── index.html
│   ├── css/
│   │   ├── style.css
│   │   └── components.css
│   ├── js/
│   │   ├── app.js
│   │   ├── inscricoes.js
│   │   ├── validacoes.js
│   │   ├── configuracao.js
│   │   └── comprovativos.js
│   └── assets/
│       └── logo-sicuma.png
│
├── src-tauri/
│   ├── src/
│   ├── capabilities/
│   └── tauri.conf.json
│
└── database/
    └── migrations/
```

A estrutura poderá mudar durante a implementação, desde que se mantenha
a separação entre interface, lógica local, dados e documentos.

## 11. Identidade visual

A direcção visual discutida é um **emblema institucional** inspirado nas
referências visuais fornecidas pelo utilizador.

Critérios pretendidos: - aparência institucional e credível; -
composição minimalista; - símbolos reconhecíveis em tamanhos pequenos; -
evitar excesso de elementos e detalhes; - manter coerência com a
identidade visual de referência.

O logótipo deve ser tratado como activo visual do projecto. A versão
final e os ficheiros-fonte ainda devem ser confirmados antes de
integração definitiva.

## 12. Estado actual e próxima etapa

### Já decidido/especificado

-   propósito geral da aplicação;
-   Tauri 2 em vez de Electron;
-   HTML/CSS/JavaScript para a interface;
-   SQLite como base de dados inicial;
-   configuração independente por CAP;
-   campos principais da inscrição;
-   fotografia obrigatória;
-   Classe e Escola condicionadas à condição de estudante;
-   BI em PDF com armazenamento seguro;
-   cálculo automático da idade;
-   contacto do responsável para menores;
-   emissão imediata de comprovativo PDF;
-   não incluir cópia do BI no comprovativo.

### Ainda por definir

1.  Desenho do painel principal e navegação.
2.  Ecrã e regras completas do formulário de inscrição.
3.  Como o utilizador indica a condição de estudante.
4.  Lista de classes escolares e se será configurável.
5.  Se Escola será texto livre ou escolhida de uma lista administrável.
6.  Obrigatoriedade de profissão e morada.
7.  Formato e regra de geração do número de inscrição.
8.  Estados administrativos possíveis para uma inscrição.
9.  Perfis de utilizador, autenticação e permissões.
10. Política de cópias de segurança, retenção e recuperação.
11. Modelo final do comprovativo PDF.
12. Requisitos legais e procedimentos para dados de menores.
13. Se e como haverá sincronização central numa fase futura.

### Próximo passo recomendado

Desenhar o **painel principal do SICUMA** antes de iniciar a
implementação dos ecrãs. O painel deverá prever, pelo menos:

-   menu lateral;
-   resumo/indicadores de inscrições;
-   acção "Nova inscrição";
-   pesquisa e consulta de inscritos;
-   acesso a comprovativos;
-   definições da CAP;
-   gestão de utilizadores (se aprovada).

## 13. Orientações para agentes e colaboradores

Ao trabalhar neste projecto:

-   Usar este documento como contexto inicial, mas confirmar decisões
    novas com o responsável pelo projecto.
-   Não transformar propostas em decisões sem aprovação.
-   Não hardcodar província, município, divisão ou CAP.
-   Não pedir novamente ao inscrito os dados administrativos que devem
    vir da configuração da CAP.
-   Não tratar Classe como categoria genérica: é classe escolar.
-   Mostrar Escola apenas para estudantes.
-   Não calcular a idade a partir de um valor introduzido manualmente.
-   Não incluir o BI no comprovativo.
-   Não guardar documentos sensíveis em texto simples.
-   Não assumir servidor, cloud ou sincronização na primeira versão.
-   Preservar os dados durante actualizações da aplicação.
-   Documentar alterações ao modelo de dados e criar migrações
    versionadas.
-   Manter a interface, a lógica de negócio e o acesso aos dados
    separados.
-   Antes de produção, rever segurança, privacidade e conformidade
    legal.

------------------------------------------------------------------------

**Resumo em uma frase:** o SICUMA é uma aplicação desktop configurável
por CAP, construída com Tauri 2, HTML/CSS/JavaScript e SQLite, para
gerir inscrições localmente, proteger os documentos associados e emitir
comprovativos PDF de forma imediata.
