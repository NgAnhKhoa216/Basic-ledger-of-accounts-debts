//! SQLite storage. Schema upgrades run in order by `PRAGMA user_version`.
//! Every write that touches more than one row runs inside one transaction.

use crate::model::*;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use std::path::Path;

pub type Result<T> = std::result::Result<T, String>;

fn err(e: rusqlite::Error) -> String {
    format!("Lỗi cơ sở dữ liệu: {e}")
}

/// Schema steps. Append new steps at the end; never edit a step that has shipped.
const MIGRATIONS: &[&str] = &[
    // v1
    r#"
    CREATE TABLE transactions (
        id          TEXT PRIMARY KEY,
        date        TEXT NOT NULL,
        type        TEXT NOT NULL CHECK (type IN ('thu','chi','chuyen')),
        fund        TEXT CHECK (fund IN ('qcs','q5')),
        from_fund   TEXT CHECK (from_fund IN ('qcs','q5')),
        to_fund     TEXT CHECK (to_fund IN ('qcs','q5')),
        amount      INTEGER NOT NULL,
        qty         INTEGER NOT NULL DEFAULT 1,
        dvt         TEXT NOT NULL DEFAULT '',
        dongia      INTEGER,
        noidung     TEXT NOT NULL DEFAULT '',
        danhmuc     TEXT NOT NULL DEFAULT '',
        nguoigd     TEXT NOT NULL DEFAULT '',
        ghichu      TEXT NOT NULL DEFAULT '',
        hoso        INTEGER NOT NULL DEFAULT 0,
        hoso_date   TEXT NOT NULL DEFAULT '',
        cho         INTEGER NOT NULL DEFAULT 0,
        da_ve       TEXT NOT NULL DEFAULT '',
        ve_ref      TEXT NOT NULL DEFAULT '',
        created_at  INTEGER NOT NULL
    );
    CREATE INDEX idx_tx_date ON transactions(date, created_at);
    CREATE INDEX idx_tx_fund ON transactions(fund, date);
    CREATE INDEX idx_tx_waiting ON transactions(type, da_ve);
    CREATE TABLE fund_config (
        fund        TEXT PRIMARY KEY CHECK (fund IN ('qcs','q5')),
        start_date  TEXT NOT NULL,
        opening     INTEGER NOT NULL
    );
    CREATE TABLE categories (
        position    INTEGER PRIMARY KEY,
        name        TEXT NOT NULL UNIQUE
    );
    CREATE TABLE cash_counts (
        id          TEXT PRIMARY KEY,
        date        TEXT NOT NULL,
        fund        TEXT NOT NULL CHECK (fund IN ('qcs','q5')),
        qty_json    TEXT NOT NULL,
        total       INTEGER NOT NULL,
        book        INTEGER NOT NULL,
        diff        INTEGER NOT NULL,
        reason      TEXT NOT NULL DEFAULT '',
        saved_at    INTEGER NOT NULL
    );
    CREATE INDEX idx_counts_date ON cash_counts(date);
    "#,
    // v2: funds the user adds. The fund columns lose their fixed ('qcs','q5') check; codes are
    // checked against the funds table in Rust instead. Tables are rebuilt the way SQLite documents.
    r#"
    CREATE TABLE funds (
        position    INTEGER PRIMARY KEY,
        code        TEXT NOT NULL UNIQUE,
        name        TEXT NOT NULL UNIQUE,
        weekly      INTEGER NOT NULL DEFAULT 0
    );
    INSERT INTO funds (position, code, name, weekly) VALUES (0, 'qcs', 'Quỹ cơ sở', 0), (1, 'q5', 'Quỹ nóng', 1);

    CREATE TABLE transactions_v2 (
        id          TEXT PRIMARY KEY,
        date        TEXT NOT NULL,
        type        TEXT NOT NULL CHECK (type IN ('thu','chi','chuyen')),
        fund        TEXT,
        from_fund   TEXT,
        to_fund     TEXT,
        amount      INTEGER NOT NULL,
        qty         INTEGER NOT NULL DEFAULT 1,
        dvt         TEXT NOT NULL DEFAULT '',
        dongia      INTEGER,
        noidung     TEXT NOT NULL DEFAULT '',
        danhmuc     TEXT NOT NULL DEFAULT '',
        nguoigd     TEXT NOT NULL DEFAULT '',
        ghichu      TEXT NOT NULL DEFAULT '',
        hoso        INTEGER NOT NULL DEFAULT 0,
        hoso_date   TEXT NOT NULL DEFAULT '',
        cho         INTEGER NOT NULL DEFAULT 0,
        da_ve       TEXT NOT NULL DEFAULT '',
        ve_ref      TEXT NOT NULL DEFAULT '',
        created_at  INTEGER NOT NULL
    );
    INSERT INTO transactions_v2 SELECT id, date, type, fund, from_fund, to_fund, amount, qty, dvt, dongia, noidung,
        danhmuc, nguoigd, ghichu, hoso, hoso_date, cho, da_ve, ve_ref, created_at FROM transactions;
    DROP TABLE transactions;
    ALTER TABLE transactions_v2 RENAME TO transactions;
    CREATE INDEX idx_tx_date ON transactions(date, created_at);
    CREATE INDEX idx_tx_fund ON transactions(fund, date);
    CREATE INDEX idx_tx_waiting ON transactions(type, da_ve);

    CREATE TABLE fund_config_v2 (
        fund        TEXT PRIMARY KEY,
        start_date  TEXT NOT NULL,
        opening     INTEGER NOT NULL
    );
    INSERT INTO fund_config_v2 SELECT fund, start_date, opening FROM fund_config;
    DROP TABLE fund_config;
    ALTER TABLE fund_config_v2 RENAME TO fund_config;

    CREATE TABLE cash_counts_v2 (
        id          TEXT PRIMARY KEY,
        date        TEXT NOT NULL,
        fund        TEXT NOT NULL,
        qty_json    TEXT NOT NULL,
        total       INTEGER NOT NULL,
        book        INTEGER NOT NULL,
        diff        INTEGER NOT NULL,
        reason      TEXT NOT NULL DEFAULT '',
        saved_at    INTEGER NOT NULL
    );
    INSERT INTO cash_counts_v2 SELECT id, date, fund, qty_json, total, book, diff, reason, saved_at FROM cash_counts;
    DROP TABLE cash_counts;
    ALTER TABLE cash_counts_v2 RENAME TO cash_counts;
    CREATE INDEX idx_counts_date ON cash_counts(date);
    "#,
    // v3: mục giải chi of the weekly funds. A chi whose category starts with a mục's name is paid back
    // in that mục's own group; every other chi goes to the fund's own group ("Quỹ nóng").
    r#"
    CREATE TABLE muc (
        position    INTEGER PRIMARY KEY,
        name        TEXT NOT NULL UNIQUE
    );
    INSERT INTO muc (position, name) VALUES (0, 'Mua ngoài');
    "#,
    // v4: login accounts, history of every change to a transaction (written by triggers, so restore,
    // import and giải chi are logged too, inside the same statement), and pictures attached to a transaction.
    // put_tx is INSERT OR REPLACE, so an edit is seen by the BEFORE INSERT trigger while the old row still exists.
    r#"
    CREATE TABLE users (
        name        TEXT PRIMARY KEY COLLATE NOCASE,
        salt        TEXT NOT NULL,
        hash        TEXT NOT NULL,
        created_at  INTEGER NOT NULL
    );
    CREATE TABLE app_session (
        k           TEXT PRIMARY KEY,
        v           TEXT NOT NULL
    );
    INSERT INTO app_session (k, v) VALUES ('user', '');
    CREATE TABLE history (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        at          INTEGER NOT NULL,
        user        TEXT NOT NULL DEFAULT '',
        action      TEXT NOT NULL,
        tx_id       TEXT NOT NULL,
        before      TEXT,
        after       TEXT
    );
    CREATE INDEX idx_history_tx ON history(tx_id);
    CREATE TABLE tx_images (
        id          TEXT PRIMARY KEY,
        tx_id       TEXT NOT NULL,
        name        TEXT NOT NULL,
        mime        TEXT NOT NULL,
        data        BLOB NOT NULL,
        created_at  INTEGER NOT NULL
    );
    CREATE INDEX idx_images_tx ON tx_images(tx_id);
    CREATE TRIGGER history_tx_put BEFORE INSERT ON transactions
    WHEN (SELECT json_object('id', o.id, 'date', o.date, 'type', o.type, 'fund', o.fund, 'from_fund', o.from_fund, 'to_fund', o.to_fund, 'amount', o.amount, 'qty', o.qty, 'dvt', o.dvt, 'dongia', o.dongia, 'noidung', o.noidung, 'danhmuc', o.danhmuc, 'nguoigd', o.nguoigd, 'ghichu', o.ghichu, 'hoso', o.hoso, 'cho', o.cho, 'da_ve', o.da_ve) FROM transactions o WHERE o.id = NEW.id) IS NOT json_object('id', NEW.id, 'date', NEW.date, 'type', NEW.type, 'fund', NEW.fund, 'from_fund', NEW.from_fund, 'to_fund', NEW.to_fund, 'amount', NEW.amount, 'qty', NEW.qty, 'dvt', NEW.dvt, 'dongia', NEW.dongia, 'noidung', NEW.noidung, 'danhmuc', NEW.danhmuc, 'nguoigd', NEW.nguoigd, 'ghichu', NEW.ghichu, 'hoso', NEW.hoso, 'cho', NEW.cho, 'da_ve', NEW.da_ve)
    BEGIN
        INSERT INTO history (at, user, action, tx_id, before, after) VALUES (CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), (SELECT v FROM app_session WHERE k = 'user'),
            CASE WHEN EXISTS (SELECT 1 FROM transactions WHERE id = NEW.id) THEN 'sua' ELSE 'them' END,
            NEW.id, (SELECT json_object('id', o.id, 'date', o.date, 'type', o.type, 'fund', o.fund, 'from_fund', o.from_fund, 'to_fund', o.to_fund, 'amount', o.amount, 'qty', o.qty, 'dvt', o.dvt, 'dongia', o.dongia, 'noidung', o.noidung, 'danhmuc', o.danhmuc, 'nguoigd', o.nguoigd, 'ghichu', o.ghichu, 'hoso', o.hoso, 'cho', o.cho, 'da_ve', o.da_ve) FROM transactions o WHERE o.id = NEW.id), json_object('id', NEW.id, 'date', NEW.date, 'type', NEW.type, 'fund', NEW.fund, 'from_fund', NEW.from_fund, 'to_fund', NEW.to_fund, 'amount', NEW.amount, 'qty', NEW.qty, 'dvt', NEW.dvt, 'dongia', NEW.dongia, 'noidung', NEW.noidung, 'danhmuc', NEW.danhmuc, 'nguoigd', NEW.nguoigd, 'ghichu', NEW.ghichu, 'hoso', NEW.hoso, 'cho', NEW.cho, 'da_ve', NEW.da_ve));
    END;
    CREATE TRIGGER history_tx_update AFTER UPDATE ON transactions
    WHEN json_object('id', OLD.id, 'date', OLD.date, 'type', OLD.type, 'fund', OLD.fund, 'from_fund', OLD.from_fund, 'to_fund', OLD.to_fund, 'amount', OLD.amount, 'qty', OLD.qty, 'dvt', OLD.dvt, 'dongia', OLD.dongia, 'noidung', OLD.noidung, 'danhmuc', OLD.danhmuc, 'nguoigd', OLD.nguoigd, 'ghichu', OLD.ghichu, 'hoso', OLD.hoso, 'cho', OLD.cho, 'da_ve', OLD.da_ve) IS NOT json_object('id', NEW.id, 'date', NEW.date, 'type', NEW.type, 'fund', NEW.fund, 'from_fund', NEW.from_fund, 'to_fund', NEW.to_fund, 'amount', NEW.amount, 'qty', NEW.qty, 'dvt', NEW.dvt, 'dongia', NEW.dongia, 'noidung', NEW.noidung, 'danhmuc', NEW.danhmuc, 'nguoigd', NEW.nguoigd, 'ghichu', NEW.ghichu, 'hoso', NEW.hoso, 'cho', NEW.cho, 'da_ve', NEW.da_ve)
    BEGIN
        INSERT INTO history (at, user, action, tx_id, before, after) VALUES (CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), (SELECT v FROM app_session WHERE k = 'user'), 'sua', NEW.id, json_object('id', OLD.id, 'date', OLD.date, 'type', OLD.type, 'fund', OLD.fund, 'from_fund', OLD.from_fund, 'to_fund', OLD.to_fund, 'amount', OLD.amount, 'qty', OLD.qty, 'dvt', OLD.dvt, 'dongia', OLD.dongia, 'noidung', OLD.noidung, 'danhmuc', OLD.danhmuc, 'nguoigd', OLD.nguoigd, 'ghichu', OLD.ghichu, 'hoso', OLD.hoso, 'cho', OLD.cho, 'da_ve', OLD.da_ve), json_object('id', NEW.id, 'date', NEW.date, 'type', NEW.type, 'fund', NEW.fund, 'from_fund', NEW.from_fund, 'to_fund', NEW.to_fund, 'amount', NEW.amount, 'qty', NEW.qty, 'dvt', NEW.dvt, 'dongia', NEW.dongia, 'noidung', NEW.noidung, 'danhmuc', NEW.danhmuc, 'nguoigd', NEW.nguoigd, 'ghichu', NEW.ghichu, 'hoso', NEW.hoso, 'cho', NEW.cho, 'da_ve', NEW.da_ve));
    END;
    CREATE TRIGGER history_tx_delete AFTER DELETE ON transactions
    BEGIN
        INSERT INTO history (at, user, action, tx_id, before, after) VALUES (CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), (SELECT v FROM app_session WHERE k = 'user'), 'xoa', OLD.id, json_object('id', OLD.id, 'date', OLD.date, 'type', OLD.type, 'fund', OLD.fund, 'from_fund', OLD.from_fund, 'to_fund', OLD.to_fund, 'amount', OLD.amount, 'qty', OLD.qty, 'dvt', OLD.dvt, 'dongia', OLD.dongia, 'noidung', OLD.noidung, 'danhmuc', OLD.danhmuc, 'nguoigd', OLD.nguoigd, 'ghichu', OLD.ghichu, 'hoso', OLD.hoso, 'cho', OLD.cho, 'da_ve', OLD.da_ve), NULL);
    END;
    CREATE TRIGGER history_image_add AFTER INSERT ON tx_images
    BEGIN
        INSERT INTO history (at, user, action, tx_id, before, after) VALUES (CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), (SELECT v FROM app_session WHERE k = 'user'), 'them_hinh', NEW.tx_id, NULL, json_object('name', NEW.name));
    END;
    CREATE TRIGGER history_image_delete AFTER DELETE ON tx_images
    BEGIN
        INSERT INTO history (at, user, action, tx_id, before, after) VALUES (CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER), (SELECT v FROM app_session WHERE k = 'user'), 'xoa_hinh', OLD.tx_id, json_object('name', OLD.name), NULL);
    END;
    "#,
    // v5: roles. The oldest account becomes admin; the others may write but not manage.
    r#"
    ALTER TABLE users ADD COLUMN role TEXT NOT NULL DEFAULT 'nhanvien' CHECK (role IN ('admin','nhanvien','xem'));
    UPDATE users SET role = 'admin' WHERE name = (SELECT name FROM users ORDER BY created_at LIMIT 1);
    "#,
    // v6: khoản mượn. No foreign keys: put_tx is INSERT OR REPLACE, which would cascade on every edit.
    // A loan whose row is gone is skipped when read (calc::loan_rows) and removed with delete_tx.
    r#"
    CREATE TABLE loans (
        id          TEXT PRIMARY KEY,
        tx_id       TEXT NOT NULL UNIQUE,
        dir         TEXT NOT NULL CHECK (dir IN ('cho','muon')),
        person      TEXT NOT NULL,
        back_tx     TEXT NOT NULL DEFAULT '',
        created_at  INTEGER NOT NULL
    );
    "#,
];

