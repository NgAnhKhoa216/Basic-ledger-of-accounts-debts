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

fn lock_raw<'a>(s: &'a State<AppState>) -> R<std::sync::MutexGuard<'a, Connection>> {
    s.conn.lock().map_err(|_| "Cơ sở dữ liệu đang bận, thử lại.".to_string())
}

/// The database for a command that needs `need`: once an account exists, only after a login, and only for a role that allows it.
fn lock_as<'a>(s: &'a State<AppState>, need: db::Need) -> R<std::sync::MutexGuard<'a, Connection>> {
    let conn = lock_raw(s)?;
    db::require(&conn, need)?;
    Ok(conn)
}

fn lock<'a>(s: &'a State<AppState>) -> R<std::sync::MutexGuard<'a, Connection>> {
    lock_as(s, db::Need::Read)
}

fn lock_w<'a>(s: &'a State<AppState>) -> R<std::sync::MutexGuard<'a, Connection>> {
    lock_as(s, db::Need::Write)
}

fn lock_admin<'a>(s: &'a State<AppState>) -> R<std::sync::MutexGuard<'a, Connection>> {
    lock_as(s, db::Need::Admin)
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
    db::save_muc(&mut *lock_admin(&state)?, &list)
}

#[tauri::command]
fn get_muc_rows(state: State<AppState>, fund: Fund, name: String) -> R<Vec<calc::RefundRow>> {
    let conn = lock(&state)?;
    Ok(calc::muc_rows(&db::all_tx(&conn)?, fund, &name, &db::get_muc(&conn)?, today()))
}

#[tauri::command]
/// by: "day", "week" (both inside `month`) or "month" (every month of that year).
fn get_report(state: State<AppState>, fund: Fund, month: String, by: String) -> R<Vec<calc::DayRow>> {
    if !valid_month(&month) {
        return Err("Chọn tháng.".into());
    }
    let (txs, cfg) = load(&*lock(&state)?)?;
    Ok(match by.as_str() {
        "week" => calc::by_period(calc::fund_month(&txs, &cfg, fund, &calc::month_days(&month)), false),
        "month" => calc::by_period(calc::fund_month(&txs, &cfg, fund, &calc::year_days(&month)), true),
        _ => calc::fund_month(&txs, &cfg, fund, &calc::month_days(&month)),
    })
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
    service::save_tx(&mut *lock_w(&state)?, &input, &today_iso(), now_ms())
}

#[tauri::command]
fn repay_loan(state: State<AppState>, amount: i64) -> R<Tx> {
    service::repay_loan(&mut *lock_w(&state)?, amount, &today_iso(), now_ms())
}

#[tauri::command]
fn delete_tx(state: State<AppState>, id: String) -> R<()> {
    db::delete_tx(&*lock_admin(&state)?, &id)
}

#[tauri::command]
fn refund(state: State<AppState>, id: String) -> R<Tx> {
    let now = now_ms();
    db::refund(&mut *lock_w(&state)?, &id, &today_iso(), &service::new_id(now), now)
}

/// Giải chi one group ("Mua ngoài ngày 15/12 - 20/12" or "Quỹ nóng ngày …") with a single THU.
#[tauri::command]
fn refund_group(state: State<AppState>, ids: Vec<String>, date: String) -> R<Tx> {
    let mut conn = lock_w(&state)?;
    let txs = db::all_tx(&conn)?;
    let items: Vec<&Tx> = ids.iter().filter_map(|id| txs.iter().find(|t| &t.id == id)).collect();
    let first = items.first().ok_or("Không tìm thấy khoản chi này.")?;
    let muc = db::get_muc(&conn)?;
    let name = calc::group_name(first, &muc);
    let name = if items.iter().all(|t| calc::group_name(t, &muc) == name) { name } else { first.fund.map(Fund::name).unwrap_or("").to_string() };
    let noidung = format!("Giải chi {}", calc::group_label(&name, &items));
    let ghichu = format!("Hoàn {} khoản chi", ids.len());
    let now = now_ms();
    db::refund_many(&mut conn, &ids, &noidung, &ghichu, &date, &service::new_id(now), now)
}

/// Tick "Đã làm hồ sơ" for a whole week (cat = None) or one category of it.
#[tauri::command]
fn set_week_hoso(state: State<AppState>, fund: Fund, week: String, cat: Option<String>, val: bool) -> R<usize> {
    let mut conn = lock_w(&state)?;
    let (txs, cfg) = load(&conn)?;
    let ids = calc::hoso_scope(&txs, &cfg, fund, &week, cat.as_deref());
    db::set_hoso(&mut conn, &ids, val, &today_iso())
}

/// Tick "Đã làm hồ sơ tuần" for one mục: every chi of that mục in that week, in one transaction.
#[tauri::command]
fn set_muc_week_hoso(state: State<AppState>, fund: Fund, name: String, week: String, val: bool) -> R<usize> {
    let mut conn = lock_w(&state)?;
    let ids = calc::muc_week_ids(&db::all_tx(&conn)?, fund, &name, &db::get_muc(&conn)?, &week);
    db::set_hoso(&mut conn, &ids, val, &today_iso())
}

#[tauri::command]
fn add_fund(state: State<AppState>, name: String, weekly: bool, start: FundCfg) -> R<FundInfo> {
    service::add_fund(&mut *lock_admin(&state)?, &name, weekly, &start, now_ms())
}

#[tauri::command]
fn save_config(state: State<AppState>, config: Config) -> R<()> {
    service::save_config(&mut *lock_admin(&state)?, &config)
}

#[tauri::command]
fn save_categories(state: State<AppState>, list: Vec<String>) -> R<Vec<String>> {
    db::save_categories(&mut *lock_admin(&state)?, &list)
}

