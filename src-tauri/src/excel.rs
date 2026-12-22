//! Excel (.xlsx) export and import.
//!
//! The workbook holds the same data as the JSON backup, one sheet per part:
//! "Giao dịch", "Danh mục", "Số dư đầu", "Kiểm quỹ". Import reads the sheets back into the JSON
//! backup shape and goes through `backup::parse_value`, so both formats share every check.
//! Columns are found by their header text, so the user may reorder them or add rows by hand.
//! A row with an empty "Mã" is a new transaction and gets a new id.

use crate::backup;
use crate::db::{self, Result};
use crate::model::*;
use calamine::{open_workbook_auto, Data, DataType, Reader};
use rusqlite::Connection;
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook, Worksheet};
use serde_json::{json, Map, Value};

const S_TX: &str = "Giao dịch";
const S_CAT: &str = "Danh mục";
const S_CFG: &str = "Số dư đầu";
const S_COUNT: &str = "Kiểm quỹ";

#[derive(Clone, Copy, PartialEq)]
enum Col {
    Text,
    Date,
    Money,
    Bool,
    Kind,
    Fund,
}

/// Transaction sheet: (header, JSON key in the backup format, cell kind).
const TX_COLS: [(&str, &str, Col); 20] = [
    ("Mã", "id", Col::Text),
    ("Ngày", "date", Col::Date),
    ("Loại", "type", Col::Kind),
    ("Quỹ", "fund", Col::Fund),
    ("Chuyển từ", "from", Col::Fund),
    ("Chuyển đến", "to", Col::Fund),
    ("Đơn giá", "dongia", Col::Money),
    ("Số lượng", "qty", Col::Money),
    ("ĐVT", "dvt", Col::Text),
    ("Thành tiền", "amount", Col::Money),
    ("Nội dung", "noidung", Col::Text),
    ("Danh mục", "danhmuc", Col::Text),
    ("Người giao dịch", "nguoigd", Col::Text),
    ("Ghi chú", "ghichu", Col::Text),
    ("Hồ sơ", "hoso", Col::Bool),
    ("Ngày làm hồ sơ", "hosoDate", Col::Date),
    ("Chờ giải chi", "cho", Col::Bool),
    ("Ngày giải chi về", "daVe", Col::Date),
    ("Mã dòng liên quan", "veRef", Col::Text),
    ("Tạo lúc", "createdAt", Col::Money),
];

const COUNT_HEAD: [&str; 7] = ["Ngày", "Quỹ", "Tổng đếm", "Sổ sách", "Chênh lệch", "Lý do", "Lưu lúc"];

fn xerr(e: rust_xlsxwriter::XlsxError) -> String {
    format!("Không ghi được file Excel: {e}")
}

struct Fmt {
    head: Format,
    date: Format,
    money: Format,
}

fn put_date(ws: &mut Worksheet, r: u32, c: u16, d: &str, f: &Fmt) -> Result<()> {
    if d.is_empty() {
        return Ok(());
    }
    match ExcelDateTime::parse_from_str(d) {
        Ok(dt) => ws.write_datetime_with_format(r, c, &dt, &f.date).map(|_| ()).map_err(xerr),
        Err(_) => ws.write_string(r, c, d).map(|_| ()).map_err(xerr),
    }
}

fn put_money(ws: &mut Worksheet, r: u32, c: u16, v: i64, f: &Fmt) -> Result<()> {
    // Amounts in đồng stay far below 2^53, so f64 holds them exactly.
    ws.write_number_with_format(r, c, v as f64, &f.money).map(|_| ()).map_err(xerr)
}

fn header(ws: &mut Worksheet, cols: &[&str], f: &Fmt) -> Result<()> {
    for (c, h) in cols.iter().enumerate() {
        ws.write_string_with_format(0, c as u16, *h, &f.head).map_err(xerr)?;
        ws.set_column_width(c as u16, 14).map_err(xerr)?;
    }
    ws.set_freeze_panes(1, 0).map_err(xerr)?;
    Ok(())
}

