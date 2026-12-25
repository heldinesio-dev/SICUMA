-- SICUMA — migração 0001: núcleo da base de dados.
-- REGRA: uma migração já aplicada nunca se edita. Correcções fazem-se numa migração nova.
-- As mensagens dos triggers têm o formato 'SICUMA:<CODIGO>' para o Rust as poder reconhecer.

-- Identifica este ficheiro como base de dados do SICUMA ("SCMA" = 0x53434D41).
PRAGMA application_id = 1396919617;

-- ---------------------------------------------------------------------------
-- Controlo administrativo: uma única linha. `autorizado = 1` só existe dentro da transacção
-- de uma operação administrativa (ver database/autorizacao.rs) e volta a 0 antes do COMMIT.
-- ---------------------------------------------------------------------------
CREATE TABLE controlo_administrativo (
    id         INTEGER NOT NULL PRIMARY KEY CHECK (id = 1),
    autorizado INTEGER NOT NULL DEFAULT 0 CHECK (autorizado IN (0, 1))
);
INSERT INTO controlo_administrativo (id, autorizado) VALUES (1, 0);

CREATE TRIGGER trg_controlo_sem_insert BEFORE INSERT ON controlo_administrativo
BEGIN SELECT RAISE(ABORT, 'SICUMA:CONTROLO_PROTEGIDO'); END;

CREATE TRIGGER trg_controlo_sem_delete BEFORE DELETE ON controlo_administrativo
BEGIN SELECT RAISE(ABORT, 'SICUMA:CONTROLO_PROTEGIDO'); END;

-- ---------------------------------------------------------------------------
-- configuracao: pares chave/valor (novos parâmetros não exigem alterar o esquema).
-- ---------------------------------------------------------------------------
CREATE TABLE configuracao (
    chave          TEXT NOT NULL PRIMARY KEY
                   CHECK (length(chave) BETWEEN 3 AND 64
                          AND chave GLOB '[a-z]*'
                          AND chave NOT GLOB '*[^a-z0-9._]*'),
    valor          TEXT NOT NULL,
    actualizado_em TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    CHECK (chave <> 'cap.codigo' OR valor GLOB 'CAP[0-9][0-9][0-9][0-9]')
) WITHOUT ROWID;

INSERT INTO configuracao (chave, valor) VALUES ('cap.codigo', 'CAP0001');

-- O código da CAP não muda depois de existirem inscritos associados ao código anterior.
CREATE TRIGGER trg_configuracao_cap_codigo_fixo BEFORE UPDATE ON configuracao
WHEN OLD.chave = 'cap.codigo'
 AND (NEW.chave <> OLD.chave
      OR (NEW.valor <> OLD.valor
          AND EXISTS (SELECT 1 FROM inscritos WHERE cap_codigo = OLD.valor)))
BEGIN SELECT RAISE(ABORT, 'SICUMA:CAP_CODIGO_BLOQUEADO'); END;

-- O código da CAP é obrigatório. Também impede que INSERT OR REPLACE o contorne.
CREATE TRIGGER trg_configuracao_cap_codigo_obrigatorio BEFORE DELETE ON configuracao
WHEN OLD.chave = 'cap.codigo'
BEGIN SELECT RAISE(ABORT, 'SICUMA:CAP_CODIGO_OBRIGATORIO'); END;

-- ---------------------------------------------------------------------------
-- inscritos: registos confirmados, imutáveis. A idade nunca é guardada.
-- ---------------------------------------------------------------------------
CREATE TABLE inscritos (
    id               INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,  -- ids nunca reutilizados
    numero_inscricao TEXT NOT NULL UNIQUE
                     CHECK (numero_inscricao GLOB 'CAP[0-9][0-9][0-9][0-9]/[0-9][0-9][0-9][0-9]/[0-9][0-9][0-9][0-9][0-9]'),
    cap_codigo       TEXT NOT NULL CHECK (cap_codigo GLOB 'CAP[0-9][0-9][0-9][0-9]'),
    ano_inscricao    INTEGER NOT NULL CHECK (ano_inscricao BETWEEN 2000 AND 2999),
    sequencia        INTEGER NOT NULL CHECK (sequencia BETWEEN 1 AND 99999),

    nome_completo    TEXT NOT NULL CHECK (length(trim(nome_completo)) > 0),
    data_nascimento  TEXT NOT NULL
                     CHECK (data_nascimento GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
                            AND date(data_nascimento) IS NOT NULL   -- date() devolve NULL se inválida; NULL passaria num CHECK
                            AND date(data_nascimento) = data_nascimento  -- rejeita dias inexistentes (30/02, 29/02 sem bissexto)
                            AND data_nascimento >= '1900-01-01'),

    estudante        TEXT NOT NULL CHECK (estudante IN ('sim', 'nao')),
    classe_escolar   TEXT NOT NULL DEFAULT '',
    escola           TEXT NOT NULL DEFAULT '',
    profissao        TEXT NOT NULL DEFAULT '',
    morada           TEXT NOT NULL DEFAULT '',

    telefone_principal   TEXT NOT NULL CHECK (length(trim(telefone_principal)) > 0),
    telefone_alternativo TEXT NOT NULL DEFAULT '',
    telefone_responsavel TEXT NOT NULL DEFAULT '',

    data_registo     TEXT NOT NULL DEFAULT (date('now', 'localtime'))
                     CHECK (data_registo GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
                            AND date(data_registo) IS NOT NULL
                            AND date(data_registo) = data_registo),
    registado_em     TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
                     CHECK (registado_em GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9] [0-9][0-9]:[0-9][0-9]:[0-9][0-9]'
                            AND datetime(registado_em) IS NOT NULL
                            AND datetime(registado_em) = registado_em),
    estado           TEXT NOT NULL DEFAULT 'Registado' CHECK (estado = 'Registado'),

    UNIQUE (cap_codigo, ano_inscricao, sequencia),
    -- O número é sempre CAP/ANO/SEQUÊNCIA: nunca diverge das colunas que o compõem.
    CHECK (numero_inscricao = cap_codigo || '/' || ano_inscricao || '/' || printf('%05d', sequencia)),
    CHECK (data_registo >= data_nascimento),
    CHECK (data_registo = date(registado_em)),
    -- Classe e escola só existem (e são obrigatórias) para estudantes.
    CHECK ((estudante = 'sim' AND classe_escolar <> '' AND escola <> '')
        OR (estudante = 'nao' AND classe_escolar = ''  AND escola = '')),
    -- Menor de 18 anos na data do registo exige o telefone do responsável.
    CHECK (date(data_nascimento, '+18 years') <= data_registo OR telefone_responsavel <> '')
);