#[tauri::command]
fn save_count(state: State<AppState>, fund: Fund, date: String, qty: BTreeMap<String, i64>, reason: String) -> R<CashCount> {
    service::save_count(&mut *lock_w(&state)?, fund, &date, &qty, &reason, now_ms())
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
    let mut conn = lock_admin(&state)?;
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

// ---------- đăng nhập, lịch sử, hình ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthState {
    /// Accounts exist, so the app asks for a login.
    login_on: bool,
    /// Who is logged in ("" for nobody) and their role ("admin" when login is off).
    user: String,
    role: String,
    users: Vec<db::UserInfo>,
}

fn auth_of(conn: &Connection) -> R<AuthState> {
    let users = db::list_users(conn)?;
    let user = db::session_user(conn)?;
    let role = if users.is_empty() { "admin".into() } else { users.iter().find(|u| u.name == user).map(|u| u.role.clone()).unwrap_or_default() };
    Ok(AuthState { login_on: !users.is_empty(), user, role, users })
}

#[tauri::command]
fn auth_state(state: State<AppState>) -> R<AuthState> {
    auth_of(&*lock_raw(&state)?)
}

#[tauri::command]
fn login(state: State<AppState>, name: String, password: String) -> R<AuthState> {
    let conn = lock_raw(&state)?;
    let user = db::check_login(&conn, &name, &password)?.ok_or("Sai tên đăng nhập hoặc mật khẩu.")?;
    db::set_session_user(&conn, &user)?;
    auth_of(&conn)
}

#[tauri::command]
fn logout(state: State<AppState>) -> R<AuthState> {
    let conn = lock_raw(&state)?;
    db::set_session_user(&conn, "")?;
    auth_of(&conn)
}

/// Add an account, change its password or its role. Anyone may change their own password;
/// everything else is for admin. The first account is admin, turns the login on and is logged in.
#[tauri::command]
fn save_user(state: State<AppState>, name: String, password: String, role: Option<String>) -> R<AuthState> {
    let conn = lock(&state)?;
    let me = db::session_user(&conn)?;
    let own = !me.is_empty() && me.eq_ignore_ascii_case(name.trim());
    if !own || role.is_some() {
        db::require(&conn, db::Need::Admin)?;
    }
    let exists = db::list_users(&conn)?.iter().any(|u| u.name.eq_ignore_ascii_case(name.trim()));
    if !exists || !password.is_empty() {
        db::put_user(&conn, &name, &password, &service::new_id(now_ms()), now_ms())?;
    }
    if let Some(r) = role {
        db::set_role(&conn, &name, &r)?;
    }
    if db::session_user(&conn)?.is_empty() {
        db::set_session_user(&conn, name.trim())?;
    }
    auth_of(&conn)
}

/// Remove an account. Removing the last one turns the login off.
#[tauri::command]
fn delete_user(state: State<AppState>, name: String) -> R<AuthState> {
    let conn = lock_admin(&state)?;
    db::delete_user(&conn, &name)?;
    if db::list_users(&conn)?.is_empty() {
        db::set_session_user(&conn, "")?;
    }
    auth_of(&conn)
}

#[tauri::command]
fn get_history(state: State<AppState>, tx_id: Option<String>) -> R<Vec<db::HistoryRow>> {
    db::list_history(&*lock(&state)?, tx_id.as_deref(), 500)
}

#[tauri::command]
fn get_images(state: State<AppState>, tx_id: String) -> R<Vec<db::TxImage>> {
    db::images(&*lock(&state)?, Some(&tx_id))
}

#[tauri::command]
fn image_counts(state: State<AppState>) -> R<BTreeMap<String, i64>> {
    db::image_counts(&*lock(&state)?)
}

#[tauri::command]
fn add_images(state: State<AppState>, tx_id: String, paths: Vec<String>) -> R<usize> {
    let mut conn = lock_w(&state)?;
    db::get_tx(&conn, &tx_id)?.ok_or("Giao dịch này không còn nữa.")?;
    let tx = db::begin(&mut conn)?;
    for p in &paths {
        db::put_image(&tx, &service::read_image(p, &tx_id, now_ms())?)?;
    }
    db::commit(tx)?;
    Ok(paths.len())
}

#[tauri::command]
fn delete_image(state: State<AppState>, id: String) -> R<()> {
    db::delete_image(&*lock_w(&state)?, &id)
}

// ---------- khoản mượn ----------

#[tauri::command]
fn get_loans(state: State<AppState>) -> R<Vec<calc::LoanRow>> {
    let conn = lock(&state)?;
    Ok(calc::loan_rows(&db::all_loans(&conn)?, &db::all_tx(&conn)?))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn add_loan(state: State<AppState>, fund: Fund, dir: String, person: String, amount: i64, date: String, note: String) -> R<calc::LoanRow> {
    service::add_loan(&mut *lock_w(&state)?, fund, &dir, &person, amount, &date, &note, &today_iso(), now_ms())
}

#[tauri::command]
fn pay_back_loan(state: State<AppState>, id: String, date: String) -> R<Tx> {
    service::pay_back_loan(&mut *lock_w(&state)?, &id, &date, &today_iso(), now_ms())
}

/// Removes the pay-back row, so only admin (like any delete).
#[tauri::command]
fn undo_pay_back(state: State<AppState>, id: String) -> R<()> {
    service::undo_pay_back(&mut *lock_admin(&state)?, &id)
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
            set_muc_week_hoso,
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
            auth_state,
            login,
            logout,
            save_user,
            delete_user,
            get_history,
            get_images,
            image_counts,
            add_images,
            delete_image,
            get_loans,
            add_loan,
            pay_back_loan,
            undo_pay_back,
        ])
        .run(tauri::generate_context!())
        .expect("không khởi động được ứng dụng");
}