pub fn latest_version() -> i64 {
    MIGRATIONS.len() as i64
}

/// Open (or create) the database and bring the schema up to date.
/// An existing database is copied next to itself before any upgrade.
pub fn open(path: &Path) -> Result<Connection> {
    let mut conn = Connection::open(path).map_err(err)?;
    conn.pragma_update(None, "foreign_keys", "ON").map_err(err)?;
    conn.pragma_update(None, "journal_mode", "WAL").map_err(err)?;
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).map_err(err)?;
    if version > latest_version() {
        return Err(format!(
            "Cơ sở dữ liệu được tạo bởi phiên bản app mới hơn (schema {version}). Hãy cập nhật app."
        ));
    }
    if version > 0 && version < latest_version() {
        let backup = path.with_extension(format!("before-v{}.db", latest_version()));
        snapshot(&conn, &backup)?;
    }
    migrate(&mut conn, version)?;
    load_funds(&conn)?;
    // Nobody is logged in when the app starts.
    set_session_user(&conn, "")?;
    Ok(conn)
}

pub fn open_in_memory() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn, 0).unwrap();
    load_funds(&conn).unwrap();
    conn
}

// ---------- funds ----------

/// Register every fund in the database so codes read from rows can be parsed.
pub fn load_funds(conn: &Connection) -> Result<Vec<Fund>> {
    let mut st = conn.prepare("SELECT code, name, weekly FROM funds ORDER BY position").map_err(err)?;
    let rows = st
        .query_map([], |r| Ok(FundInfo { code: r.get(0)?, name: r.get(1)?, weekly: r.get(2)? }))
        .map_err(err)?;
    let mut out = vec![];
    for r in rows {
        out.push(Fund::register(&r.map_err(err)?));
    }
    Ok(out)
}

