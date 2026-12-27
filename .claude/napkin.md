# Napkin Runbook

## Curation Rules

- Re-prioritize on every read.
- Keep recurring, high-value notes only.
- Max 10 items per category.
- Each item includes date + "Do instead:" line.

## Execution & Validation (Highest Priority)

1. **[2026-12-26] Work is gated phase by phase (Etapa → F1…F6)**
   Do instead: present analysis + plan without touching files, wait for explicit authorization, implement only that phase, stop with a report (files, steps, tests, limitations, divergences) and never start the next phase on your own.
2. **[2026-12-26] Rust commands pick the wrong rustc (MacPorts 1.95 shadows rustup)**
   Do instead: prefix every Rust command with `export PATH="$HOME/.cargo/bin:$PATH"` and run from `src-tauri/`.
3. **[2026-12-26] Full regression = 4 checks, always reported with numbers**
   Do instead: run `cargo test --offline`, `cargo clippy --offline --all-targets -- -D warnings`, `cargo fmt --check`, and from the repo root `node --test tests/*.test.mjs`.
4. **[2026-12-26] macOS tests never validate Windows behaviour**
   Do instead: put Windows-only code behind `#[cfg(windows)]`, write its tests marked "aguarda execução em Windows", and close with "Validada só em macOS — validação Windows pendente" until real Windows results exist.
5. **[2026-12-26] Tests can pass for the wrong reason**
   Do instead: assert the exact rejection motive (`Nv("…")`, error code), and check that builders really reach the limit (e.g. XRef `/Size` follows the added rows).
6. **[2026-12-26] First release build (bundled SQLite + Tauri) takes >10 min**
   Do instead: start `cargo test --release --no-run` with `run_in_background` and wait for the notification; measurements: `cargo test --release --lib -- --ignored medir_pdf --nocapture`.
7. **[2026-12-18] Stack is Tauri 2 + Rust + SQLite + vanilla HTML/CSS/JS**
   Do instead: keep frontend, Tauri Commands and SQLite/file access separated; no frameworks, TypeScript, browser storage or Base64.

## Shell & Command Reliability

1. **[2026-12-26] `cargo fmt` reformats old files; rustfmt also rewrites text that edit scripts match**
   Do instead: run `rustfmt --edition 2021 <touched files>` only, then re-read before the next scripted edit.
2. **[2026-12-26] Python edit scripts fail silently mid-way in a shell chain**
   Do instead: use `assert s.count(old)==1` before each replace and chain dependent commands with `&&`; on assertion failure nothing was written, re-check the current text.
3. **[2026-12-26] Byte offsets break when PDF bytes go through `String::from_utf8_lossy`**
   Do instead: search positions directly in `&[u8]` (`windows().position`).
4. **[2026-12-26] `diskutil info <path>` rejects arbitrary paths**
   Do instead: get the mount point with `df -P <path>` first, then `diskutil info <mount>`.

## Domain Behavior Guardrails

1. **[2026-12-26] Real app data dir must never be touched by tests**
   Do instead: use `TempDir` in tests and `SICUMA_DATA_DIR=<absolute temp dir>` for `npm run tauri dev`; real dir is `~/Library/Application Support/ao.sicuma.app`.
2. **[2026-12-26] DB protections (immutability triggers, applied migrations) are fixed**
   Do instead: never edit an applied migration (add `000N_…`); to adulterate data in a test, do it only in the temp DB inside a transaction and recreate the trigger from its original `sqlite_master` SQL.
3. **[2026-12-26] `unsafe`, new dependencies and new limits need prior approval**
   Do instead: present justification (API verified in crate source, isolation, SAFETY) and wait; only 2 `unsafe` blocks are approved (`plataforma::identidade`, `plataforma::protocolo_remoto`).
4. **[2026-12-26] Compensation/cleanup must never delete pre-existing data**
   Do instead: delete only paths created by the current operation and confirmed by physical identity; on doubt return `DOC_ESTADO_INCERTO` and delete nothing.
5. **[2026-12-26] User-provided personal files (e.g. CV PDF) are not fixtures**
   Do instead: analyse them locally from a scratch crate, report structure/metrics only, never copy them into the repo or print their content.
6. **[2026-12-26] PDF analyser is technical validation only**
   Do instead: never add OCR/BI recognition; `validar_bi() == Ok` means structure, limits and active-content policy passed — the operator confirms the document visually.
7. **[2026-12-18] SICUMA decisions remain context-bound**
   Do instead: implement only approved requirements and mark unresolved rules (administrative number, states) as proposals.

## User Directives

1. **[2026-12-26] Git is the user's**
   Do instead: never run `git add/commit/reset/clean` or anything that changes history; read-only `git log/status/diff` is fine; the user commits each approved phase.
2. **[2026-12-26] Answers in Portuguese (Angola), short, with real results**
   Do instead: never claim tests passed without running them; distinguish old vs new failures and state environment limits.
3. **[2026-12-26] Production is Windows; development is macOS Intel (Monterey)**
   Do instead: prioritise Windows/NTFS semantics (hard links, ACL, sync, junctions) in file-system decisions and document macOS-only evidence as such.
