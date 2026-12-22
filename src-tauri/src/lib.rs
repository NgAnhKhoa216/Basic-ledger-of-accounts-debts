//! Sổ quỹ cơ sở — desktop backend.
//! `calc` = business rules (pure), `db` = SQLite, `service` = validated writes, `backup` = JSON/CSV,
//! this file = Tauri commands the frontend calls.

pub mod backup;
pub mod calc;
pub mod db;
pub mod excel;
pub mod model;
pub mod service;

use model::*;
use rusqlite::Connection;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Manager, State};

pub struct AppState {
    conn: Mutex<Connection>,
    db_path: PathBuf,
}

type R<T> = Result<T, String>;

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

fn today_iso() -> String {
    today().format("%Y-%m-%d").to_string()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn lock<'a>(s: &'a State<AppState>) -> R<std::sync::MutexGuard<'a, Connection>> {
    s.conn.lock().map_err(|_| "Cơ sở dữ liệu đang bận, thử lại.".to_string())
}

fn load(conn: &Connection) -> R<(Vec<Tx>, Config)> {
    Ok((db::all_tx(conn)?, db::get_config(conn)?))
}

fn write_file(path: &str, data: &[u8]) -> R<()> {
    std::fs::write(path, data).map_err(|e| format!("Không ghi được file: {e}"))
}

// ---------- reads ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    today: String,
    db_path: String,
    categories: Vec<String>,
    config: Config,
    funds: Vec<FundInfo>,
}

#[tauri::command]
fn app_info(state: State<AppState>) -> R<AppInfo> {
    let conn = lock(&state)?;
    Ok(AppInfo {
        today: today_iso(),
        db_path: state.db_path.display().to_string(),
        categories: db::get_categories(&conn)?,
        config: db::get_config(&conn)?,
        funds: db::list_funds(&conn)?,
    })
}

#[tauri::command]
fn get_overview(state: State<AppState>) -> R<calc::Overview> {
    let (txs, cfg) = load(&*lock(&state)?)?;
    Ok(calc::overview(&txs, &cfg, today()))
}