/// Funds stored in this database, in order.
pub fn list_funds(conn: &Connection) -> Result<Vec<FundInfo>> {
    Ok(load_funds(conn)?.into_iter().map(Fund::info).collect())
}

/// Add a fund row (no-op if the code is already there). Part of a caller's transaction.
pub fn put_fund(conn: &Connection, f: &FundInfo) -> Result<()> {
    let taken: Option<String> = conn
        .query_row("SELECT code FROM funds WHERE name = ?1 COLLATE NOCASE AND code <> ?2", params![f.name, f.code], |r| r.get(0))
        .optional()
        .map_err(err)?;
    if taken.is_some() {
        return Err(format!("Đã có quỹ tên “{}”.", f.name));
    }
    conn.execute(
        "INSERT OR IGNORE INTO funds (position, code, name, weekly) \
         VALUES ((SELECT COALESCE(MAX(position), -1) + 1 FROM funds), ?1, ?2, ?3)",
        params![f.code, f.name, f.weekly],
    )
    .map_err(err)?;
    Ok(())
}

fn migrate(conn: &mut Connection, from: i64) -> Result<()> {
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(from as usize) {
        let tx = conn.transaction().map_err(err)?;
        tx.execute_batch(sql).map_err(err)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64).map_err(err)?;
        tx.commit().map_err(err)?;
    }
    Ok(())
}

