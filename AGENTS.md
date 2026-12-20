# Instructions for AI Agents

This repo is **Sổ quỹ cơ sở**, a personal desktop app (Tauri 2 + Rust + SQLite + Vanilla TypeScript)
ported from `reference/So-quy-co-so.html`. Three agents may work on it: Claude Code, OpenAI Codex, Google Antigravity.
No agent can call another one. Hand work over through Git and `docs/PROJECT_STATUS.md`.

## Before you change anything
1. Read this file, `docs/PROJECT_STATUS.md` (status, decisions, open tasks) and `README.md` (commands).
2. Run `git status` and `git log --oneline -10`. Do not overwrite uncommitted work you did not write.
3. Pick a task from "Việc tiếp theo" in `docs/PROJECT_STATUS.md`, or the one the user gave you.

## Where things live
- `src-tauri/src/calc.rs` — every business rule (balances, weeks, reminders, reports, kiểm quỹ). Pure functions.
- `src-tauri/src/db.rs` — SQLite schema, migrations, reads/writes, giải chi transaction.
- `src-tauri/src/service.rs` — validated writes (form input → stored row, kiểm quỹ, số dư đầu).
- `src-tauri/src/backup.rs` — JSON backup/restore (reads the HTML app's files) and CSV.
- `src-tauri/src/lib.rs` — Tauri commands (the only API the UI can call).
- `src/` — UI. `api.ts` (types + command wrappers), one file per screen group, `util.ts` for formatting.
- Tests: `src-tauri/src/calc/tests.rs` (rules) and `src-tauri/tests/storage.rs` (database, restore, CSV).

## Rules
1. Money is `i64` đồng in Rust and SQLite. Never use floats for money.
2. Business math lives in Rust. The UI only formats what Rust returns.
3. Do not change a business rule of the HTML without writing it down in `docs/PROJECT_STATUS.md` ("Quyết định nghiệp vụ").
4. Writes that touch several rows run in one SQLite transaction.
5. Schema changes: append a new step to `MIGRATIONS` in `db.rs`. Never edit a shipped step, never delete the database.
6. Add or update a test with every rule change. Run `cargo test` (in `src-tauri/`) and `npm run build` before saying it works, and report the output.
7. Keep it simple: no servers, no cloud, no auth, no new framework, no new dependency without a clear reason.
8. Commit in meaningful steps. Push only to a feature branch, never force-push `main`.
9. Write requests to other agents and replies in the "Hộp thư giữa các agent" section of `docs/PROJECT_STATUS.md`.
10. Before you stop (quota, context), update "Trạng thái" and "Bàn giao" in `docs/PROJECT_STATUS.md` with the exact Git state.
11. Never claim another agent did something you have not checked in Git.
