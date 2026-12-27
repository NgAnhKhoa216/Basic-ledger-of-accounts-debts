//! JSON backup/restore and CSV export.
//!
//! Backup format (same shape as the HTML app's file, so either side can read the other's):
//! `{ phienBan, ungDung, xuatLuc, cauhinhQuy, danhmuc, giaodich: [{id, data}], kiemquy: [{id, data}] }`
//! phienBan 1 = written by the HTML app, 2 = written by this app (amounts are integers).
//! Restore merges by id: rows with the same id are replaced, nothing else is deleted.

use crate::db::{self, Result};
use crate::model::*;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const BACKUP_VERSION: i64 = 2;

fn tx_data(t: &Tx) -> Value {
    let mut v = serde_json::to_value(t).unwrap();
    v.as_object_mut().unwrap().remove("id");
    v
}

pub fn export_json(conn: &Connection, now_iso: &str) -> Result<String> {
    let txs = db::all_tx(conn)?;
    let cfg = db::get_config(conn)?;
    let counts = db::all_counts(conn)?;
    let cfg_val = if cfg.is_empty() { Value::Null } else { serde_json::to_value(&cfg).unwrap() };
    let data = json!({
        "phienBan": BACKUP_VERSION,
        "ungDung": "So quy co so (desktop)",
        "xuatLuc": now_iso,
        "quy": db::list_funds(conn)?,
        "cauhinhQuy": cfg_val,
        "danhmuc": db::get_categories(conn)?,
        "mucGiaiChi": db::get_muc(conn)?,
        "hinh": db::images(conn, None)?,
        "khoanMuon": db::all_loans(conn)?,
        "giaodich": txs.iter().map(|t| json!({ "id": t.id, "data": tx_data(t) })).collect::<Vec<_>>(),
        "kiemquy": counts.iter().map(|c| {
            let mut d = serde_json::to_value(c).unwrap();
            d.as_object_mut().unwrap().remove("id");
            json!({ "id": c.id, "data": d })
        }).collect::<Vec<_>>(),
    });
    Ok(serde_json::to_string_pretty(&data).unwrap())
}

/// Everything read from a backup file, already checked.
#[derive(Debug, Clone, Default)]
pub struct Parsed {
    pub version: i64,
    /// Funds listed in the file (JSON backups from this app). Added where this database lacks them.
    pub funds: Vec<FundInfo>,
    pub cfg: Option<Config>,
    pub categories: Option<Vec<String>>,
    /// Mục giải chi, in JSON backups from this app.
    pub muc: Option<Vec<String>>,
    /// Pictures of transactions (JSON backups from this app). Added when missing, never replaced.
    pub images: Vec<db::TxImage>,
    /// Khoản mượn (JSON backups from this app). Written as in the file.
    pub loans: Vec<Loan>,
    pub txs: Vec<Tx>,
    pub counts: Vec<CashCount>,
}

/// What a restore would do, shown to the user before anything is written.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub version: i64,
    pub tx_total: usize,
    pub tx_new: usize,
    pub tx_replace: usize,
    pub count_total: usize,
    pub count_new: usize,
    pub count_replace: usize,
    pub replaces_config: bool,
    pub replaces_categories: bool,
    /// Names of funds the file adds.
    pub new_funds: Vec<String>,
}

// ---------- reading old and new files ----------

fn s(o: &Map<String, Value>, k: &str) -> String {
    match o.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn b(o: &Map<String, Value>, k: &str) -> bool {
    match o.get(k) {
        Some(Value::Bool(x)) => *x,
        Some(Value::String(x)) => !x.is_empty(),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) != 0.0,
        _ => false,
    }
}

/// Whole number of đồng. Accepts 150000, 150000.0 or "150000"; refuses fractions instead of rounding silently.
fn money(v: Option<&Value>, what: &str) -> std::result::Result<Option<i64>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                return Ok(Some(i));
            }
            let f = n.as_f64().unwrap_or(f64::NAN);
            if f.is_finite() && f.fract() == 0.0 && f.abs() < 9.0e15 {
                Ok(Some(f as i64))
            } else {
                Err(format!("{what} không phải số nguyên: {n}"))
            }
        }
        Some(Value::String(x)) if x.trim().is_empty() => Ok(None),
        Some(Value::String(x)) => x.trim().parse::<i64>().map(Some).map_err(|_| format!("{what} không hợp lệ: “{x}”")),
        Some(other) => Err(format!("{what} không hợp lệ: {other}")),
    }
}