/// Consistent copy of the whole database to `dest` (works while the app has it open).
pub fn snapshot(conn: &Connection, dest: &Path) -> Result<()> {
    if dest.exists() {
        std::fs::remove_file(dest).map_err(|e| format!("Không ghi đè được {}: {e}", dest.display()))?;
    }
    conn.execute("VACUUM INTO ?1", params![dest.to_string_lossy()]).map_err(err)?;
    Ok(())
}

/// Create a safety copy without ever removing an existing file.
pub fn snapshot_new(conn: &Connection, dest: &Path) -> Result<()> {
    if dest.exists() {
        return Err(format!("File sao lưu đã tồn tại, giữ nguyên file cũ: {}", dest.display()));
    }
    conn.execute("VACUUM INTO ?1", params![dest.to_string_lossy()]).map_err(err)?;
    Ok(())
}

// ---------- transactions ----------

const TX_COLS: &str = "id, date, type, fund, from_fund, to_fund, amount, qty, dvt, dongia, noidung, danhmuc, \
    nguoigd, ghichu, hoso, hoso_date, cho, da_ve, ve_ref, created_at";

fn fund_col(r: &Row, i: usize) -> rusqlite::Result<Option<Fund>> {
    Ok(r.get::<_, Option<String>>(i)?.and_then(|s| Fund::parse(&s)))
}

fn tx_from_row(r: &Row) -> rusqlite::Result<Tx> {
    let kind: String = r.get(2)?;
    Ok(Tx {
        id: r.get(0)?,
        date: r.get(1)?,
        kind: TxType::parse(&kind).unwrap_or(TxType::Thu),
        fund: fund_col(r, 3)?,
        from: fund_col(r, 4)?,
        to: fund_col(r, 5)?,
        amount: r.get(6)?,
        qty: r.get(7)?,
        dvt: r.get(8)?,
        dongia: r.get(9)?,
        noidung: r.get(10)?,
        danhmuc: r.get(11)?,
        nguoigd: r.get(12)?,
        ghichu: r.get(13)?,
        hoso: r.get(14)?,
        hoso_date: r.get(15)?,
        cho: r.get(16)?,
        da_ve: r.get(17)?,
        ve_ref: r.get(18)?,
        created_at: r.get(19)?,
    })
}

pub fn all_tx(conn: &Connection) -> Result<Vec<Tx>> {
    let mut st = conn
        .prepare(&format!("SELECT {TX_COLS} FROM transactions ORDER BY date, created_at, id"))
        .map_err(err)?;
    let rows = st.query_map([], tx_from_row).map_err(err)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
}

pub fn get_tx(conn: &Connection, id: &str) -> Result<Option<Tx>> {
    conn.query_row(&format!("SELECT {TX_COLS} FROM transactions WHERE id = ?1"), [id], tx_from_row)
        .optional()
        .map_err(err)
}

/// Insert or replace a whole row (same as the HTML's `doc(id).set(...)`).
pub fn put_tx(conn: &Connection, t: &Tx) -> Result<()> {
    conn.execute(
        &format!("INSERT OR REPLACE INTO transactions ({TX_COLS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20)"),
        params![
            t.id,
            t.date,
            t.kind.code(),
            t.fund.map(Fund::code),
            t.from.map(Fund::code),
            t.to.map(Fund::code),
            t.amount,
            t.qty,
            t.dvt,
            t.dongia,
            t.noidung,
            t.danhmuc,
            t.nguoigd,
            t.ghichu,
            t.hoso,
            t.hoso_date,
            t.cho,
            t.da_ve,
            t.ve_ref,
            t.created_at,
        ],
    )
    .map_err(err)?;
    Ok(())
}

