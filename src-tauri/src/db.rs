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
    Ok(conn)
}

pub fn open_in_memory() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn, 0).unwrap();
    conn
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

pub fn delete_tx(conn: &Connection, id: &str) -> Result<()> {
    let n = conn.execute("DELETE FROM transactions WHERE id = ?1", [id]).map_err(err)?;
    if n == 0 {
        return Err("Không tìm thấy giao dịch này.".into());
    }
    Ok(())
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
        match Fund::parse(&f) {
            Some(Fund::Qcs) => cfg.qcs = c,
            Some(Fund::Q5) => cfg.q5 = c,
            None => {}
        }
    }
    Ok(cfg)
}

pub fn put_config(conn: &Connection, cfg: &Config) -> Result<()> {
    for f in Fund::ALL {
        match cfg.get(f) {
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
