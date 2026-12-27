//! Database, write rules, giải chi, backup/restore. Each test uses its own database.

use so_quy_lib::{backup, calc, db, excel, model::*, service};
use std::collections::BTreeMap;

fn input(kind: TxType, fund: Option<Fund>, qty: i64, dongia: i64) -> service::TxInput {
    service::TxInput {
        id: None,
        date: "2026-12-10".into(),
        kind,
        fund,
        from: None,
        to: None,
        qty,
        dvt: "chai".into(),
        dongia,
        noidung: "Nước suối".into(),
        danhmuc: "Mua ngoài / hàng hóa".into(),
        nguoigd: "Lan".into(),
        ghichu: String::new(),
        hoso: false,
        cho: false,
        images: vec![],
    }
}

fn setup() -> rusqlite::Connection {
    let mut c = db::open_in_memory();
    service::save_config(
        &mut c,
        &Config(BTreeMap::from([
            ("qcs".to_string(), Some(FundCfg { ngay: "2026-12-01".into(), so: 1_000_000 })),
            ("q5".to_string(), Some(FundCfg { ngay: "2026-12-01".into(), so: 5_000_000 })),
        ])),
    )
    .unwrap();
    c
}

#[test]
fn amount_is_quantity_times_price() {
    let mut c = setup();
    let t = service::save_tx(&mut c, &input(TxType::Chi, Some(Fund::Q5), 3, 12_000), "2026-12-10", 1).unwrap();
    assert_eq!(t.amount, 36_000);
    assert!(t.cho, "every Quỹ nóng chi waits for giải chi");
    let mut qcs = input(TxType::Chi, Some(Fund::Qcs), 1, 12_000);
    qcs.cho = true;
    assert!(!service::save_tx(&mut c, &qcs, "2026-12-10", 1).unwrap().cho, "Quỹ cơ sở chi never waits for giải chi");
    let saved = db::get_tx(&c, &t.id).unwrap().unwrap();
    assert_eq!(saved, t);
}

#[test]
fn invalid_entries_are_refused() {
    let mut c = setup();
    let zero = input(TxType::Thu, Some(Fund::Qcs), 1, 0);
    assert!(service::save_tx(&mut c, &zero, "2026-12-10", 1).is_err());
    let mut bad_date = input(TxType::Thu, Some(Fund::Qcs), 1, 5);
    bad_date.date = "2026-02-30".into();
    assert!(service::save_tx(&mut c, &bad_date, "2026-12-10", 1).is_err());
    let mut same = input(TxType::Chuyen, None, 1, 5);
    same.from = Some(Fund::Qcs);
    same.to = Some(Fund::Qcs);
    assert!(service::save_tx(&mut c, &same, "2026-12-10", 1).is_err());
    let mut empty = input(TxType::Thu, Some(Fund::Qcs), 1, 5);
    empty.noidung = "  ".into();
    assert!(service::save_tx(&mut c, &empty, "2026-12-10", 1).is_err());
    let huge = input(TxType::Thu, Some(Fund::Qcs), i64::MAX, 2);
    assert!(service::save_tx(&mut c, &huge, "2026-12-10", 1).is_err());
    assert!(db::all_tx(&c).unwrap().is_empty());
}

#[test]
fn edit_keeps_creation_time_hoso_date_and_refund() {
    let mut c = setup();
    let mut i = input(TxType::Chi, Some(Fund::Q5), 1, 50_000);
    i.hoso = true;
    let t = service::save_tx(&mut c, &i, "2026-12-10", 111).unwrap();
    assert_eq!(t.hoso_date, "2026-12-10");
    db::refund(&mut c, &t.id, "2026-12-15", "R1", 222).unwrap();
    let mut e = i.clone();
    e.id = Some(t.id.clone());
    e.noidung = "Nước suối Lavie".into();
    let edited = service::save_tx(&mut c, &e, "2026-12-20", 333).unwrap();
    assert_eq!(edited.created_at, 111);
    assert_eq!(edited.hoso_date, "2026-12-10");
    assert_eq!((edited.da_ve.as_str(), edited.ve_ref.as_str(), edited.cho), ("2026-12-15", "R1", false));
}

#[test]
fn refund_writes_thu_once_and_links_both_rows() {
    let mut c = setup();
    let t = service::save_tx(&mut c, &input(TxType::Chi, Some(Fund::Q5), 2, 100_000), "2026-12-10", 1).unwrap();
    let (txs, cfg) = (db::all_tx(&c).unwrap(), db::get_config(&c).unwrap());
    let before = calc::fund_balance(&txs, &cfg, Fund::Q5).unwrap();
    let thu = db::refund(&mut c, &t.id, "2026-12-15", "R1", 2).unwrap();
    assert_eq!((thu.kind, thu.fund, thu.amount), (TxType::Thu, Some(Fund::Q5), 200_000));
    assert_eq!(thu.ve_ref, t.id);
    assert_eq!(thu.danhmuc, "Thu khác");
    assert!(thu.hoso);
    let chi = db::get_tx(&c, &t.id).unwrap().unwrap();
    assert_eq!((chi.da_ve.as_str(), chi.ve_ref.as_str(), chi.cho), ("2026-12-15", "R1", false));
    // Second tick (double click, second window…) is refused and writes nothing.
    let again = db::refund(&mut c, &t.id, "2026-12-16", "R2", 3);
    assert!(again.unwrap_err().contains("đã được giải chi"));
    let txs = db::all_tx(&c).unwrap();
    assert_eq!(txs.len(), 2);
    assert_eq!(calc::fund_balance(&txs, &cfg, Fund::Q5).unwrap(), before + 200_000);
    assert!(calc::pending_refunds(&txs).is_empty());
}