/// Delete a row and its pictures together. The history keeps what the row held.
pub fn delete_tx(conn: &Connection, id: &str) -> Result<()> {
    let tx = conn.unchecked_transaction().map_err(err)?;
    let n = tx.execute("DELETE FROM transactions WHERE id = ?1", [id]).map_err(err)?;
    if n == 0 {
        return Err("Không tìm thấy giao dịch này.".into());
    }
    tx.execute("DELETE FROM tx_images WHERE tx_id = ?1", [id]).map_err(err)?;
    // Deleting the row of a loan removes the loan; deleting its pay-back row reopens it.
    tx.execute("DELETE FROM loans WHERE tx_id = ?1", [id]).map_err(err)?;
    tx.execute("UPDATE loans SET back_tx = '' WHERE back_tx = ?1", [id]).map_err(err)?;
    tx.commit().map_err(err)
}

/// Giải chi: write the THU and mark the chi as paid back, both or neither.
/// Refuses a chi that is already paid back, so a double click cannot write two THU rows.
pub fn refund(conn: &mut Connection, chi_id: &str, today: &str, new_id: &str, now_ms: i64) -> Result<Tx> {
    let orig = get_tx(conn, chi_id)?.ok_or("Không tìm thấy khoản chi này.")?;
    let noidung = format!("Giải chi: {}", orig.noidung);
    let ghichu = format!("Hoàn cho khoản chi ngày {}", crate::calc::dmy(&orig.date));
    refund_many(conn, &[chi_id.to_string()], &noidung, &ghichu, today, new_id, now_ms)
}

/// Giải chi several chi at once: one THU for their total, every chi marked paid back, all in one transaction.
/// Any chi that is not waiting (or was paid back meanwhile) stops the whole thing.
pub fn refund_many(
    conn: &mut Connection,
    chi_ids: &[String],
    noidung: &str,
    ghichu: &str,
    today: &str,
    new_id: &str,
    now_ms: i64,
) -> Result<Tx> {
    if chi_ids.is_empty() {
        return Err("Chưa chọn khoản chi nào.".into());
    }
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let mut items = vec![];
    for id in chi_ids {
        if items.iter().any(|t: &Tx| &t.id == id) {
            return Err("Một khoản chi bị chọn hai lần.".into());
        }
        let orig = get_tx(&tx, id)?.ok_or("Không tìm thấy khoản chi này.")?;
        if orig.kind != TxType::Chi {
            return Err("Chỉ giải chi được cho khoản chi.".into());
        }
        if !orig.da_ve.is_empty() {
            return Err(format!("Khoản “{}” đã được giải chi ngày {}.", orig.noidung, crate::calc::dmy(&orig.da_ve)));
        }
        if !crate::calc::is_waiting(&orig) {
            return Err(format!("Khoản “{}” không ở trạng thái chờ giải chi.", orig.noidung));
        }
        if items.first().is_some_and(|f: &Tx| f.fund != orig.fund) {
            return Err("Các khoản giải chi cùng lúc phải thuộc cùng một quỹ.".into());
        }
        items.push(orig);
    }
    // The giải chi day is the THU's date in the book; money cannot come back before it went out.
    if !valid_date(today) {
        return Err("Chọn ngày giải chi.".into());
    }
    if let Some(last) = items.iter().map(|t| t.date.as_str()).max().filter(|d| *d > today) {
        return Err(format!("Ngày giải chi phải từ {} trở đi (ngày của khoản chi cuối).", crate::calc::dmy(last)));
    }
    let mut amount: i64 = 0;
    for t in &items {
        amount = amount.checked_add(t.amount).ok_or("Tổng tiền quá lớn.")?;
    }
    let incoming = Tx {
        id: new_id.to_string(),
        date: today.to_string(),
        kind: TxType::Thu,
        fund: items[0].fund,
        from: None,
        to: None,
        amount,
        qty: 1,
        dvt: String::new(),
        dongia: None,
        noidung: noidung.to_string(),
        danhmuc: "Thu khác".into(),
        nguoigd: if items.len() == 1 { items[0].nguoigd.clone() } else { String::new() },
        ghichu: ghichu.to_string(),
        hoso: true,
        hoso_date: String::new(),
        cho: false,
        da_ve: String::new(),
        ve_ref: chi_ids.join(","),
        created_at: now_ms,
    };
    if get_tx(&tx, new_id)?.is_some() {
        return Err("Trùng mã giao dịch, thử lại.".into());
    }
    put_tx(&tx, &incoming)?;
    for id in chi_ids {
        let n = tx
            .execute(
                "UPDATE transactions SET cho = 0, da_ve = ?2, ve_ref = ?3 WHERE id = ?1 AND da_ve = ''",
                params![id, today, new_id],
            )
            .map_err(err)?;
        if n != 1 {
            return Err("Có khoản vừa được giải chi, chưa ghi gì.".into());
        }
    }
    tx.commit().map_err(err)?;
    Ok(incoming)
}