fn fund_name(f: Option<Fund>) -> &'static str {
    f.map(Fund::name).unwrap_or("")
}

pub fn export(conn: &Connection, path: &str) -> Result<usize> {
    let txs = db::all_tx(conn)?;
    let cfg = db::get_config(conn)?;
    let cats = db::get_categories(conn)?;
    let counts = db::all_counts(conn)?;
    let f = Fmt {
        head: Format::new().set_bold(),
        date: Format::new().set_num_format("dd/mm/yyyy"),
        money: Format::new().set_num_format("#,##0"),
    };
    let mut wb = Workbook::new();

    let ws = wb.add_worksheet().set_name(S_TX).map_err(xerr)?;
    header(ws, &TX_COLS.map(|c| c.0), &f)?;
    ws.set_column_width(10, 36).map_err(xerr)?;
    for (i, t) in crate::calc::sorted(&txs).into_iter().enumerate() {
        let r = i as u32 + 1;
        let w = |ws: &mut Worksheet, c: u16, s: &str| ws.write_string(r, c, s).map(|_| ()).map_err(xerr);
        w(ws, 0, &t.id)?;
        put_date(ws, r, 1, &t.date, &f)?;
        w(ws, 2, t.kind.name())?;
        w(ws, 3, fund_name(t.fund))?;
        w(ws, 4, fund_name(t.from))?;
        w(ws, 5, fund_name(t.to))?;
        if let Some(p) = t.dongia {
            put_money(ws, r, 6, p, &f)?;
        }
        put_money(ws, r, 7, t.qty, &f)?;
        w(ws, 8, &t.dvt)?;
        put_money(ws, r, 9, t.amount, &f)?;
        w(ws, 10, &t.noidung)?;
        w(ws, 11, &t.danhmuc)?;
        w(ws, 12, &t.nguoigd)?;
        w(ws, 13, &t.ghichu)?;
        w(ws, 14, if t.hoso { "Có" } else { "" })?;
        put_date(ws, r, 15, &t.hoso_date, &f)?;
        w(ws, 16, if t.cho { "Có" } else { "" })?;
        put_date(ws, r, 17, &t.da_ve, &f)?;
        w(ws, 18, &t.ve_ref)?;
        ws.write_number(r, 19, t.created_at as f64).map_err(xerr)?;
    }

    let ws = wb.add_worksheet().set_name(S_CAT).map_err(xerr)?;
    header(ws, &["Danh mục"], &f)?;
    ws.set_column_width(0, 36).map_err(xerr)?;
    for (i, c) in cats.iter().enumerate() {
        ws.write_string(i as u32 + 1, 0, c).map_err(xerr)?;
    }

    let ws = wb.add_worksheet().set_name(S_CFG).map_err(xerr)?;
    header(ws, &["Quỹ", "Tính từ ngày", "Số dư đầu"], &f)?;
    let mut r = 1;
    for fd in Fund::all() {
        if let Some(c) = cfg.get(fd) {
            ws.write_string(r, 0, fd.name()).map_err(xerr)?;
            put_date(ws, r, 1, &c.ngay, &f)?;
            put_money(ws, r, 2, c.so, &f)?;
            r += 1;
        }
    }

    let ws = wb.add_worksheet().set_name(S_COUNT).map_err(xerr)?;
    let mut head: Vec<String> = COUNT_HEAD.iter().map(|s| s.to_string()).collect();
    head.extend(DENOMS.iter().map(|d| d.to_string()));
    header(ws, &head.iter().map(String::as_str).collect::<Vec<_>>(), &f)?;
    for (i, c) in counts.iter().enumerate() {
        let r = i as u32 + 1;
        put_date(ws, r, 0, &c.date, &f)?;
        ws.write_string(r, 1, c.fund.name()).map_err(xerr)?;
        put_money(ws, r, 2, c.total, &f)?;
        put_money(ws, r, 3, c.book, &f)?;
        put_money(ws, r, 4, c.diff, &f)?;
        ws.write_string(r, 5, &c.reason).map_err(xerr)?;
        ws.write_number(r, 6, c.saved_at as f64).map_err(xerr)?;
        for (j, d) in DENOMS.iter().enumerate() {
            let n = c.qty.get(&d.to_string()).copied().unwrap_or(0);
            ws.write_number(r, 7 + j as u16, n as f64).map_err(xerr)?;
        }
    }

    wb.save(path).map_err(xerr)?;
    Ok(txs.len())
}