#[test]
fn refund_failure_leaves_nothing_half_done() {
    let mut c = setup();
    let t = service::save_tx(&mut c, &input(TxType::Chi, Some(Fund::Q5), 1, 10), "2026-12-10", 1).unwrap();
    // New id collides with the chi itself: the THU insert must not happen and the chi must stay waiting.
    assert!(db::refund(&mut c, &t.id, "2026-12-15", &t.id, 2).is_err());
    let rows = db::all_tx(&c).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(calc::is_waiting(&rows[0]));
    // Not a chi / not waiting.
    let q = service::save_tx(&mut c, &input(TxType::Chi, Some(Fund::Qcs), 1, 10), "2026-12-10", 1).unwrap();
    assert!(db::refund(&mut c, &q.id, "2026-12-15", "X", 2).is_err());
    let th = service::save_tx(&mut c, &input(TxType::Thu, Some(Fund::Qcs), 1, 10), "2026-12-10", 1).unwrap();
    assert!(db::refund(&mut c, &th.id, "2026-12-15", "Y", 2).is_err());
    assert_eq!(db::all_tx(&c).unwrap().len(), 3);
}

#[test]
fn week_hoso_tick_updates_all_lines_in_one_go() {
    let mut c = setup();
    let a = service::save_tx(&mut c, &input(TxType::Chi, Some(Fund::Q5), 1, 10), "2026-12-10", 1).unwrap();
    let mut other = input(TxType::Chi, Some(Fund::Q5), 1, 20);
    other.danhmuc = "Đồ cúng".into();
    let b = service::save_tx(&mut c, &other, "2026-12-10", 2).unwrap();
    let (txs, cfg) = (db::all_tx(&c).unwrap(), db::get_config(&c).unwrap());
    let ids = calc::hoso_scope(&txs, &cfg, Fund::Q5, "2026-12-07", Some("Mua ngoài"));
    assert_eq!(ids, vec![a.id.clone()]);
    assert_eq!(db::set_hoso(&mut c, &ids, true, "2026-12-20").unwrap(), 1);
    assert!(db::get_tx(&c, &a.id).unwrap().unwrap().hoso);
    assert!(!db::get_tx(&c, &b.id).unwrap().unwrap().hoso);
}

#[test]
fn count_needs_reason_when_off_and_uses_date_balance() {
    let mut c = setup();
    service::save_tx(&mut c, &input(TxType::Thu, Some(Fund::Qcs), 1, 500_000), "2026-12-10", 1).unwrap();
    let mut qty = BTreeMap::new();
    qty.insert("500000".to_string(), 2);
    // At 2026-12-05 the book is still 1 000 000: matches.
    let ok = service::save_count(&mut c, Fund::Qcs, "2026-12-05", &qty, "", 1).unwrap();
    assert_eq!((ok.total, ok.book, ok.diff), (1_000_000, 1_000_000, 0));
    // At 2026-12-10 the book is 1 500 000: short by 500 000, reason required.
    assert!(service::save_count(&mut c, Fund::Qcs, "2026-12-10", &qty, " ", 1).is_err());
    let off = service::save_count(&mut c, Fund::Qcs, "2026-12-10", &qty, "Chưa nộp", 2).unwrap();
    assert_eq!(off.diff, -500_000);
    assert!(service::save_count(&mut c, Fund::Qcs, "2026-11-30", &qty, "x", 1).is_err());
    let mut neg = qty.clone();
    neg.insert("1000".into(), -1);
    assert!(service::save_count(&mut c, Fund::Qcs, "2026-12-05", &neg, "", 1).is_err());
    // Same day + fund replaces the earlier count.
    service::save_count(&mut c, Fund::Qcs, "2026-12-10", &qty, "Đếm lại", 3).unwrap();
    assert_eq!(db::all_counts(&c).unwrap().len(), 2);
}

#[test]
fn categories_default_and_validation() {
    let mut c = setup();
    assert_eq!(db::get_categories(&c).unwrap().len(), 11);
    assert!(db::save_categories(&mut c, &["  ".into()]).is_err());
    assert!(db::save_categories(&mut c, &["A".into(), "A ".into()]).is_err());
    let saved = db::save_categories(&mut c, &[" Mua ngoài ".into(), "Khác".into(), "".into()]).unwrap();
    assert_eq!(saved, vec!["Mua ngoài", "Khác"]);
    assert_eq!(db::get_categories(&c).unwrap(), saved);
}

