//! Write operations: validate what the user typed, apply the HTML's rules, then store.
//! Kept apart from the Tauri commands so tests can call them with a plain connection.

use crate::calc;
use crate::db::{self, Result};
use crate::model::*;
use rusqlite::Connection;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// Short unique id, same style as the HTML's uid().
pub fn new_id(now_ms: i64) -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0) as u64;
    format!("{}{}{}", base36(nanos ^ (seq << 20)), base36(now_ms.max(0) as u64), base36(seq))
}

fn base36(mut n: u64) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut s = vec![];
    while n > 0 {
        s.push(D[(n % 36) as usize]);
        n /= 36;
    }
    s.reverse();
    String::from_utf8(s).unwrap()
}

/// What the entry form sends. Amount is not sent: it is always dongia × qty.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TxInput {
    /// None for a new transaction.
    pub id: Option<String>,
    pub date: String,
    #[serde(rename = "type")]
    pub kind: TxType,
    pub fund: Option<Fund>,
    pub from: Option<Fund>,
    pub to: Option<Fund>,
    pub qty: i64,
    pub dvt: String,
    pub dongia: i64,
    pub noidung: String,
    pub danhmuc: String,
    pub nguoigd: String,
    pub ghichu: String,
    pub hoso: bool,
    pub cho: bool,
    /// Picture files to attach, saved with the row in the same transaction.
    #[serde(default)]
    pub images: Vec<String>,
}

fn too_long(s: &str, max: usize, what: &str) -> Result<()> {
    if s.chars().count() > max {
        return Err(format!("{what} dài quá {max} ký tự."));
    }
    Ok(())
}

/// Build the stored row from the form, as the HTML's readEntry + saveEntry do.
pub fn build_tx(input: &TxInput, prev: Option<&Tx>, today: &str, now_ms: i64, id: String) -> Result<Tx> {
    if !valid_date(&input.date) {
        return Err("Chọn ngày chứng từ.".into());
    }
    if input.qty < 1 {
        return Err("Số lượng phải từ 1 trở lên.".into());
    }
    if input.dongia < 0 {
        return Err("Đơn giá không được âm.".into());
    }
    let amount = input.dongia.checked_mul(input.qty).ok_or("Thành tiền quá lớn.")?;
    if amount <= 0 {
        return Err("Nhập số tiền lớn hơn 0.".into());
    }
    let noidung = input.noidung.trim().to_string();
    if noidung.is_empty() {
        return Err("Nhập nội dung giao dịch.".into());
    }
    too_long(&noidung, 200, "Nội dung")?;
    too_long(input.dvt.trim(), 20, "Đơn vị tính")?;
    too_long(input.nguoigd.trim(), 60, "Người giao dịch")?;
    too_long(input.ghichu.trim(), 200, "Ghi chú")?;
    let is_chi = input.kind == TxType::Chi;
    let mut t = Tx {
        id,
        date: input.date.clone(),
        kind: input.kind,
        fund: None,
        from: None,
        to: None,
        amount,
        qty: input.qty,
        dvt: input.dvt.trim().to_string(),
        dongia: Some(input.dongia),
        noidung,
        danhmuc: String::new(),
        nguoigd: input.nguoigd.trim().to_string(),
        ghichu: input.ghichu.trim().to_string(),
        hoso: is_chi && input.hoso,
        hoso_date: String::new(),
        cho: false,
        da_ve: String::new(),
        ve_ref: String::new(),
        created_at: prev.map(|p| p.created_at).filter(|&c| c != 0).unwrap_or(now_ms),
    };
    if input.kind == TxType::Chuyen {
        let (Some(from), Some(to)) = (input.from, input.to) else {
            return Err("Chọn quỹ chuyển đi và quỹ nhận.".into());
        };
        if from == to {
            return Err("Quỹ chuyển đi và quỹ nhận phải khác nhau.".into());
        }
        t.from = Some(from);
        t.to = Some(to);
    } else {
        let fund = input.fund.ok_or("Chọn quỹ.")?;
        t.fund = Some(fund);
        t.danhmuc = input.danhmuc.trim().to_string();
        // Only Quỹ nóng chi waits for giải chi. A Quỹ cơ sở chi marked "chờ" before this rule (HTML data)
        // keeps the mark while it is edited, so nothing already waiting disappears.
        let legacy_cho = input.cho && prev.is_some_and(|p| p.cho);
        t.cho = is_chi && (fund.weekly() || legacy_cho);
    }
    if let Some(p) = prev {
        if !p.da_ve.is_empty() {
            t.da_ve = p.da_ve.clone();
            t.ve_ref = p.ve_ref.clone();
            t.cho = false;
        } else if p.kind == TxType::Thu {
            // A giải chi THU keeps its link to the chi it pays back.
            t.ve_ref = p.ve_ref.clone();
        }
    }
    if t.hoso {
        t.hoso_date = prev.map(|p| p.hoso_date.clone()).filter(|d| !d.is_empty()).unwrap_or_else(|| today.to_string());
    }
    Ok(t)
}