// ---------- import ----------

fn date_text(s: &str) -> String {
    // Accept 2026-03-01 and 1/3/2026 (dd/mm/yyyy, as typed in Vietnam).
    let parts: Vec<&str> = s.split('/').map(str::trim).collect();
    if let [d, m, y] = parts[..] {
        if let (Ok(d), Ok(m), Ok(y)) = (d.parse::<u32>(), m.parse::<u32>(), y.parse::<i32>()) {
            return format!("{y:04}-{m:02}-{d:02}");
        }
    }
    s.to_string()
}

fn match_name(s: &str, names: &[(&str, &str)]) -> String {
    let low = s.trim().to_lowercase();
    names.iter().find(|(code, name)| low == *code || low == name.to_lowercase()).map(|(c, _)| c.to_string()).unwrap_or(low)
}

/// One cell as the JSON value the backup format would hold.
fn cell(d: &Data, kind: Col) -> std::result::Result<Value, String> {
    if let Data::Error(e) = d {
        return Err(format!("ô bị lỗi ({e})"));
    }
    if matches!(d, Data::Empty) {
        return Ok(Value::Null);
    }
    if let Data::String(s) = d {
        if s.trim().is_empty() {
            return Ok(Value::Null);
        }
    }
    Ok(match kind {
        Col::Date => match d {
            Data::String(s) => json!(date_text(s.trim())),
            Data::DateTimeIso(s) => json!(s.chars().take(10).collect::<String>()),
            _ => match d.as_datetime() {
                Some(dt) => json!(dt.format("%Y-%m-%d").to_string()),
                None => return Err(format!("ngày “{d}” không hợp lệ")),
            },
        },
        Col::Money => match d {
            Data::Int(i) => json!(i),
            Data::Float(x) => json!(x),
            _ => json!(d.to_string().trim()),
        },
        Col::Bool => match d {
            Data::Bool(b) => json!(b),
            Data::Int(_) | Data::Float(_) => json!(d.as_f64().unwrap_or(0.0) != 0.0),
            _ => {
                let s = d.to_string().trim().to_lowercase();
                json!(!matches!(s.as_str(), "" | "không" | "chưa" | "0" | "false"))
            }
        },
        Col::Kind => json!(match_name(&d.to_string(), &[("thu", "Thu"), ("chi", "Chi"), ("chuyen", "Chuyển quỹ"), ("chuyen", "Chuyển")])),
        Col::Fund => json!(match_name(&d.to_string(), &Fund::all().iter().map(|f| (f.code(), f.name())).collect::<Vec<_>>())),
        Col::Text => match d {
            // Whole numbers typed into a text column (an id, a phone number) must not become "12.0".
            Data::Float(x) if x.fract() == 0.0 => json!(format!("{}", *x as i64)),
            _ => json!(d.to_string().trim()),
        },
    })
}

/// Rows of a sheet as maps from header text to cell. Empty rows are skipped.
/// Each row keeps its Excel row number for error messages.
fn rows(range: &calamine::Range<Data>) -> Vec<(usize, Vec<(String, Data)>)> {
    let mut it = range.rows();
    let Some(head) = it.next() else { return vec![] };
    let head: Vec<String> = head.iter().map(|h| h.to_string().trim().to_string()).collect();
    it.enumerate()
        .filter(|(_, r)| r.iter().any(|c| !matches!(c, Data::Empty) && !c.to_string().trim().is_empty()))
        .map(|(i, r)| (i + 2, head.iter().cloned().zip(r.iter().cloned()).collect()))
        .collect()
}

fn get<'a>(row: &'a [(String, Data)], h: &str) -> Option<&'a Data> {
    row.iter().find(|(k, _)| k.eq_ignore_ascii_case(h)).map(|(_, v)| v)
}