fn fund(o: &Map<String, Value>, k: &str) -> std::result::Result<Option<Fund>, String> {
    let v = s(o, k);
    if v.is_empty() {
        return Ok(None);
    }
    Fund::parse(&v).map(Some).ok_or(format!("quỹ “{v}” không hợp lệ"))
}

fn parse_tx(id: &str, o: &Map<String, Value>) -> std::result::Result<Tx, String> {
    let kind_s = s(o, "type");
    let kind = TxType::parse(&kind_s).ok_or(format!("loại “{kind_s}” không hợp lệ"))?;
    let date = s(o, "date");
    if !valid_date(&date) {
        return Err(format!("ngày “{date}” không hợp lệ"));
    }
    let amount = money(o.get("amount"), "Số tiền")?.ok_or("thiếu số tiền")?;
    if amount <= 0 {
        return Err(format!("số tiền phải lớn hơn 0 ({amount})"));
    }
    let qty = money(o.get("qty"), "Số lượng")?.unwrap_or(1);
    if qty < 1 {
        return Err(format!("số lượng phải từ 1 trở lên ({qty})"));
    }
    let dongia = money(o.get("dongia"), "Đơn giá")?;
    if let Some(price) = dongia {
        let calculated = price.checked_mul(qty).ok_or("thành tiền quá lớn")?;
        if calculated != amount {
            return Err(format!("thành tiền {amount} không khớp đơn giá × số lượng ({calculated})"));
        }
    }
    let (f, from, to) = (fund(o, "fund")?, fund(o, "from")?, fund(o, "to")?);
    match kind {
        TxType::Chuyen => {
            if from.is_none() || to.is_none() || from == to {
                return Err("chuyển quỹ thiếu quỹ đi/đến".into());
            }
        }
        _ => {
            if f.is_none() {
                return Err("thiếu quỹ".into());
            }
        }
    }
    let created_at = money(o.get("createdAt"), "createdAt").unwrap_or(None).unwrap_or(0);
    Ok(Tx {
        id: id.to_string(),
        date,
        kind,
        fund: if kind == TxType::Chuyen { None } else { f },
        from: if kind == TxType::Chuyen { from } else { None },
        to: if kind == TxType::Chuyen { to } else { None },
        amount,
        qty,
        dvt: s(o, "dvt"),
        dongia,
        noidung: s(o, "noidung"),
        danhmuc: s(o, "danhmuc"),
        nguoigd: s(o, "nguoigd"),
        ghichu: s(o, "ghichu"),
        hoso: b(o, "hoso"),
        hoso_date: s(o, "hosoDate"),
        cho: b(o, "cho"),
        da_ve: s(o, "daVe"),
        ve_ref: s(o, "veRef"),
        created_at,
    })
}

fn parse_count(id: &str, o: &Map<String, Value>) -> std::result::Result<CashCount, String> {
    let date = s(o, "date");
    if !valid_date(&date) {
        return Err(format!("ngày “{date}” không hợp lệ"));
    }
    let f = fund(o, "fund")?.ok_or("thiếu quỹ")?;
    let expected_id = format!("{date}_{}", f.code());
    if id != expected_id {
        return Err(format!("mã kiểm quỹ không khớp ngày và quỹ (cần {expected_id})"));
    }
    let mut qty = BTreeMap::new();
    if let Some(Value::Object(q)) = o.get("qty") {
        for (k, v) in q {
            let denomination = k.parse::<i64>().ok();
            if !denomination.is_some_and(|d| DENOMS.contains(&d)) {
                return Err(format!("mệnh giá “{k}” không hợp lệ"));
            }
            let count = money(Some(v), "Số tờ")?.unwrap_or(0);
            if count < 0 {
                return Err(format!("số tờ mệnh giá {k} không được âm"));
            }
            qty.insert(k.clone(), count);
        }
    } else if o.get("qty").is_some() {
        return Err("danh sách số tờ không hợp lệ".into());
    }
    let need = |k: &str| -> std::result::Result<i64, String> { money(o.get(k), k)?.ok_or(format!("thiếu {k}")) };
    Ok(CashCount {
        id: id.to_string(),
        date,
        fund: f,
        qty,
        total: need("total")?,
        book: need("book")?,
        diff: need("diff")?,
        reason: s(o, "reason"),
        saved_at: money(o.get("savedAt"), "savedAt").unwrap_or(None).unwrap_or(0),
    })
}