/// Set hồ sơ on many rows at once (week or category tick).
pub fn set_hoso(conn: &mut Connection, ids: &[String], val: bool, today: &str) -> Result<usize> {
    let tx = conn.transaction().map_err(err)?;
    let date = if val { today } else { "" };
    let mut n = 0;
    for id in ids {
        n += tx
            .execute("UPDATE transactions SET hoso = ?2, hoso_date = ?3 WHERE id = ?1", params![id, val, date])
            .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    Ok(n)
}

// ---------- config ----------

pub fn get_config(conn: &Connection) -> Result<Config> {
    let mut cfg = Config::default();
    let mut st = conn.prepare("SELECT fund, start_date, opening FROM fund_config").map_err(err)?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))
        .map_err(err)?;
    for row in rows {
        let (f, ngay, so) = row.map_err(err)?;
        let c = Some(FundCfg { ngay, so });
        if let Some(f) = Fund::parse(&f) {
            cfg.set(f, c);
        }
    }
    Ok(cfg)
}

pub fn put_config(conn: &Connection, cfg: &Config) -> Result<()> {
    // Only the funds named in `cfg` change; a backup made before a fund existed leaves it alone.
    for (code, c) in &cfg.0 {
        let Some(f) = Fund::parse(code) else { continue };
        match c {
            Some(c) => conn.execute(
                "INSERT OR REPLACE INTO fund_config (fund, start_date, opening) VALUES (?1, ?2, ?3)",
                params![f.code(), c.ngay, c.so],
            ),
            None => conn.execute("DELETE FROM fund_config WHERE fund = ?1", [f.code()]),
        }
        .map_err(err)?;
    }
    Ok(())
}

// ---------- categories ----------

pub fn get_categories(conn: &Connection) -> Result<Vec<String>> {
    let mut st = conn.prepare("SELECT name FROM categories ORDER BY position").map_err(err)?;
    let list = st
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    Ok(if list.is_empty() { DEFAULT_CATEGORIES.iter().map(|s| s.to_string()).collect() } else { list })
}

pub fn put_categories(conn: &Connection, list: &[String]) -> Result<()> {
    conn.execute("DELETE FROM categories", []).map_err(err)?;
    for (i, name) in list.iter().enumerate() {
        conn.execute("INSERT INTO categories (position, name) VALUES (?1, ?2)", params![i as i64, name])
            .map_err(err)?;
    }
    Ok(())
}

pub fn save_categories(conn: &mut Connection, list: &[String]) -> Result<Vec<String>> {
    let list = clean_categories(list)?;
    let tx = conn.transaction().map_err(err)?;
    put_categories(&tx, &list)?;
    tx.commit().map_err(err)?;
    Ok(list)
}

// ---------- mục giải chi ----------

pub fn get_muc(conn: &Connection) -> Result<Vec<String>> {
    let mut st = conn.prepare("SELECT name FROM muc ORDER BY position").map_err(err)?;
    let list = st.query_map([], |r| r.get::<_, String>(0)).map_err(err)?.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
    Ok(list)
}

/// Replace the mục list. Names are trimmed, unique (ignoring case) and at most 60 characters; the list may be empty.
pub fn save_muc(conn: &mut Connection, list: &[String]) -> Result<Vec<String>> {
    let list: Vec<String> = list.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    for (i, a) in list.iter().enumerate() {
        if list[..i].iter().any(|b| b.to_lowercase() == a.to_lowercase()) {
            return Err(format!("Mục “{a}” bị trùng."));
        }
        if a.chars().count() > 60 {
            return Err(format!("Tên mục quá dài: “{a}”."));
        }
    }
    let tx = conn.transaction().map_err(err)?;
    put_muc(&tx, &list)?;
    tx.commit().map_err(err)?;
    Ok(list)
}

/// Write an already checked mục list. Part of a caller's transaction.
pub fn put_muc(conn: &Connection, list: &[String]) -> Result<()> {
    conn.execute("DELETE FROM muc", []).map_err(err)?;
    for (i, name) in list.iter().enumerate() {
        conn.execute("INSERT INTO muc (position, name) VALUES (?1, ?2)", params![i as i64, name]).map_err(err)?;
    }
    Ok(())
}

pub fn clean_categories(list: &[String]) -> Result<Vec<String>> {
    let list: Vec<String> = list.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if list.is_empty() {
        return Err("Cần ít nhất một danh mục.".into());
    }
    for (i, a) in list.iter().enumerate() {
        if list[..i].contains(a) {
            return Err(format!("Danh mục “{a}” bị trùng."));
        }
        if a.chars().count() > 60 {
            return Err(format!("Tên danh mục quá dài: “{a}”."));
        }
    }
    Ok(list)
}

// ---------- kiểm quỹ ----------

fn count_from_row(r: &Row) -> rusqlite::Result<CashCount> {
    let fund: String = r.get(2)?;
    let qty: String = r.get(3)?;
    Ok(CashCount {
        id: r.get(0)?,
        date: r.get(1)?,
        fund: Fund::parse(&fund).unwrap_or(Fund::Qcs),
        qty: serde_json::from_str(&qty).unwrap_or_default(),
        total: r.get(4)?,
        book: r.get(5)?,
        diff: r.get(6)?,
        reason: r.get(7)?,
        saved_at: r.get(8)?,
    })
}

pub fn all_counts(conn: &Connection) -> Result<Vec<CashCount>> {
    let mut st = conn
        .prepare("SELECT id, date, fund, qty_json, total, book, diff, reason, saved_at FROM cash_counts ORDER BY date DESC, saved_at DESC")
        .map_err(err)?;
    let rows = st.query_map([], count_from_row).map_err(err)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
}

pub fn put_count(conn: &Connection, c: &CashCount) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO cash_counts (id, date, fund, qty_json, total, book, diff, reason, saved_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            c.id,
            c.date,
            c.fund.code(),
            serde_json::to_string(&c.qty).unwrap_or_else(|_| "{}".into()),
            c.total,
            c.book,
            c.diff,
            c.reason,
            c.saved_at
        ],
    )
    .map_err(err)?;
    Ok(())
}