/// Read an .xlsx file into the JSON backup shape. Rows with mistakes are reported with their sheet and row.
pub fn read(path: &str, now_ms: i64) -> Result<Value> {
    let mut wb = open_workbook_auto(path).map_err(|e| format!("Không đọc được file Excel: {e}"))?;
    let names = wb.sheet_names();
    let sheet = |wb: &mut calamine::Sheets<_>, name: &str| -> Result<Option<calamine::Range<Data>>> {
        if !names.iter().any(|n| n == name) {
            return Ok(None);
        }
        wb.worksheet_range(name).map(Some).map_err(|e| format!("Không đọc được sheet “{name}”: {e}"))
    };
    let Some(tx_range) = sheet(&mut wb, S_TX)? else {
        return Err(format!("File Excel không có sheet “{S_TX}”. Hãy dùng file do app xuất ra làm mẫu."));
    };
    let mut errors = vec![];
    let mut gd = vec![];
    for (n, (row_no, row)) in rows(&tx_range).into_iter().enumerate() {
        let mut o = Map::new();
        for (h, key, kind) in TX_COLS {
            if let Some(d) = get(&row, h) {
                match cell(d, kind) {
                    Ok(Value::Null) => {}
                    Ok(v) => {
                        o.insert(key.into(), v);
                    }
                    Err(e) => errors.push(format!("{S_TX}, dòng {row_no}, cột {h}: {e}")),
                }
            }
        }
        // Typed only Đơn giá and Số lượng: Thành tiền follows from them.
        if o.get("amount").is_none() {
            if let Some(p) = o.get("dongia").and_then(Value::as_f64) {
                let q = o.get("qty").and_then(Value::as_f64).unwrap_or(1.0);
                o.insert("amount".into(), json!(p * q));
            }
        }
        let id = match o.remove("id") {
            Some(Value::String(s)) if !s.is_empty() => s,
            _ => crate::service::new_id(now_ms),
        };
        if o.get("createdAt").is_none() {
            o.insert("createdAt".into(), json!(now_ms + n as i64));
        }
        o.insert("_row".into(), json!(row_no));
        gd.push(json!({ "id": id, "data": Value::Object(o) }));
    }

    let mut d = json!({ "phienBan": backup::BACKUP_VERSION, "giaodich": [] });
    if let Some(r) = sheet(&mut wb, S_CAT)? {
        let list: Vec<String> = rows(&r).into_iter().filter_map(|(_, row)| row.first().map(|(_, v)| v.to_string().trim().to_string())).collect();
        d["danhmuc"] = json!(list);
    }
    if let Some(r) = sheet(&mut wb, S_CFG)? {
        let mut cfg = Map::new();
        for (row_no, row) in rows(&r) {
            let f = get(&row, "Quỹ").map(|v| cell(v, Col::Fund));
            let ngay = get(&row, "Tính từ ngày").map(|v| cell(v, Col::Date));
            let so = get(&row, "Số dư đầu").map(|v| cell(v, Col::Money));
            match (f, ngay, so) {
                (Some(Ok(Value::String(f))), Some(Ok(ngay)), Some(Ok(so))) if Fund::parse(&f).is_some() => {
                    cfg.insert(f, json!({ "ngay": ngay, "so": so }));
                }
                _ => errors.push(format!("{S_CFG}, dòng {row_no}: cần đủ Quỹ, Tính từ ngày và Số dư đầu")),
            }
        }
        if !cfg.is_empty() {
            d["cauhinhQuy"] = Value::Object(cfg);
        }
    }
    if let Some(r) = sheet(&mut wb, S_COUNT)? {
        let mut kq = vec![];
        for (row_no, row) in rows(&r) {
            let mut o = Map::new();
            let mut put = |key: &str, h: &str, kind: Col| {
                if let Some(v) = get(&row, h) {
                    match cell(v, kind) {
                        Ok(v) => {
                            o.insert(key.into(), v);
                        }
                        Err(e) => errors.push(format!("{S_COUNT}, dòng {row_no}, cột {h}: {e}")),
                    }
                }
            };
            put("date", "Ngày", Col::Date);
            put("fund", "Quỹ", Col::Fund);
            put("total", "Tổng đếm", Col::Money);
            put("book", "Sổ sách", Col::Money);
            put("diff", "Chênh lệch", Col::Money);
            put("reason", "Lý do", Col::Text);
            put("savedAt", "Lưu lúc", Col::Money);
            let mut qty = Map::new();
            for den in DENOMS {
                if let Some(v) = get(&row, &den.to_string()) {
                    match cell(v, Col::Money) {
                        Ok(Value::Null) => {}
                        Ok(v) => {
                            qty.insert(den.to_string(), v);
                        }
                        Err(e) => errors.push(format!("{S_COUNT}, dòng {row_no}, mệnh giá {den}: {e}")),
                    }
                }
            }
            o.insert("qty".into(), Value::Object(qty));
            let id = format!("{}_{}", o.get("date").and_then(Value::as_str).unwrap_or(""), o.get("fund").and_then(Value::as_str).unwrap_or(""));
            kq.push(json!({ "id": id, "data": Value::Object(o) }));
        }
        d["kiemquy"] = json!(kq);
    }
    if !errors.is_empty() {
        let n = errors.len();
        let shown: Vec<String> = errors.into_iter().take(5).collect();
        return Err(format!("File có {n} ô không hợp lệ, chưa nhập gì:\n{}{}", shown.join("\n"), if n > 5 { "\n…" } else { "" }));
    }
    // A category typed on a row but missing from the "Danh mục" sheet joins the list, so it can be picked later.
    if let Some(Value::Array(list)) = d.get_mut("danhmuc") {
        for t in &gd {
            if let Some(Value::String(c)) = t["data"].get("danhmuc") {
                if !c.is_empty() && !list.iter().any(|x| x == c) {
                    list.push(json!(c));
                }
            }
        }
    }
    d["giaodich"] = json!(gd);
    Ok(d)
}