fn parse_cfg(v: &Value) -> std::result::Result<Option<Config>, String> {
    let Value::Object(o) = v else { return Ok(None) };
    let mut cfg = Config::default();
    for f in Fund::all() {
        if let Some(Value::Object(c)) = o.get(f.code()) {
            let ngay = s(c, "ngay");
            if !valid_date(&ngay) {
                return Err(format!("Số dư đầu {}: ngày “{ngay}” không hợp lệ", f.name()));
            }
            let so = money(c.get("so"), "Số dư đầu")?.unwrap_or(0);
            cfg.set(f, Some(FundCfg { ngay, so }));
        }
    }
    Ok(Some(cfg))
}

/// Read and check a backup file. Nothing is written. Any bad row stops the whole restore.
pub fn parse(text: &str) -> Result<Parsed> {
    let text = text.trim_start_matches('\u{feff}');
    let d: Value = serde_json::from_str(text).map_err(|_| "File này không đọc được (không phải JSON).".to_string())?;
    parse_value(&d)
}

/// Check a backup already read into JSON shape (from a JSON file or an Excel file). Nothing is written.
pub fn parse_value(d: &Value) -> Result<Parsed> {
    let Some(gd) = d.get("giaodich").and_then(Value::as_array) else {
        return Err("File này không phải file sao lưu của app (thiếu danh sách giao dịch).".into());
    };
    let version = d.get("phienBan").and_then(Value::as_i64).unwrap_or(1);
    if version > BACKUP_VERSION {
        return Err(format!("File sao lưu phiên bản {version} mới hơn app này (hỗ trợ đến {BACKUP_VERSION}). Hãy cập nhật app."));
    }
    let mut errors = vec![];
    let mut p = Parsed { version, ..Default::default() };
    // Funds first: rows below name them by code.
    if let Some(Value::Array(list)) = d.get("quy") {
        for v in list {
            let Ok(f) = serde_json::from_value::<FundInfo>(v.clone()) else {
                errors.push(format!("Quỹ không hợp lệ: {v}"));
                continue;
            };
            let (code, name) = (f.code.trim(), f.name.trim());
            if code.is_empty() || name.is_empty() {
                errors.push(format!("Quỹ thiếu mã hoặc tên: {v}"));
                continue;
            }
            match Fund::parse(code) {
                Some(have) if have.name() != name => {
                    errors.push(format!("Quỹ mã {code} trong file tên “{name}”, máy này tên “{}”", have.name()));
                }
                Some(_) => p.funds.push(FundInfo { code: code.into(), name: name.into(), weekly: f.weekly }),
                None if Fund::all().iter().any(|x| x.name().to_lowercase() == name.to_lowercase()) => {
                    errors.push(format!("Quỹ “{name}” trong file có mã khác với quỹ cùng tên trên máy này"));
                }
                None => {
                    // Known for this run only, so the rows can be checked; stored only by `apply`.
                    let info = FundInfo { code: code.into(), name: name.into(), weekly: f.weekly };
                    Fund::register(&info);
                    p.funds.push(info);
                }
            }
        }
    }
    match d.get("cauhinhQuy").map(parse_cfg).transpose() {
        Ok(c) => p.cfg = c.flatten(),
        Err(e) => errors.push(e),
    }
    if let Some(Value::Array(list)) = d.get("danhmuc") {
        let names: Vec<String> = list.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        // The HTML saved what was typed; drop blanks/duplicates the same way the settings screen would.
        let mut clean: Vec<String> = vec![];
        for n in names.iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
            if !clean.contains(&n) {
                clean.push(n);
            }
        }
        if !clean.is_empty() {
            p.categories = Some(clean);
        }
    }
    if let Some(Value::Array(list)) = d.get("mucGiaiChi") {
        let mut clean: Vec<String> = vec![];
        for n in list.iter().filter_map(Value::as_str).map(str::trim).filter(|n| !n.is_empty()) {
            if !clean.iter().any(|c| c.to_lowercase() == n.to_lowercase()) && n.chars().count() <= 60 {
                clean.push(n.to_string());
            }
        }
        p.muc = Some(clean);
    }
    if let Some(list) = d.get("khoanMuon") {
        p.loans = serde_json::from_value(list.clone()).map_err(|e| format!("Phần khoản mượn trong file hỏng: {e}"))?;
    }
    if let Some(list) = d.get("hinh") {
        p.images = serde_json::from_value(list.clone()).map_err(|e| format!("Phần hình trong file hỏng: {e}"))?;
    }
    let mut seen = std::collections::HashSet::new();
    for (i, r) in gd.iter().enumerate() {
        // The HTML restore skipped entries without id or data; do the same.
        let (Some(id), Some(Value::Object(o))) = (r.get("id").and_then(Value::as_str), r.get("data")) else { continue };
        // Rows read from Excel carry their sheet row number, which the user can find.
        let at = match o.get("_row") {
            Some(r) => format!("Giao dịch, dòng {r}"),
            None => format!("Giao dịch #{} (id {id})", i + 1),
        };
        if !seen.insert(id.to_string()) {
            errors.push(format!("{at}: trùng id trong file"));
            continue;
        }
        match parse_tx(id, o) {
            Ok(t) => p.txs.push(t),
            Err(e) => errors.push(format!("{at}: {e}")),
        }
    }
    if let Some(Value::Array(kq)) = d.get("kiemquy") {
        let mut seen = std::collections::HashSet::new();
        for (i, r) in kq.iter().enumerate() {
            let (Some(id), Some(Value::Object(o))) = (r.get("id").and_then(Value::as_str), r.get("data")) else { continue };
            if !seen.insert(id.to_string()) {
                errors.push(format!("Kiểm quỹ #{} (id {id}): trùng id trong file", i + 1));
                continue;
            }
            match parse_count(id, o) {
                Ok(c) => p.counts.push(c),
                Err(e) => errors.push(format!("Kiểm quỹ #{} (id {id}): {e}", i + 1)),
            }
        }
    }
    if !errors.is_empty() {
        let n = errors.len();
        let shown: Vec<String> = errors.into_iter().take(5).collect();
        return Err(format!(
            "File có {n} dòng không hợp lệ, chưa khôi phục gì:\n{}{}",
            shown.join("\n"),
            if n > 5 { "\n…" } else { "" }
        ));
    }
    Ok(p)
}

