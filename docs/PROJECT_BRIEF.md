# Project Brief

## Product
- Name: Sổ quỹ cơ sở
- Problem it solves: theo dõi hai quỹ tiền mặt (Quỹ cơ sở, Quỹ nóng) của một chi nhánh, thay cho trang HTML chạy trong Claude.
- Type: desktop
- Target OS: Windows 10/11 x64, Linux

## Scope
- Must have: mọi chức năng của `reference/So-quy-co-so.html`, SQLite local, offline, tiếng Việt, đọc file sao lưu của bản HTML.
- Not now: đồng bộ cloud, nhiều người dùng, đăng nhập, macOS.

## Technical choices
- Language / framework: Rust + Tauri 2, TypeScript + Vite (không framework UI)
- Database: SQLite (rusqlite, bundled)
- External services: none

## Commands
| Task | Linux | Windows |
|---|---|---|
| Setup | `npm ci` | `npm ci` |
| Build | `npm run tauri build` | `npm run tauri build` |
| Test | `cd src-tauri && cargo test` ; `npm run build` | same |
| Run | `npm run tauri dev` | `npm run tauri dev` |

## Notes
Chi tiết, quyết định nghiệp vụ và trạng thái: `docs/PROJECT_STATUS.md`.
