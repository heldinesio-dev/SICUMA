-- SICUMA — migração 0003: histórico dos dados da CAP (Etapa 08).
-- Cada comprovativo usa os dados que valiam quando o inscrito foi registado, mesmo que a
-- configuração mude depois. Só se acrescentam linhas.
-- O código da CAP não está aqui: já faz parte do número de inscrição.
CREATE TABLE cap_historico (
    id                 INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    -- Último inscrito que já existia: estes dados valem para os ids seguintes. Usa-se o id, e não
    -- a data, porque não depende do relógio nem de duas operações no mesmo segundo.
    ultimo_inscrito_id INTEGER NOT NULL CHECK (ultimo_inscrito_id >= 0),
    provincia          TEXT NOT NULL CHECK (length(trim(provincia)) > 0),
    municipio          TEXT NOT NULL CHECK (length(trim(municipio)) > 0),
    divisao            TEXT NOT NULL CHECK (length(trim(divisao)) > 0),
    responsavel        TEXT NOT NULL CHECK (length(trim(responsavel)) > 0),
    registado_em       TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

CREATE TRIGGER trg_cap_historico_imutavel BEFORE UPDATE ON cap_historico
BEGIN SELECT RAISE(ABORT, 'SICUMA:IMUTAVEL'); END;

CREATE TRIGGER trg_cap_historico_sem_delete BEFORE DELETE ON cap_historico
BEGIN SELECT RAISE(ABORT, 'SICUMA:IMUTAVEL'); END;

-- Instalações já configuradas: não há registo de valores anteriores, por isso os actuais valem para
-- todos os inscritos existentes.
INSERT INTO cap_historico (ultimo_inscrito_id, provincia, municipio, divisao, responsavel)
SELECT 0, p.valor, m.valor, d.valor, r.valor
  FROM configuracao p, configuracao m, configuracao d, configuracao r
 WHERE p.chave = 'cap.provincia' AND m.chave = 'cap.municipio'
   AND d.chave = 'cap.divisao'   AND r.chave = 'cap.responsavel';