#[tauri::command]
fn get_ledger(state: State<AppState>, fund: Fund, month: String, q: String) -> R<calc::Ledger> {
    let (txs, cfg) = load(&*lock(&state)?)?;
    Ok(calc::ledger(&txs, &cfg, fund, &month, &q, today()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WeeksView {
    has_cfg: bool,
    balance: Option<i64>,
    weeks: Vec<calc::Week>,
}

#[tauri::command]
fn get_weeks(state: State<AppState>, fund: Fund) -> R<WeeksView> {
    let (txs, cfg) = load(&*lock(&state)?)?;
    Ok(WeeksView {
        has_cfg: cfg.get(fund).is_some(),
        balance: calc::fund_balance(&txs, &cfg, fund),
        weeks: calc::build_weeks(&txs, &cfg, fund),
    })
}

#[tauri::command]
fn get_refunds(state: State<AppState>) -> R<Vec<calc::RefundGroup>> {
    let conn = lock(&state)?;
    Ok(calc::refund_groups(&db::all_tx(&conn)?, &db::get_muc(&conn)?, today()))
}

#[tauri::command]
fn get_muc(state: State<AppState>) -> R<Vec<String>> {
    db::get_muc(&*lock(&state)?)
}

#[tauri::command]
fn save_muc(state: State<AppState>, list: Vec<String>) -> R<Vec<String>> {
    db::save_muc(&mut *lock(&state)?, &list)
}

#[tauri::command]
fn get_muc_rows(state: State<AppState>, fund: Fund, name: String) -> R<Vec<calc::RefundRow>> {
    let conn = lock(&state)?;
    Ok(calc::muc_rows(&db::all_tx(&conn)?, fund, &name, &db::get_muc(&conn)?, today()))
}

#[tauri::command]
fn get_report(state: State<AppState>, fund: Fund, month: String) -> R<Vec<calc::DayRow>> {
    if !valid_month(&month) {
        return Err("Chọn tháng.".into());
    }
    let (txs, cfg) = load(&*lock(&state)?)?;
    Ok(calc::fund_month(&txs, &cfg, fund, &calc::month_days(&month)))
}

#[tauri::command]
fn count_preview(state: State<AppState>, fund: Fund, date: String, qty: BTreeMap<String, i64>) -> R<calc::CountResult> {
    let (txs, cfg) = load(&*lock(&state)?)?;
    Ok(calc::count_result(&txs, &cfg, fund, &date, &qty))
}

#[tauri::command]
fn list_counts(state: State<AppState>) -> R<Vec<CashCount>> {
    db::all_counts(&*lock(&state)?)
}

// ---------- writes ----------

#[tauri::command]
fn save_tx(state: State<AppState>, input: service::TxInput) -> R<Tx> {
    service::save_tx(&mut *lock(&state)?, &input, &today_iso(), now_ms())
}

#[tauri::command]
fn repay_loan(state: State<AppState>, amount: i64) -> R<Tx> {
    service::repay_loan(&mut *lock(&state)?, amount, &today_iso(), now_ms())
}

#[tauri::command]
fn delete_tx(state: State<AppState>, id: String) -> R<()> {
    db::delete_tx(&*lock(&state)?, &id)
}

#[tauri::command]
fn refund(state: State<AppState>, id: String) -> R<Tx> {
    let now = now_ms();
    db::refund(&mut *lock(&state)?, &id, &today_iso(), &service::new_id(now), now)
}

/// Giải chi one group ("Mua ngoài ngày 15/12 - 20/12" or "Quỹ nóng ngày …") with a single THU.
#[tauri::command]
fn refund_group(state: State<AppState>, ids: Vec<String>) -> R<Tx> {
    let mut conn = lock(&state)?;
    let txs = db::all_tx(&conn)?;
    let items: Vec<&Tx> = ids.iter().filter_map(|id| txs.iter().find(|t| &t.id == id)).collect();
    let first = items.first().ok_or("Không tìm thấy khoản chi này.")?;
    let muc = db::get_muc(&conn)?;
    let name = calc::group_name(first, &muc);
    let name = if items.iter().all(|t| calc::group_name(t, &muc) == name) { name } else { first.fund.map(Fund::name).unwrap_or("").to_string() };
    let noidung = format!("Giải chi {}", calc::group_label(&name, &items));
    let ghichu = format!("Hoàn {} khoản chi", ids.len());
    let now = now_ms();
    db::refund_many(&mut conn, &ids, &noidung, &ghichu, &today_iso(), &service::new_id(now), now)
}

/// Tick "Đã làm hồ sơ" for a whole week (cat = None) or one category of it.
#[tauri::command]
fn set_week_hoso(state: State<AppState>, fund: Fund, week: String, cat: Option<String>, val: bool) -> R<usize> {
    let mut conn = lock(&state)?;
    let (txs, cfg) = load(&conn)?;
    let ids = calc::hoso_scope(&txs, &cfg, fund, &week, cat.as_deref());
    db::set_hoso(&mut conn, &ids, val, &today_iso())
}

#[tauri::command]
fn add_fund(state: State<AppState>, name: String, weekly: bool, start: FundCfg) -> R<FundInfo> {
    service::add_fund(&mut *lock(&state)?, &name, weekly, &start, now_ms())
}

#[tauri::command]
fn save_config(state: State<AppState>, config: Config) -> R<()> {
    service::save_config(&mut *lock(&state)?, &config)
}

#[tauri::command]
fn save_categories(state: State<AppState>, list: Vec<String>) -> R<Vec<String>> {
    db::save_categories(&mut *lock(&state)?, &list)
}

#[tauri::command]
fn save_count(state: State<AppState>, fund: Fund, date: String, qty: BTreeMap<String, i64>, reason: String) -> R<CashCount> {
    service::save_count(&mut *lock(&state)?, fund, &date, &qty, &reason, now_ms())
}

// ---------- files ----------

/// Sổ of one fund in the user's workbook layout, for one month or (month = None) since the start date.
#[tauri::command]
fn export_report_xlsx(state: State<AppState>, fund: Fund, month: Option<String>, path: String) -> R<usize> {
    if month.as_deref().is_some_and(|m| !valid_month(m)) {
        return Err("Chọn tháng.".into());
    }
    let (txs, cfg) = load(&*lock(&state)?)?;
    excel::report(&txs, &cfg, fund, month.as_deref(), &path)
}

#[tauri::command]
fn backup_json(state: State<AppState>, path: String) -> R<usize> {
    let conn = lock(&state)?;
    let text = backup::export_json(&conn, &chrono::Utc::now().to_rfc3339())?;
    write_file(&path, text.as_bytes())?;
    Ok(db::all_tx(&conn)?.len())
}

#[tauri::command]
fn export_xlsx(state: State<AppState>, path: String) -> R<usize> {
    excel::export(&*lock(&state)?, &path)
}

fn read_backup(path: &str) -> R<backup::Parsed> {
    if path.to_lowercase().ends_with(".xlsx") {
        return excel::parse(path, chrono::Utc::now().timestamp_millis());
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("Không đọc được file: {e}"))?;
    backup::parse(&text)
}

#[tauri::command]
fn restore_preview(state: State<AppState>, path: String) -> R<backup::Preview> {
    let p = read_backup(&path)?;
    backup::preview(&*lock(&state)?, &p)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RestoreResult {
    written: usize,
    safety_copy: String,
}

/// Restore after the user confirmed the preview. The current database is copied first.
#[tauri::command]
fn restore_apply(state: State<AppState>, path: String) -> R<RestoreResult> {
    let p = read_backup(&path)?;
    let mut conn = lock(&state)?;
    let dir = state.db_path.parent().map(|d| d.join("backups")).ok_or("Không tìm thấy thư mục dữ liệu.")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục sao lưu: {e}"))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
    let base = format!("truoc-khoi-phuc-{stamp}");
    let mut copy = dir.join(format!("{base}.db"));
    let mut suffix = 1_u32;
    while copy.exists() {
        copy = dir.join(format!("{base}-{suffix}.db"));
        suffix += 1;
    }
    db::snapshot_new(&conn, &copy)?;
    let written = backup::apply(&mut conn, &p)?;
    Ok(RestoreResult { written, safety_copy: copy.display().to_string() })
}

#[tauri::command]
fn save_png(path: String, data: Vec<u8>) -> R<()> {
    if !data.starts_with(b"\x89PNG") {
        return Err("Dữ liệu hình không hợp lệ.".into());
    }
    write_file(&path, &data)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join("so-quy.db");
            let conn = db::open(&db_path).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            app.manage(AppState { conn: Mutex::new(conn), db_path });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            get_overview,
            get_ledger,
            get_weeks,
            get_refunds,
            get_muc,
            save_muc,
            get_muc_rows,
            get_report,
            count_preview,
            list_counts,
            save_tx,
            repay_loan,
            delete_tx,
            refund,
            refund_group,
            set_week_hoso,
            add_fund,
            save_config,
            save_categories,
            save_count,
            export_report_xlsx,
            backup_json,
            export_xlsx,
            restore_preview,
            restore_apply,
            save_png,
        ])
        .run(tauri::generate_context!())
        .expect("không khởi động được ứng dụng");
}