pub fn count_exists(conn: &Connection, id: &str) -> Result<bool> {
    conn.query_row("SELECT 1 FROM cash_counts WHERE id = ?1", [id], |_| Ok(()))
        .optional()
        .map(|o| o.is_some())
        .map_err(err)
}

pub fn tx_exists(conn: &Connection, id: &str) -> Result<bool> {
    conn.query_row("SELECT 1 FROM transactions WHERE id = ?1", [id], |_| Ok(()))
        .optional()
        .map(|o| o.is_some())
        .map_err(err)
}

/// Helper for code that needs a write transaction object.
pub fn begin(conn: &mut Connection) -> Result<Transaction<'_>> {
    conn.transaction().map_err(err)
}

pub fn commit(tx: Transaction<'_>) -> Result<()> {
    tx.commit().map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_to_v2_keeps_every_row_and_adds_the_built_in_funds() {
        let mut c1 = Connection::open_in_memory().unwrap();
        {
            let tx = c1.transaction().unwrap();
            tx.execute_batch(MIGRATIONS[0]).unwrap();
            tx.pragma_update(None, "user_version", 1).unwrap();
            tx.execute_batch(
                "INSERT INTO transactions (id, date, type, fund, amount, created_at) VALUES ('a', '2026-12-01', 'chi', 'q5', 500, 1);
                 INSERT INTO transactions (id, date, type, from_fund, to_fund, amount, created_at) VALUES ('b', '2026-12-02', 'chuyen', 'qcs', 'q5', 9, 2);
                 INSERT INTO fund_config VALUES ('qcs', '2026-12-01', 100);
                 INSERT INTO cash_counts VALUES ('2026-12-03_q5', '2026-12-03', 'q5', '{}', 0, 0, 0, '', 3);",
            )
            .unwrap();
            tx.commit().unwrap();
        }
        migrate(&mut c1, 1).unwrap();
        load_funds(&c1).unwrap();
        let txs = all_tx(&c1).unwrap();
        assert_eq!(txs.len(), 2);
        assert_eq!(txs.iter().find(|t| t.id == "b").unwrap().to, Some(Fund::Q5));
        assert_eq!(get_config(&c1).unwrap().get(Fund::Qcs).unwrap().so, 100);
        assert_eq!(all_counts(&c1).unwrap().len(), 1);
        let funds = list_funds(&c1).unwrap();
        assert_eq!(funds.iter().map(|f| (f.code.as_str(), f.weekly)).collect::<Vec<_>>(), vec![("qcs", false), ("q5", true)]);
        // The fund columns now take any code the funds table knows.
        c1.execute("INSERT INTO transactions (id, date, type, fund, amount, created_at) VALUES ('c', '2026-12-04', 'thu', 'fx', 1, 4)", [])
            .unwrap();
    }
}

// ---------- tài khoản, lịch sử, hình ----------

fn hash_pw(salt: &str, pw: &str) -> String {
    use sha2::{Digest, Sha256};
    // Many rounds so a copied database file is slow to brute-force.
    let mut h = Sha256::digest(format!("{salt}:{pw}").as_bytes());
    for _ in 0..20_000 {
        h = Sha256::digest(h);
    }
    h.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct UserInfo {
    pub name: String,
    /// "admin" (everything), "nhanvien" (ghi, sửa, giải chi; no xóa, cài đặt, dữ liệu, tài khoản) or "xem" (read only).
    pub role: String,
}

pub fn list_users(conn: &Connection) -> Result<Vec<UserInfo>> {
    let mut st = conn.prepare("SELECT name, role FROM users ORDER BY created_at").map_err(err)?;
    let rows = st.query_map([], |r| Ok(UserInfo { name: r.get(0)?, role: r.get(1)? })).map_err(err)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Need {
    Read,
    Write,
    Admin,
}

/// Refuse when the logged-in account's role does not allow `need`. With no accounts, everything is allowed.
pub fn require(conn: &Connection, need: Need) -> Result<()> {
    let users = list_users(conn)?;
    if users.is_empty() {
        return Ok(());
    }
    let me = session_user(conn)?;
    if me.is_empty() {
        return Err("Cần đăng nhập trước.".into());
    }
    let role = users.iter().find(|u| u.name == me).map(|u| u.role.as_str()).unwrap_or("xem");
    match need {
        Need::Read => Ok(()),
        Need::Write if role != "xem" => Ok(()),
        Need::Write => Err("Tài khoản chỉ xem, không được sửa dữ liệu.".into()),
        Need::Admin if role == "admin" => Ok(()),
        Need::Admin => Err("Chỉ admin được làm việc này.".into()),
    }
}

/// Give an account a role. The last admin cannot lose it.
pub fn set_role(conn: &Connection, name: &str, role: &str) -> Result<()> {
    if !["admin", "nhanvien", "xem"].contains(&role) {
        return Err("Quyền không hợp lệ.".into());
    }
    let admins: Vec<String> = list_users(conn)?.into_iter().filter(|u| u.role == "admin").map(|u| u.name).collect();
    if role != "admin" && admins.len() == 1 && admins[0].eq_ignore_ascii_case(name.trim()) {
        return Err("Phải còn ít nhất một admin.".into());
    }
    conn.execute("UPDATE users SET role = ?2 WHERE name = ?1", params![name.trim(), role]).map_err(err)?;
    Ok(())
}

/// Add an account (the first one is admin, later ones nhân viên), or set a new password when the name exists.
pub fn put_user(conn: &Connection, name: &str, pw: &str, salt: &str, now_ms: i64) -> Result<()> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("Tên đăng nhập từ 1 đến 40 ký tự.".into());
    }
    if pw.chars().count() < 4 {
        return Err("Mật khẩu ít nhất 4 ký tự.".into());
    }
    conn.execute(
        "INSERT INTO users (name, salt, hash, created_at, role)
         VALUES (?1, ?2, ?3, ?4, (SELECT CASE WHEN COUNT(*) = 0 THEN 'admin' ELSE 'nhanvien' END FROM users))
         ON CONFLICT(name) DO UPDATE SET salt = excluded.salt, hash = excluded.hash",
        params![name, salt, hash_pw(salt, pw), now_ms],
    )
    .map_err(err)?;
    Ok(())
}