CREATE INDEX idx_inscritos_nome          ON inscritos (nome_completo COLLATE NOCASE);
CREATE INDEX idx_inscritos_data_registo  ON inscritos (data_registo);

-- Datas futuras não cabem num CHECK (dependem do relógio): validam-se à entrada.
CREATE TRIGGER trg_inscritos_sem_data_futura BEFORE INSERT ON inscritos
WHEN NEW.data_nascimento > date('now', 'localtime') OR NEW.data_registo > date('now', 'localtime')
BEGIN SELECT RAISE(ABORT, 'SICUMA:DATA_FUTURA'); END;

CREATE TRIGGER trg_inscritos_imutavel BEFORE UPDATE ON inscritos
BEGIN SELECT RAISE(ABORT, 'SICUMA:IMUTAVEL'); END;

-- DELETE só passa dentro de uma operação administrativa autorizada.
-- Com recursive_triggers = ON, o INSERT OR REPLACE também dispara este trigger.
CREATE TRIGGER trg_inscritos_eliminacao_protegida BEFORE DELETE ON inscritos
WHEN (SELECT autorizado FROM controlo_administrativo WHERE id = 1) IS NOT 1
BEGIN SELECT RAISE(ABORT, 'SICUMA:ELIMINACAO_NAO_AUTORIZADA'); END;

-- ---------------------------------------------------------------------------
-- documentos: apenas metadados e referências (os ficheiros chegam na Etapa 03).
-- ---------------------------------------------------------------------------
CREATE TABLE documentos (
    id               INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    inscrito_id      INTEGER NOT NULL REFERENCES inscritos (id) ON DELETE RESTRICT,
    tipo_documento   TEXT NOT NULL CHECK (tipo_documento IN ('fotografia', 'BI')),
    nome_arquivo     TEXT NOT NULL
                     CHECK (nome_arquivo <> '' AND nome_arquivo NOT GLOB '*[/\]*' AND nome_arquivo NOT LIKE '%..%'),
    caminho_relativo TEXT NOT NULL UNIQUE
                     CHECK (caminho_relativo GLOB 'CAP[0-9][0-9][0-9][0-9]_[0-9][0-9][0-9][0-9]_[0-9][0-9][0-9][0-9][0-9]/*'
                            AND caminho_relativo NOT LIKE '%..%'
                            AND caminho_relativo NOT GLOB '*\*'),
    formato          TEXT NOT NULL CHECK (formato IN ('jpg', 'png', 'webp', 'pdf')),
    tamanho_original INTEGER NOT NULL CHECK (tamanho_original > 0),
    data_adicao      TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),

    UNIQUE (inscrito_id, tipo_documento),
    -- O caminho é exactamente <pasta de 18 caracteres>/<nome_arquivo>: sem subpastas.
    CHECK (substr(caminho_relativo, 19) = '/' || nome_arquivo),
    -- Limites aprovados: fotografia 3 MiB, BI (PDF) 4 MiB.
    CHECK ((tipo_documento = 'fotografia' AND formato IN ('jpg', 'png', 'webp') AND tamanho_original <= 3145728)
        OR (tipo_documento = 'BI'         AND formato = 'pdf'                   AND tamanho_original <= 4194304))
);

-- A pasta e o nome do ficheiro derivam do número de inscrição do próprio inscrito
-- (ft_cap0001_2026_00001.jpg / pdf_cap0001_2026_00001.pdf em CAP0001_2026_00001/).
-- Se o inscrito não existir, deixa passar: a chave estrangeira dá o erro adequado.
CREATE TRIGGER trg_documentos_caminho_do_inscrito BEFORE INSERT ON documentos
WHEN EXISTS (SELECT 1 FROM inscritos WHERE id = NEW.inscrito_id)
 AND NOT EXISTS (
        SELECT 1 FROM inscritos
         WHERE id = NEW.inscrito_id
           AND NEW.caminho_relativo =
               replace(numero_inscricao, '/', '_') || '/' || NEW.nome_arquivo
           AND NEW.nome_arquivo =
               (CASE NEW.tipo_documento WHEN 'fotografia' THEN 'ft_' ELSE 'pdf_' END)
               || lower(replace(numero_inscricao, '/', '_')) || '.' || NEW.formato)
BEGIN SELECT RAISE(ABORT, 'SICUMA:CAMINHO_DOCUMENTO'); END;

CREATE TRIGGER trg_documentos_imutavel BEFORE UPDATE ON documentos
BEGIN SELECT RAISE(ABORT, 'SICUMA:IMUTAVEL'); END;

CREATE TRIGGER trg_documentos_eliminacao_protegida BEFORE DELETE ON documentos
WHEN (SELECT autorizado FROM controlo_administrativo WHERE id = 1) IS NOT 1
BEGIN SELECT RAISE(ABORT, 'SICUMA:ELIMINACAO_NAO_AUTORIZADA'); END;