/// Read and check an Excel file. Nothing is written.
pub fn parse(path: &str, now_ms: i64) -> Result<backup::Parsed> {
    backup::parse_value(&read(path, now_ms)?)
}

/// Sổ of one fund laid out like the user's paper workbook: NGÀY CHỨNG TỪ, NỘI DUNG, TỒN ĐẦU, THU, CHI, TỒN CUỐI,
/// one line per giao dịch with the running balance. `month` = None writes every line since the start date.
/// Money in (tạm ứng, nhận chuyển) is orange, spending and giải chi green, as in that workbook.
pub fn report(txs: &[Tx], cfg: &Config, fund: Fund, month: Option<&str>, path: &str) -> Result<usize> {
    use rust_xlsxwriter::{Color, FormatAlign, FormatBorder};
    use crate::calc;
    let c = cfg.get(fund).ok_or(format!("Chưa có số dư đầu cho {}.", fund.name()))?;
    let from = match month {
        Some(m) => format!("{m}-01").max(c.ngay.clone()),
        None => c.ngay.clone(),
    };
    let opening = calc::balance_before(txs, cfg, fund, &from).unwrap_or(c.so);
    let rows: Vec<&Tx> = calc::fund_rows(txs, cfg, fund)
        .into_iter()
        .filter(|t| t.date.as_str() >= from.as_str() && month.is_none_or(|m| calc::month_of(&t.date) == m))
        .collect();

    let blue = Color::RGB(0x2F75B5);
    let base = || Format::new().set_border(FormatBorder::Thin).set_font_name("Times New Roman").set_font_size(12);
    let head = base().set_bold().set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter).set_text_wrap();
    let head_blue = head.clone().set_font_color(blue);
    let money = |f: Format| f.set_num_format("#,##0");
    let date = |f: Format| f.set_num_format("dd/mm/yyyy").set_align(FormatAlign::Center);
    // (row fill, text colour, fill of the THU/CHI amount cell)
    let thu_style = (Color::RGB(0xF9D08B), Color::RGB(0xC00000), Color::RGB(0xFFFF00));
    let chi_style = (Color::RGB(0xA9D08E), Color::Black, Color::RGB(0x8EA9DB));

    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let title: String = fund.name().chars().filter(|ch| !"[]:*?/\\".contains(*ch)).take(31).collect();
    ws.set_name(&title).map_err(xerr)?;
    let cols = ["NGÀY CHỨNG TỪ", "NỘI DUNG", "TỒN ĐẦU", "THU", "CHI", "TỒN CUỐI"];
    for (i, h) in cols.iter().enumerate() {
        let f = if *h == "TỒN ĐẦU" || *h == "TỒN CUỐI" { &head_blue } else { &head };
        ws.write_string_with_format(0, i as u16, *h, f).map_err(xerr)?;
    }
    for (i, w) in [14.0, 60.0, 16.0, 16.0, 16.0, 16.0].into_iter().enumerate() {
        ws.set_column_width(i as u16, w).map_err(xerr)?;
    }
    ws.set_row_height(0, 30).map_err(xerr)?;
    ws.set_freeze_panes(1, 0).map_err(xerr)?;
    // Print on landscape pages, all six columns on one page width.
    ws.set_landscape();
    ws.set_print_fit_to_pages(1, 0);
    ws.set_repeat_rows(0, 0).map_err(xerr)?;

    let bold = base().set_bold();
    ws.write_blank(1, 0, &bold).map_err(xerr)?;
    ws.write_string_with_format(1, 1, format!("TỒN ĐẦU ({})", fund.name()), &bold).map_err(xerr)?;
    ws.write_number_with_format(1, 2, opening as f64, &money(bold.clone().set_background_color(Color::RGB(0xFCE4D6)))).map_err(xerr)?;
    ws.write_blank(1, 3, &bold).map_err(xerr)?;
    ws.write_blank(1, 4, &bold).map_err(xerr)?;
    ws.write_number_with_format(1, 5, opening as f64, &money(bold.clone().set_font_color(blue))).map_err(xerr)?;

    let mut bal = opening;
    for (i, t) in rows.iter().enumerate() {
        let r = i as u32 + 2;
        let e = calc::effect(t, fund);
        // A giải chi THU pays spending back, so it sits with the spending.
        let (fill, ink, hit) = if e > 0 && t.ve_ref.is_empty() { thu_style } else { chi_style };
        let cell = base().set_background_color(fill).set_font_color(ink).set_bold();
        let text = if t.kind == TxType::Chuyen {
            let what = calc::describe_counterparty(t, fund);
            if t.noidung.is_empty() { what } else { format!("{what} - {}", t.noidung) }
        } else if t.noidung.is_empty() {
            t.danhmuc.clone()
        } else {
            t.noidung.clone()
        };
        match ExcelDateTime::parse_from_str(&t.date) {
            Ok(d) => ws.write_datetime_with_format(r, 0, &d, &date(cell.clone())),
            Err(_) => ws.write_string_with_format(r, 0, &t.date, &cell),
        }
        .map_err(xerr)?;
        ws.write_string_with_format(r, 1, &text, &cell).map_err(xerr)?;
        ws.write_number_with_format(r, 2, bal as f64, &money(cell.clone())).map_err(xerr)?;
        let amount = money(cell.clone().set_background_color(hit));
        if e > 0 {
            ws.write_number_with_format(r, 3, e as f64, &amount).map_err(xerr)?;
            ws.write_blank(r, 4, &cell).map_err(xerr)?;
        } else {
            ws.write_blank(r, 3, &cell).map_err(xerr)?;
            ws.write_number_with_format(r, 4, -e as f64, &amount).map_err(xerr)?;
        }
        bal += e;
        ws.write_number_with_format(r, 5, bal as f64, &money(cell.set_font_color(blue))).map_err(xerr)?;
    }
    ws.autofilter(0, 0, rows.len() as u32 + 1, 5).map_err(xerr)?;
    wb.save(path).map_err(xerr)?;
    Ok(rows.len())
}