/// Remove an account. The last admin goes only together with every other account.
pub fn delete_user(conn: &Connection, name: &str) -> Result<()> {
    let users = list_users(conn)?;
    let admins = users.iter().filter(|u| u.role == "admin").count();
    let is_admin = users.iter().any(|u| u.role == "admin" && u.name.eq_ignore_ascii_case(name.trim()));
    if is_admin && admins == 1 && users.len() > 1 {
        return Err("Đây là admin cuối cùng. Cho tài khoản khác quyền admin trước, hoặc xóa các tài khoản khác.".into());
    }
    conn.execute("DELETE FROM users WHERE name = ?1", [name]).map_err(err)?;
    Ok(())
}

/// The account's name as stored, if the password matches.
pub fn check_login(conn: &Connection, name: &str, pw: &str) -> Result<Option<String>> {
    let row: Option<(String, String, String)> = conn
        .query_row("SELECT name, salt, hash FROM users WHERE name = ?1", [name.trim()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()
        .map_err(err)?;
    Ok(row.filter(|(_, salt, hash)| &hash_pw(salt, pw) == hash).map(|(n, _, _)| n))
}

/// Who the history triggers write as the author of a change.
pub fn set_session_user(conn: &Connection, name: &str) -> Result<()> {
    conn.execute("UPDATE app_session SET v = ?1 WHERE k = 'user'", [name]).map_err(err)?;
    Ok(())
}

pub fn session_user(conn: &Connection) -> Result<String> {
    conn.query_row("SELECT v FROM app_session WHERE k = 'user'", [], |r| r.get(0)).map_err(err)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    pub id: i64,
    pub at: i64,
    pub user: String,
    pub action: String,
    pub tx_id: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// Newest first. `tx_id` narrows it to one transaction.
pub fn list_history(conn: &Connection, tx_id: Option<&str>, limit: i64) -> Result<Vec<HistoryRow>> {
    let mut st = conn
        .prepare(
            "SELECT id, at, user, action, tx_id, before, after FROM history
             WHERE ?1 IS NULL OR tx_id = ?1 ORDER BY id DESC LIMIT ?2",
        )
        .map_err(err)?;
    let rows = st
        .query_map(params![tx_id, limit], |r| {
            Ok(HistoryRow { id: r.get(0)?, at: r.get(1)?, user: r.get(2)?, action: r.get(3)?, tx_id: r.get(4)?, before: r.get(5)?, after: r.get(6)? })
        })
        .map_err(err)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TxImage {
    pub id: String,
    pub tx_id: String,
    pub name: String,
    pub mime: String,
    /// Base64, so the picture can go into a JSON backup and an <img src="data:…">.
    pub data: String,
    pub created_at: i64,
}

pub fn put_image(conn: &Connection, im: &TxImage) -> Result<()> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(&im.data).map_err(|_| "Hình hỏng, không đọc được.".to_string())?;
    conn.execute(
        "INSERT OR IGNORE INTO tx_images (id, tx_id, name, mime, data, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![im.id, im.tx_id, im.name, im.mime, bytes, im.created_at],
    )
    .map_err(err)?;
    Ok(())
}

/// Pictures of one transaction, or of every transaction (backup) when tx_id is None.
pub fn images(conn: &Connection, tx_id: Option<&str>) -> Result<Vec<TxImage>> {
    use base64::Engine;
    let mut st = conn
        .prepare("SELECT id, tx_id, name, mime, data, created_at FROM tx_images WHERE ?1 IS NULL OR tx_id = ?1 ORDER BY created_at, id")
        .map_err(err)?;
    let rows = st
        .query_map(params![tx_id], |r| {
            let data: Vec<u8> = r.get(4)?;
            Ok(TxImage {
                id: r.get(0)?,
                tx_id: r.get(1)?,
                name: r.get(2)?,
                mime: r.get(3)?,
                data: base64::engine::general_purpose::STANDARD.encode(data),
                created_at: r.get(5)?,
            })
        })
        .map_err(err)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
}

pub fn delete_image(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM tx_images WHERE id = ?1", [id]).map_err(err)?;
    Ok(())
}

/// Number of pictures per transaction, for the 📷 mark in lists.
pub fn image_counts(conn: &Connection) -> Result<std::collections::BTreeMap<String, i64>> {
    let mut st = conn.prepare("SELECT tx_id, COUNT(*) FROM tx_images GROUP BY tx_id").map_err(err)?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(err)
}

// ---------- khoản mượn ----------

pub fn put_loan(conn: &Connection, l: &Loan) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO loans (id, tx_id, dir, person, back_tx, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![l.id, l.tx_id, l.dir, l.person, l.back_tx, l.created_at],
    )
    .map_err(err)?;
    Ok(())
}

pub fn all_loans(conn: &Connection) -> Result<Vec<Loan>> {
    let mut st = conn.prepare("SELECT id, tx_id, dir, person, back_tx, created_at FROM loans ORDER BY created_at").map_err(err)?;
    let rows = st
        .query_map([], |r| Ok(Loan { id: r.get(0)?, tx_id: r.get(1)?, dir: r.get(2)?, person: r.get(3)?, back_tx: r.get(4)?, created_at: r.get(5)? }))
        .map_err(err)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
}