pub fn save_tx(conn: &mut Connection, input: &TxInput, today: &str, now_ms: i64) -> Result<Tx> {
    let tx = db::begin(conn)?;
    let prev = match &input.id {
        Some(id) => Some(db::get_tx(&tx, id)?.ok_or("Giao dịch này không còn nữa.")?),
        None => None,
    };
    let id = input.id.clone().unwrap_or_else(|| new_id(now_ms));
    let t = build_tx(input, prev.as_ref(), today, now_ms, id)?;
    db::put_tx(&tx, &t)?;
    for path in &input.images {
        db::put_image(&tx, &read_image(path, &t.id, now_ms)?)?;
    }
    db::commit(tx)?;
    Ok(t)
}

const MAX_IMAGE: u64 = 8 * 1024 * 1024;

/// Read a picture file for a transaction. Only common photo types, at most 8 MB.
pub fn read_image(path: &str, tx_id: &str, now_ms: i64) -> Result<db::TxImage> {
    use base64::Engine;
    let p = std::path::Path::new(path);
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("hinh").to_string();
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => return Err(format!("“{name}” không phải hình (jpg, png, webp, gif, bmp).")),
    };
    let size = std::fs::metadata(p).map_err(|e| format!("Không đọc được “{name}”: {e}"))?.len();
    if size > MAX_IMAGE {
        return Err(format!("Hình “{name}” lớn quá 8 MB."));
    }
    let bytes = std::fs::read(p).map_err(|e| format!("Không đọc được “{name}”: {e}"))?;
    Ok(db::TxImage {
        id: new_id(now_ms),
        tx_id: tx_id.to_string(),
        name,
        mime: mime.into(),
        data: base64::engine::general_purpose::STANDARD.encode(bytes),
        created_at: now_ms,
    })
}

pub fn save_config(conn: &mut Connection, cfg: &Config) -> Result<()> {
    for f in db::load_funds(conn)? {
        match cfg.get(f) {
            Some(c) if valid_date(&c.ngay) => {}
            _ => return Err("Nhập đủ ngày và số dư đầu cho mọi quỹ.".into()),
        }
    }
    let tx = db::begin(conn)?;
    db::put_config(&tx, cfg)?;
    db::commit(tx)
}