pub fn preview(conn: &Connection, p: &Parsed) -> Result<Preview> {
    let mut tx_replace = 0;
    for t in &p.txs {
        if db::tx_exists(conn, &t.id)? {
            tx_replace += 1;
        }
    }
    let mut count_replace = 0;
    for c in &p.counts {
        if db::count_exists(conn, &c.id)? {
            count_replace += 1;
        }
    }
    Ok(Preview {
        version: p.version,
        tx_total: p.txs.len(),
        tx_new: p.txs.len() - tx_replace,
        tx_replace,
        count_total: p.counts.len(),
        count_new: p.counts.len() - count_replace,
        count_replace,
        replaces_config: p.cfg.is_some(),
        replaces_categories: p.categories.is_some(),
        new_funds: {
            let have = db::list_funds(conn)?;
            p.funds.iter().filter(|f| !have.iter().any(|h| h.code == f.code)).map(|f| f.name.clone()).collect()
        },
    })
}

/// Write everything in one transaction: either the whole file is restored or nothing is.
pub fn apply(conn: &mut Connection, p: &Parsed) -> Result<usize> {
    let tx = db::begin(conn)?;
    for f in &p.funds {
        db::put_fund(&tx, f)?;
    }
    if let Some(c) = &p.cfg {
        db::put_config(&tx, c)?;
    }
    if let Some(list) = &p.categories {
        db::put_categories(&tx, list)?;
    }
    if let Some(list) = &p.muc {
        db::put_muc(&tx, list)?;
    }
    for t in &p.txs {
        db::put_tx(&tx, t)?;
    }
    for c in &p.counts {
        db::put_count(&tx, c)?;
    }
    for im in &p.images {
        db::put_image(&tx, im)?;
    }
    for l in &p.loans {
        db::put_loan(&tx, l)?;
    }
    db::commit(tx)?;
    Ok(p.txs.len() + p.counts.len())
}