/// A file exported by the HTML app (phienBan 1), with float-looking numbers and missing fields.
const LEGACY: &str = r#"{
  "phienBan": 1,
  "xuatLuc": "2026-12-01T03:00:00.000Z",
  "cauhinhQuy": { "qcs": { "ngay": "2026-11-01", "so": 2000000 }, "q5": { "ngay": "2026-11-01", "so": 5000000 } },
  "danhmuc": ["Mua ngoài / hàng hóa", "Đồ cúng", "Khác", "Khác", " "],
  "giaodich": [
    { "id": "aa1", "data": { "date": "2026-11-03", "type": "chi", "fund": "q5", "amount": 150000.0, "qty": 3, "dvt": "lon", "dongia": 50000,
      "noidung": "Bia", "danhmuc": "Mua ngoài / hàng hóa", "nguoigd": "Hùng", "ghichu": "", "hoso": true, "hosoDate": "2026-11-04",
      "cho": true, "createdAt": 1762140000000 } },
    { "id": "aa2", "data": { "date": "2026-11-05", "type": "chuyen", "from": "q5", "to": "qcs", "amount": 300000,
      "noidung": "Mượn quỹ", "nguoigd": "", "ghichu": "", "hoso": false, "createdAt": 1762300000000 } },
    { "id": "aa3", "data": { "date": "2026-10-20", "type": "thu", "fund": "qcs", "amount": 99, "noidung": "Cũ", "createdAt": 1 } },
    { "id": "skip-me" }
  ],
  "kiemquy": [
    { "id": "2026-11-05_qcs", "data": { "date": "2026-11-05", "fund": "qcs", "qty": { "500000": 4, "200000": 1 },
      "total": 2200000, "book": 2300000, "diff": -100000, "reason": "Thiếu", "savedAt": 1762300000000 } }
  ]
}"#;

#[test]
fn restore_legacy_html_backup_merges_by_id() {
    let mut c = setup();
    // Existing data that is not in the file must survive.
    let mine = service::save_tx(&mut c, &input(TxType::Thu, Some(Fund::Qcs), 1, 7), "2026-12-10", 1).unwrap();
    let p = backup::parse(LEGACY).unwrap();
    assert_eq!(p.version, 1);
    assert_eq!(p.txs.len(), 3);
    assert_eq!(p.categories.as_deref().unwrap(), ["Mua ngoài / hàng hóa", "Đồ cúng", "Khác"]);
    let pv = backup::preview(&c, &p).unwrap();
    assert_eq!((pv.tx_new, pv.tx_replace, pv.count_new), (3, 0, 1));
    backup::apply(&mut c, &p).unwrap();
    let txs = db::all_tx(&c).unwrap();
    assert_eq!(txs.len(), 4);
    assert!(txs.iter().any(|t| t.id == mine.id));
    let bia = txs.iter().find(|t| t.id == "aa1").unwrap();
    assert_eq!((bia.amount, bia.qty, bia.dongia, bia.hoso), (150_000, 3, Some(50_000), true));
    let cfg = db::get_config(&c).unwrap();
    assert_eq!(cfg.get(Fund::Qcs).unwrap().ngay, "2026-11-01");
    // 2 000 000 + 300 000 borrowed + 7 (mine, 2026-12-10); aa3 is before the start date.
    assert_eq!(calc::fund_balance(&txs, &cfg, Fund::Qcs), Some(2_300_007));
    assert_eq!(calc::fund_balance(&txs, &cfg, Fund::Q5), Some(4_550_000));
    // Restoring the same file again replaces, never duplicates.
    let pv2 = backup::preview(&c, &p).unwrap();
    assert_eq!((pv2.tx_new, pv2.tx_replace, pv2.count_replace), (0, 3, 1));
    backup::apply(&mut c, &p).unwrap();
    assert_eq!(db::all_tx(&c).unwrap().len(), 4);
}

