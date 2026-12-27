# Sổ quỹ cơ sở

Ứng dụng desktop quản lý hai quỹ tiền mặt của một cơ sở: **Quỹ cơ sở** và **Quỹ nóng** (Quỹ 5 triệu).
Ghi thu, chi, chuyển/mượn giữa hai quỹ, chờ giải chi, sổ quỹ nóng theo tuần, mua ngoài (xuất hình PNG),
kiểm quỹ theo mệnh giá, báo cáo tháng, xuất sổ ra Excel (tồn đầu, thu, chi, tồn cuối từng khoản), thêm quỹ mới, sao lưu/khôi phục JSON và Excel.
Dữ liệu lưu trong SQLite trên máy, chạy offline. Bản gốc dạng HTML: `reference/So-quy-co-so.html`.

## Cài đặt môi trường

| | Linux (Ubuntu/Kubuntu) | Windows 10/11 |
|---|---|---|
| Rust | `curl https://sh.rustup.rs -sSf \| sh` | rustup-init.exe (MSVC) + Visual Studio Build Tools "Desktop development with C++" |
| Node.js | 20+ | 20+ |
| Thư viện hệ thống | `sudo apt install libwebkit2gtk-4.1-dev build-essential libssl-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev` | WebView2 (có sẵn trên Windows 10/11) |

Sau đó, trong thư mục repo: `npm ci`

## Lệnh

| Việc | Lệnh |
|---|---|
| Chạy thử (dev) | `npm run tauri dev` |
| Test nghiệp vụ + database | `cd src-tauri && cargo test` |
| Kiểm tra TypeScript + build giao diện | `npm run build` |
| Build bản cài đặt | `npm run tauri build` → `src-tauri/target/release/bundle/` (Linux: `.deb`, `.AppImage`; Windows: `.exe` NSIS, `.msi`) |
| Build Windows NSIS `.exe` | `npm run build:windows` (chạy trên Windows với Rust target MSVC) |
| Build Windows qua GitHub | Tab **Actions** → **Build Windows** → **Run workflow** (tự chạy khi có PR/tag `v*`); tải installer ở mục Artifacts `so-quy-windows-setup` |

Bản Windows phải build trên Windows (Tauri không hỗ trợ build chéo ổn định cho MSI/NSIS). Cài Rust stable với target `x86_64-pc-windows-msvc`, Node.js 20+ và Visual Studio Build Tools với workload **Desktop development with C++**, rồi chạy `npm ci` và `npm run build:windows`. Lệnh tạo NSIS installer; để build thêm MSI, chạy `npm run tauri build -- --bundles msi` trên Windows.

## Dữ liệu
- File database: `so-quy.db` trong thư mục dữ liệu ứng dụng
  (Linux `~/.local/share/vn.soquy.coso/`, Windows `%APPDATA%\vn.soquy.coso\`). Đường dẫn đầy đủ hiện ở tab **Dữ liệu**.
- **Sao lưu**: tab Dữ liệu → "Sao lưu toàn bộ (JSON)".
- **Excel**: tab Dữ liệu → "Xuất Excel" (4 sheet: Giao dịch, Danh mục, Số dư đầu, Kiểm quỹ). Có thể sửa hoặc thêm dòng trong Excel rồi nhập lại; dòng để trống cột "Mã" là giao dịch mới.
- **Khôi phục / nhập**: tab Dữ liệu → "Khôi phục / nhập file (JSON, Excel)". Đọc được cả file sao lưu của bản HTML cũ. Xem trước trước khi ghi, gộp theo mã, không xóa dòng nào.
  App kiểm tra file, cho xem trước số dòng mới/ghi đè, hỏi xác nhận, và chép database hiện tại vào `backups/` trước khi ghi.
  Khôi phục chỉ thêm hoặc ghi đè theo mã giao dịch, không xóa dòng nào.

## Cấu trúc
```
src-tauri/src/   Rust: calc.rs (nghiệp vụ), db.rs (SQLite), service.rs (ghi có kiểm tra), backup.rs (JSON), excel.rs (xuất/nhập .xlsx), lib.rs (lệnh Tauri)
src-tauri/tests/ Test database, giải chi, sao lưu/khôi phục, Excel, quỹ tự tạo
src/             Giao diện TypeScript, mỗi file một nhóm màn hình
reference/       File HTML gốc
docs/            PROJECT_STATUS.md: quyết định, trạng thái, bàn giao giữa các agent
```
Hướng dẫn cho AI agent: `AGENTS.md`.