/// Save a kiểm quỹ. Total, book balance and difference are recomputed here, never taken from the UI.
pub fn save_count(
    conn: &mut Connection,
    fund: Fund,
    date: &str,
    qty: &BTreeMap<String, i64>,
    reason: &str,
    now_ms: i64,
) -> Result<CashCount> {
    if !valid_date(date) {
        return Err("Chọn ngày kiểm.".into());
    }
    let mut clean = BTreeMap::new();
    for d in DENOMS {
        let n = qty.get(&d.to_string()).copied().unwrap_or(0);
        if n < 0 {
            return Err("Số tờ không được âm.".into());
        }
        clean.insert(d.to_string(), n);
    }
    let txs = db::all_tx(conn)?;
    let cfg = db::get_config(conn)?;
    let r = calc::count_result(&txs, &cfg, fund, date, &clean);
    let Some(book) = r.book else {
        return Err(match cfg.get(fund) {
            None => "Nhập số dư đầu cho quỹ này trước.".into(),
            Some(c) => format!("Ngày kiểm trước ngày bắt đầu theo dõi ({}).", calc::dmy(&c.ngay)),
        });
    };
    let diff = r.total - book;
    let reason = reason.trim();
    if diff != 0 && reason.is_empty() {
        return Err("Có chênh lệch, cần ghi giải trình.".into());
    }
    let c = CashCount {
        id: format!("{date}_{}", fund.code()),
        date: date.to_string(),
        fund,
        qty: clean,
        total: r.total,
        book,
        diff,
        reason: reason.to_string(),
        saved_at: now_ms,
    };
    db::put_count(conn, &c)?;
    Ok(c)
}

/// Add a fund from the start screen, with its start date and opening balance, in one transaction.
pub fn add_fund(conn: &mut Connection, name: &str, weekly: bool, start: &FundCfg, now_ms: i64) -> Result<FundInfo> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Nhập tên quỹ.".into());
    }
    too_long(name, 60, "Tên quỹ")?;
    if !valid_date(&start.ngay) {
        return Err("Chọn ngày bắt đầu theo dõi.".into());
    }
    let info = FundInfo { code: format!("f{}", new_id(now_ms)), name: name.to_string(), weekly };
    let tx = db::begin(conn)?;
    db::put_fund(&tx, &info)?;
    tx.execute(
        "INSERT INTO fund_config (fund, start_date, opening) VALUES (?1, ?2, ?3)",
        rusqlite::params![info.code, start.ngay, start.so],
    )
    .map_err(|e| format!("Lỗi cơ sở dữ liệu: {e}"))?;
    db::commit(tx)?;
    Fund::register(&info);
    Ok(info)
}

/// "Trả lại quỹ mượn": a transfer from the borrowing fund back to the lender, at most what is still owed.
/// Owed is calc::net_loan over every row, read inside the same transaction as the insert.
pub fn repay_loan(conn: &mut Connection, amount: i64, today: &str, now_ms: i64) -> Result<Tx> {
    let tx = db::begin(conn)?;
    let owed = calc::net_loan(&db::all_tx(&tx)?);
    if owed == 0 {
        return Err("Không có khoản mượn nào giữa Quỹ cơ sở và Quỹ nóng.".into());
    }
    if amount <= 0 || amount > owed.abs() {
        return Err(format!("Số tiền trả phải từ 1 đến {} đồng.", owed.abs()));
    }
    // Positive owed: Quỹ cơ sở borrowed from Quỹ nóng, so it pays Quỹ nóng back.
    let (from, to) = if owed > 0 { (Fund::Qcs, Fund::Q5) } else { (Fund::Q5, Fund::Qcs) };
    let input = TxInput {
        id: None,
        date: today.to_string(),
        kind: TxType::Chuyen,
        fund: None,
        from: Some(from),
        to: Some(to),
        qty: 1,
        dvt: String::new(),
        dongia: amount,
        noidung: if amount == owed.abs() { "Trả hết quỹ mượn".into() } else { "Trả lại quỹ mượn".into() },
        danhmuc: String::new(),
        nguoigd: String::new(),
        ghichu: String::new(),
        hoso: false,
        cho: false,
        images: vec![],
    };
    let t = build_tx(&input, None, today, now_ms, new_id(now_ms))?;
    db::put_tx(&tx, &t)?;
    db::commit(tx)?;
    Ok(t)
}
