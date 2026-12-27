-- SICUMA — migração 0002: SHA-256 do conteúdo de cada documento (Etapa 04).
-- NULL só nos documentos gravados antes desta migração: os registos são imutáveis, por isso não
-- se preenche depois. A partir daqui é obrigatório (trigger).
ALTER TABLE documentos ADD COLUMN sha256 TEXT
    CHECK (sha256 IS NULL OR (length(sha256) = 64 AND sha256 NOT GLOB '*[^0-9a-f]*'));

CREATE TRIGGER trg_documentos_sha256_obrigatorio BEFORE INSERT ON documentos
WHEN NEW.sha256 IS NULL
BEGIN SELECT RAISE(ABORT, 'SICUMA:SHA256_OBRIGATORIO'); END;