#[test]
fn bad_backup_is_refused_before_writing() {
    let mut c = setup();
    assert!(backup::parse("not json").is_err());
    assert!(backup::parse(r#"{"phienBan":1}"#).is_err());
    assert!(backup::parse(r#"{"phienBan":99,"giaodich":[]}"#).unwrap_err().contains("mới hơn"));
    let fraction = LEGACY.replace("150000.0", "150000.5");
    let e = backup::parse(&fraction).unwrap_err();
    assert!(e.contains("aa1"), "{e}");
    let bad_type = LEGACY.replace(r#""type": "thu""#, r#""type": "vay""#);
    assert!(backup::parse(&bad_type).is_err());
    let dup = LEGACY.replace(r#""id": "aa2""#, r#""id": "aa1""#);
    assert!(backup::parse(&dup).is_err());
    let bad_qty = LEGACY.replace("\"qty\": 3", "\"qty\": 0");
    assert!(backup::parse(&bad_qty).unwrap_err().contains("số lượng phải từ 1"));
    let wrong_amount = LEGACY.replace("150000.0", "150001.0");
    assert!(backup::parse(&wrong_amount).unwrap_err().contains("không khớp đơn giá × số lượng"));
    let mut dup_count: serde_json::Value = serde_json::from_str(LEGACY).unwrap();
    let count = dup_count["kiemquy"][0].clone();
    dup_count["kiemquy"].as_array_mut().unwrap().push(count);
    let e = backup::parse(&dup_count.to_string()).unwrap_err();
    assert!(e.contains("Kiểm quỹ") && e.contains("trùng id"), "{e}");
    let wrong_count_id = LEGACY.replace("2026-11-05_qcs", "2026-11-06_qcs");
    assert!(backup::parse(&wrong_count_id).unwrap_err().contains("không khớp ngày và quỹ"));
    let mut bad_count_qty: serde_json::Value = serde_json::from_str(LEGACY).unwrap();
    bad_count_qty["kiemquy"][0]["data"]["qty"]["500000"] = serde_json::json!(-1);
    assert!(backup::parse(&bad_count_qty.to_string()).unwrap_err().contains("không được âm"));
    assert_eq!(db::all_tx(&c).unwrap().len(), 0);
    let _ = &mut c;
}

#[test]
fn snapshot_never_overwrites_an_existing_safety_copy() {
    let c = setup();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("existing.db");
    std::fs::write(&dest, b"keep this backup").unwrap();
    assert!(db::snapshot_new(&c, &dest).is_err());
    assert_eq!(std::fs::read(&dest).unwrap(), b"keep this backup");
}

#[test]
fn backup_round_trip_restores_identical_data() {
    let mut src = setup();
    let mut i = input(TxType::Chi, Some(Fund::Q5), 2, 15_000);
    i.hoso = true;
    let dir = tempfile::tempdir().unwrap();
    let pic = dir.path().join("hoa-don.png");
    std::fs::write(&pic, b"\x89PNG fake picture bytes").unwrap();
    i.images = vec![pic.to_string_lossy().into()];
    let t = service::save_tx(&mut src, &i, "2026-12-10", 5).unwrap();
    db::refund(&mut src, &t.id, "2026-12-12", "R", 6).unwrap();
    db::save_categories(&mut src, &["A".into(), "B".into()]).unwrap();
    db::save_muc(&mut src, &["Mua ngoài".into(), "Đồ cúng".into()]).unwrap();
    let mut qty = BTreeMap::new();
    qty.insert("200".to_string(), 3);
    service::save_count(&mut src, Fund::Q5, "2026-12-01", &qty, "lệch", 7).unwrap();
    let l = service::add_loan(&mut src, Fund::Q5, "cho", "Hân", 50_000, "2026-12-11", "", "2026-12-11", 8).unwrap();
    service::pay_back_loan(&mut src, &l.id, "2026-12-13", "2026-12-13", 9).unwrap();
    let text = backup::export_json(&src, "2026-12-20T00:00:00Z").unwrap();

    let mut dst = db::open_in_memory();
    let p = backup::parse(&text).unwrap();
    assert_eq!(p.version, backup::BACKUP_VERSION);
    backup::apply(&mut dst, &p).unwrap();
    assert_eq!(db::all_tx(&dst).unwrap(), db::all_tx(&src).unwrap());
    assert_eq!(db::get_config(&dst).unwrap(), db::get_config(&src).unwrap());
    assert_eq!(db::get_categories(&dst).unwrap(), vec!["A", "B"]);
    assert_eq!(db::get_muc(&dst).unwrap(), vec!["Mua ngoài", "Đồ cúng"]);
    assert_eq!(db::all_counts(&dst).unwrap(), db::all_counts(&src).unwrap());
    assert_eq!(db::all_loans(&dst).unwrap(), db::all_loans(&src).unwrap());
    let pics = db::images(&dst, Some(&t.id)).unwrap();
    assert_eq!(pics, db::images(&src, Some(&t.id)).unwrap());
    assert_eq!((pics.len(), pics[0].name.as_str(), pics[0].mime.as_str()), (1, "hoa-don.png", "image/png"));
}

#[test]
fn data_survives_reopen_and_schema_is_versioned() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("so-quy.db");
    {
        let mut c = db::open(&path).unwrap();
        service::save_tx(&mut c, &input(TxType::Thu, Some(Fund::Qcs), 1, 9), "2026-12-10", 1).unwrap();
    }
    let c = db::open(&path).unwrap();
    assert_eq!(db::all_tx(&c).unwrap().len(), 1);
    let v: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(v, db::latest_version());
    // A database from a newer app is refused, not modified.
    c.pragma_update(None, "user_version", 999).unwrap();
    drop(c);
    assert!(db::open(&path).is_err());
}

#[test]
fn fund_report_xlsx_has_running_balance_per_line() {
    use calamine::{open_workbook_auto, Data, Reader};
    let mut c = setup();
    let mut i = input(TxType::Thu, Some(Fund::Qcs), 1, 1_000);
    i.noidung = "Thu tạm ứng".into();
    service::save_tx(&mut c, &i, "2026-12-10", 1).unwrap();
    let mut o = input(TxType::Chi, Some(Fund::Qcs), 2, 300);
    o.date = "2026-12-11".into();
    o.noidung = "Mua đồ".into();
    service::save_tx(&mut c, &o, "2026-12-11", 2).unwrap();
    // Quỹ nóng lines stay out of the Quỹ cơ sở sheet.
    service::save_tx(&mut c, &input(TxType::Thu, Some(Fund::Q5), 1, 7), "2026-12-10", 3).unwrap();
    let path = std::env::temp_dir().join(format!("so-quy-report-{}.xlsx", std::process::id()));
    let p = path.to_str().unwrap();
    let n = excel::report(&db::all_tx(&c).unwrap(), &db::get_config(&c).unwrap(), Fund::Qcs, Some("2026-12"), p).unwrap();
    assert_eq!(n, 2);
    let mut wb = open_workbook_auto(p).unwrap();
    let r = wb.worksheet_range("Quỹ cơ sở").unwrap();
    let num = |row: u32, col: u32| match r.get_value((row, col)) {
        Some(Data::Float(x)) => *x as i64,
        Some(Data::Int(x)) => *x,
        _ => -1,
    };
    assert_eq!(r.get_value((0, 5)), Some(&Data::String("TỒN CUỐI".into())));
    assert_eq!((num(1, 2), num(1, 5)), (1_000_000, 1_000_000));
    assert_eq!(r.get_value((2, 1)), Some(&Data::String("Thu tạm ứng".into())));
    assert_eq!((num(2, 2), num(2, 3), num(2, 5)), (1_000_000, 1_000, 1_001_000));
    assert_eq!((num(3, 2), num(3, 4), num(3, 5)), (1_001_000, 600, 1_000_400));
    assert_eq!(r.height(), 4);
    std::fs::remove_file(&path).ok();
}

#[test]
fn excel_round_trip_restores_identical_data() {
    let mut src = setup();
    let mut i = input(TxType::Chi, Some(Fund::Q5), 2, 15_000);
    i.hoso = true;
    let t = service::save_tx(&mut src, &i, "2026-12-10", 5).unwrap();
    db::refund(&mut src, &t.id, "2026-12-12", "R", 6).unwrap();
    let mut tr = input(TxType::Chuyen, None, 1, 300_000);
    tr.from = Some(Fund::Qcs);
    tr.to = Some(Fund::Q5);
    service::save_tx(&mut src, &tr, "2026-12-11", 7).unwrap();
    db::save_categories(&mut src, &["A".into(), "Thưởng".into()]).unwrap();
    let mut qty = BTreeMap::new();
    qty.insert("200".to_string(), 3);
    service::save_count(&mut src, Fund::Q5, "2026-12-01", &qty, "lệch", 7).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("so-quy.xlsx");
    let path = path.to_str().unwrap();
    assert_eq!(excel::export(&src, path).unwrap(), 3);

    let mut dst = db::open_in_memory();
    let p = excel::parse(path, 99).unwrap();
    backup::apply(&mut dst, &p).unwrap();
    assert_eq!(db::all_tx(&dst).unwrap(), db::all_tx(&src).unwrap());
    assert_eq!(db::get_config(&dst).unwrap(), db::get_config(&src).unwrap());
    // Categories used by rows but missing from the list (incl. the giải chi THU) are added on import.
    assert_eq!(db::get_categories(&dst).unwrap(), vec!["A", "Thưởng", "Mua ngoài / hàng hóa", "Thu khác"]);
    assert_eq!(db::all_counts(&dst).unwrap(), db::all_counts(&src).unwrap());
}

#[test]
fn excel_rows_typed_by_hand_are_read_and_checked() {
    use rust_xlsxwriter::Workbook;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tay.xlsx");
    let write = |rows: &[[&str; 6]]| {
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet().set_name("Giao dịch").unwrap();
        for (c, h) in ["Ngày", "Loại", "Quỹ", "Đơn giá", "Số lượng", "Nội dung"].iter().enumerate() {
            ws.write_string(0, c as u16, *h).unwrap();
        }
        for (r, row) in rows.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                match v.parse::<f64>() {
                    Ok(n) => ws.write_number(r as u32 + 1, c as u16, n).unwrap(),
                    Err(_) => ws.write_string(r as u32 + 1, c as u16, *v).unwrap(),
                };
            }
        }
        wb.save(&path).unwrap();
    };
    // No "Mã", dd/mm/yyyy dates, fund and type by name, Thành tiền left out.
    write(&[["05/12/2026", "Chi", "Quỹ nóng", "12000", "3", "Nước"], ["6/12/2026", "thu", "qcs", "50000", "", "Bán ve chai"]]);
    let p = excel::parse(path.to_str().unwrap(), 1000).unwrap();
    assert_eq!(p.txs.len(), 2);
    assert!(p.categories.is_none() && p.cfg.is_none(), "missing sheets change nothing");
    let chi = &p.txs[0];
    assert_eq!((chi.date.as_str(), chi.kind, chi.fund, chi.amount, chi.qty), ("2026-12-05", TxType::Chi, Some(Fund::Q5), 36_000, 3));
    assert_ne!(p.txs[0].id, p.txs[1].id);
    assert_eq!(p.txs[1].date, "2026-12-06");

    // A bad row names its Excel row and nothing is accepted.
    write(&[["05/12/2026", "Chi", "Quỹ nóng", "12000", "1", "Nước"], ["31/02/2026", "Chi", "Quỹ nóng", "1000.5", "1", "Lỗi"]]);
    let e = excel::parse(path.to_str().unwrap(), 1000).unwrap_err();
    assert!(e.contains("dòng 3"), "{e}");
}

#[test]
fn giai_chi_groups_split_mua_ngoai_and_pay_back_with_one_thu() {
    let mut c = setup();
    let mut day = |date: &str, cat: &str, price: i64, now: i64| {
        let mut i = input(TxType::Chi, Some(Fund::Q5), 1, price);
        i.date = date.into();
        i.danhmuc = cat.into();
        service::save_tx(&mut c, &i, "2026-12-20", now).unwrap()
    };
    // Week of 14/12: two mua ngoài, one other. Week of 07/12: one mua ngoài.
    day("2026-12-15", "Mua ngoài / hàng hóa", 30_000, 1);
    day("2026-12-18", "Mua ngoài / hàng hóa", 20_000, 2);
    day("2026-12-16", "Ship / vận chuyển", 50_000, 3);
    day("2026-12-09", "Mua ngoài / hàng hóa", 10_000, 4);
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let groups = calc::refund_groups(&db::all_tx(&c).unwrap(), &db::get_muc(&c).unwrap(), today);
    let labels: Vec<(&str, i64)> = groups.iter().map(|g| (g.label.as_str(), g.total)).collect();
    assert_eq!(
        labels,
        vec![("Mua ngoài ngày 09/12", 10_000), ("Mua ngoài ngày 15/12 - 18/12", 50_000), ("Quỹ nóng ngày 16/12", 50_000)]
    );

    let g = &groups[1];
    let before = calc::fund_balance(&db::all_tx(&c).unwrap(), &db::get_config(&c).unwrap(), Fund::Q5);
    let thu = db::refund_many(&mut c, &g.ids, "Giải chi Mua ngoài ngày 15/12 - 18/12", "Hoàn 2 khoản chi", "2026-12-20", "G1", 9).unwrap();
    assert_eq!((thu.amount, thu.kind, thu.fund), (50_000, TxType::Thu, Some(Fund::Q5)));
    let txs = db::all_tx(&c).unwrap();
    for id in &g.ids {
        let chi = txs.iter().find(|t| &t.id == id).unwrap();
        assert_eq!((chi.da_ve.as_str(), chi.ve_ref.as_str()), ("2026-12-20", "G1"));
    }
    let after = calc::fund_balance(&txs, &db::get_config(&c).unwrap(), Fund::Q5);
    assert_eq!(after.unwrap() - before.unwrap(), 50_000);
    assert_eq!(calc::refund_groups(&txs, &db::get_muc(&c).unwrap(), today).len(), 2);
    // Paying the same group again writes nothing.
    assert!(db::refund_many(&mut c, &g.ids, "x", "x", "2026-12-20", "G2", 10).is_err());
    assert!(db::get_tx(&c, "G2").unwrap().is_none());
}

#[test]
fn added_weekly_fund_works_like_quy_nong_and_survives_a_backup() {
    let mut c = setup();
    let start = FundCfg { ngay: "2026-12-01".into(), so: 2_000_000 };
    assert!(service::add_fund(&mut c, "  ", false, &start, 1).is_err());
    let info = service::add_fund(&mut c, "Quỹ TACO", true, &start, 1).unwrap();
    assert!(service::add_fund(&mut c, "quỹ taco", false, &start, 2).is_err(), "names are unique");
    let f = Fund::parse(&info.code).unwrap();
    assert!(f.weekly());
    assert_eq!(db::list_funds(&c).unwrap().last().unwrap().name, "Quỹ TACO");

    let mut i = input(TxType::Chi, Some(f), 1, 300_000);
    i.danhmuc = "Mua ngoài / hàng hóa".into();
    service::save_tx(&mut c, &i, "2026-12-10", 1).unwrap();
    let mut j = input(TxType::Chi, Some(f), 1, 50_000);
    j.danhmuc = "Ship / vận chuyển".into();
    service::save_tx(&mut c, &j, "2026-12-10", 2).unwrap();
    let txs = db::all_tx(&c).unwrap();
    let cfg = db::get_config(&c).unwrap();
    assert!(txs.iter().all(|t| t.cho && calc::is_waiting(t)));
    assert_eq!(calc::fund_balance(&txs, &cfg, f), Some(1_650_000));
    assert_eq!(calc::build_weeks(&txs, &cfg, f).len(), 1);
    assert!(calc::build_weeks(&txs, &cfg, Fund::Q5).is_empty());
    let labels: Vec<String> = calc::refund_groups(&txs, &db::get_muc(&c).unwrap(), chrono::NaiveDate::from_ymd_opt(2026, 12, 12).unwrap())
        .into_iter()
        .map(|g| g.label)
        .collect();
    assert_eq!(labels, vec!["Mua ngoài ngày 10/12", "Quỹ TACO ngày 10/12"]);
    // Saving "Số dư đầu" needs every fund of this database, the added one too.
    let mut only_two = cfg.clone();
    only_two.0.remove(&info.code);
    assert!(service::save_config(&mut c, &only_two).is_err());

    // A JSON backup carries the fund to another machine.
    let json = backup::export_json(&c, "now").unwrap();
    let mut other = setup();
    let p = backup::parse(&json).unwrap();
    assert_eq!(backup::preview(&other, &p).unwrap().new_funds, vec!["Quỹ TACO".to_string()]);
    backup::apply(&mut other, &p).unwrap();
    assert_eq!(db::list_funds(&other).unwrap().len(), 3);
    let (t2, c2) = (db::all_tx(&other).unwrap(), db::get_config(&other).unwrap());
    assert_eq!(calc::fund_balance(&t2, &c2, f), Some(1_650_000));
}

#[test]
fn an_added_muc_gets_its_own_giai_chi_group() {
    let mut c = setup();
    assert_eq!(db::get_muc(&c).unwrap(), vec!["Mua ngoài".to_string()]);
    assert!(db::save_muc(&mut c, &["Mua ngoài".into(), " mua NGOÀI ".into()]).is_err());
    let muc = db::save_muc(&mut c, &["Mua ngoài".into(), "  Đồ cúng ".into(), "".into()]).unwrap();
    assert_eq!(muc, vec!["Mua ngoài".to_string(), "Đồ cúng".to_string()]);
    for (i, cat) in ["Mua ngoài / hàng hóa", "Đồ cúng", "Ship / vận chuyển"].iter().enumerate() {
        let mut x = input(TxType::Chi, Some(Fund::Q5), 1, 1_000 * (i as i64 + 1));
        x.danhmuc = cat.to_string();
        service::save_tx(&mut c, &x, "2026-12-10", i as i64).unwrap();
    }
    let txs = db::all_tx(&c).unwrap();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
    let g: Vec<(String, i64)> = calc::refund_groups(&txs, &muc, today).into_iter().map(|g| (g.name, g.total)).collect();
    assert_eq!(g, vec![("Mua ngoài".into(), 1_000), ("Đồ cúng".into(), 2_000), ("Quỹ nóng".into(), 3_000)]);
    let rows = calc::muc_rows(&txs, Fund::Q5, "Đồ cúng", &muc, today);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].t.amount, 2_000);
    assert_eq!(rows[0].week, "2026-12-07");
    // Week tick of one mục touches only that mục's chi of that week.
    let ids = calc::muc_week_ids(&txs, Fund::Q5, "Đồ cúng", &muc, "2026-12-07");
    assert_eq!(ids, vec![rows[0].t.id.clone()]);
    assert!(calc::muc_week_ids(&txs, Fund::Q5, "Đồ cúng", &muc, "2026-12-14").is_empty());
    db::set_hoso(&mut c, &ids, true, "2026-12-12").unwrap();
    let after = db::all_tx(&c).unwrap();
    assert_eq!(after.iter().filter(|t| t.hoso).map(|t| t.id.clone()).collect::<Vec<_>>(), ids);
}

#[test]
fn repay_loan_moves_money_back_and_never_more_than_owed() {
    let mut c = setup();
    assert!(service::repay_loan(&mut c, 1, "2026-12-22", 1).is_err(), "nothing borrowed yet");
    let mut ung = input(TxType::Chuyen, None, 1, 1_000_000);
    ung.from = Some(Fund::Qcs);
    ung.to = Some(Fund::Q5);
    service::save_tx(&mut c, &ung, "2026-12-22", 1).unwrap();
    assert_eq!(calc::net_loan(&db::all_tx(&c).unwrap()), -1_000_000, "Quỹ nóng owes Quỹ cơ sở");
    assert!(service::repay_loan(&mut c, 1_000_001, "2026-12-22", 1).is_err());
    assert!(service::repay_loan(&mut c, 0, "2026-12-22", 1).is_err());
    let part = service::repay_loan(&mut c, 400_000, "2026-12-22", 2).unwrap();
    assert_eq!((part.from, part.to, part.amount), (Some(Fund::Q5), Some(Fund::Qcs), 400_000));
    assert_eq!(calc::net_loan(&db::all_tx(&c).unwrap()), -600_000);
    let rest = service::repay_loan(&mut c, 600_000, "2026-12-22", 3).unwrap();
    assert_eq!(rest.noidung, "Trả hết quỹ mượn");
    assert_eq!(calc::net_loan(&db::all_tx(&c).unwrap()), 0);
}

#[test]
fn every_change_to_a_row_is_in_the_history_with_who_made_it() {
    let mut c = setup();
    assert!(db::list_users(&c).unwrap().is_empty());
    db::put_user(&c, "Đức", "1234", "salt", 1).unwrap();
    assert!(db::put_user(&c, "X", "12", "s", 1).is_err(), "password too short");
    assert_eq!(db::check_login(&c, " Đức ", "1234").unwrap().as_deref(), Some("Đức"));
    assert_eq!(db::check_login(&c, "Đức", "sai").unwrap(), None);
    db::set_session_user(&c, "Đức").unwrap();

    let t = service::save_tx(&mut c, &input(TxType::Chi, Some(Fund::Q5), 1, 10_000), "2026-12-10", 1).unwrap();
    let mut edit = input(TxType::Chi, Some(Fund::Q5), 1, 12_000);
    edit.id = Some(t.id.clone());
    service::save_tx(&mut c, &edit, "2026-12-10", 2).unwrap();
    // Saving the same row again changes nothing and logs nothing.
    service::save_tx(&mut c, &edit, "2026-12-10", 3).unwrap();
    db::delete_tx(&c, &t.id).unwrap();

    let h = db::list_history(&c, Some(&t.id), 50).unwrap();
    let acts: Vec<&str> = h.iter().rev().map(|r| r.action.as_str()).collect();
    assert_eq!(acts, vec!["them", "sua", "xoa"]);
    assert!(h.iter().all(|r| r.user == "Đức"));
    let sua = &h[1];
    assert!(sua.before.as_deref().unwrap().contains("10000") && sua.after.as_deref().unwrap().contains("12000"));
}

#[test]
fn a_loan_moves_money_out_and_back_on_the_day_ticked() {
    let mut c = setup();
    let l = service::add_loan(&mut c, Fund::Q5, "cho", " Hân ", 300_000, "2026-12-20", "ứng lương", "2026-12-20", 1).unwrap();
    assert_eq!((l.person.as_str(), l.amount, l.back_date.as_str()), ("Hân", 300_000, ""));
    let txs = db::all_tx(&c).unwrap();
    let t = txs.iter().find(|t| t.id == l.tx_id).unwrap();
    assert_eq!((t.kind, t.noidung.as_str(), t.danhmuc.as_str()), (TxType::Chi, "Cho Hân mượn", LOAN_CAT));
    assert!(!calc::is_waiting(t) && !calc::needs_hoso(t), "a loan is not giải chi and needs no hồ sơ");
    assert!(service::add_loan(&mut c, Fund::Q5, "cho", "", 1, "2026-12-20", "", "2026-12-20", 2).is_err());

    assert!(service::pay_back_loan(&mut c, &l.id, "2026-12-19", "2026-12-27", 3).is_err(), "not before the loan");
    let back = service::pay_back_loan(&mut c, &l.id, "2026-12-25", "2026-12-27", 4).unwrap();
    assert_eq!((back.kind, back.amount, back.date.as_str()), (TxType::Thu, 300_000, "2026-12-25"));
    assert!(service::pay_back_loan(&mut c, &l.id, "2026-12-26", "2026-12-27", 5).is_err(), "paid once only");
    let rows = calc::loan_rows(&db::all_loans(&c).unwrap(), &db::all_tx(&c).unwrap());
    assert_eq!(rows[0].back_date, "2026-12-25");

    service::undo_pay_back(&mut c, &l.id).unwrap();
    assert!(db::get_tx(&c, &back.id).unwrap().is_none());
    let rows = calc::loan_rows(&db::all_loans(&c).unwrap(), &db::all_tx(&c).unwrap());
    assert_eq!(rows[0].back_date, "");

    // A fund that borrows gets a thu, and pays it back with a chi. Deleting the loan's row removes the loan.
    let m = service::add_loan(&mut c, Fund::Qcs, "muon", "Anh Dũng", 1_000_000, "2026-12-21", "", "2026-12-21", 6).unwrap();
    let back = service::pay_back_loan(&mut c, &m.id, "2026-12-22", "2026-12-27", 7).unwrap();
    assert_eq!(back.kind, TxType::Chi);
    db::delete_tx(&c, &m.tx_id).unwrap();
    assert_eq!(db::all_loans(&c).unwrap().len(), 1);
}

#[test]
fn roles_decide_who_may_write_and_who_may_manage() {
    let c = setup();
    assert!(db::require(&c, db::Need::Admin).is_ok(), "no accounts: everything allowed");
    db::put_user(&c, "Đức", "1234", "s1", 1).unwrap();
    db::put_user(&c, "Lan", "1234", "s2", 2).unwrap();
    db::put_user(&c, "Kế toán", "1234", "s3", 3).unwrap();
    db::set_role(&c, "Kế toán", "xem").unwrap();
    let roles: Vec<String> = db::list_users(&c).unwrap().into_iter().map(|u| u.role).collect();
    assert_eq!(roles, vec!["admin", "nhanvien", "xem"], "the first account is admin");
    assert!(db::require(&c, db::Need::Read).is_err(), "nobody logged in");

    db::set_session_user(&c, "Lan").unwrap();
    assert!(db::require(&c, db::Need::Write).is_ok());
    assert!(db::require(&c, db::Need::Admin).is_err());
    db::set_session_user(&c, "Kế toán").unwrap();
    assert!(db::require(&c, db::Need::Read).is_ok());
    assert!(db::require(&c, db::Need::Write).is_err());

    assert!(db::set_role(&c, "Đức", "nhanvien").is_err(), "the last admin keeps the role");
    assert!(db::delete_user(&c, "Đức").is_err(), "the last admin is not deleted while others remain");
    db::set_role(&c, "Lan", "admin").unwrap();
    db::set_role(&c, "Đức", "nhanvien").unwrap();
    assert!(db::set_role(&c, "Lan", "boss").is_err());
    // A password change keeps the role.
    db::put_user(&c, "Lan", "5678", "s4", 4).unwrap();
    assert_eq!(db::check_login(&c, "Lan", "5678").unwrap().as_deref(), Some("Lan"));
    assert_eq!(db::list_users(&c).unwrap()[1].role, "admin");
}

#[test]
fn giai_chi_is_written_on_the_day_picked_and_never_before_the_chi() {
    let mut c = setup();
    let t = service::save_tx(&mut c, &input(TxType::Chi, Some(Fund::Q5), 1, 50_000), "2026-12-10", 1).unwrap();
    let ids = vec![t.id.clone()];
    assert!(db::refund_many(&mut c, &ids, "Giải chi", "", "2026-12-09", "G0", 2).is_err());
    let thu = db::refund_many(&mut c, &ids, "Giải chi", "", "2026-12-15", "G1", 2).unwrap();
    assert_eq!(thu.date, "2026-12-15");
    assert_eq!(db::get_tx(&c, &t.id).unwrap().unwrap().da_ve, "2026-12-15");
}
