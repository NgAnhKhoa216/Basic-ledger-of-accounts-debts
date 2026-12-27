use super::*;

pub fn tx(id: &str, date: &str, kind: TxType, fund: Option<Fund>, amount: i64, created: i64) -> Tx {
    Tx {
        id: id.into(),
        date: date.into(),
        kind,
        fund,
        from: None,
        to: None,
        amount,
        qty: 1,
        dvt: String::new(),
        dongia: Some(amount),
        noidung: format!("nd {id}"),
        danhmuc: String::new(),
        nguoigd: String::new(),
        ghichu: String::new(),
        hoso: false,
        hoso_date: String::new(),
        cho: false,
        da_ve: String::new(),
        ve_ref: String::new(),
        created_at: created,
    }
}

fn thu(id: &str, date: &str, f: Fund, a: i64) -> Tx {
    tx(id, date, TxType::Thu, Some(f), a, 0)
}
fn chi(id: &str, date: &str, f: Fund, a: i64) -> Tx {
    let mut t = tx(id, date, TxType::Chi, Some(f), a, 0);
    t.cho = f == Fund::Q5;
    t
}
fn chuyen(id: &str, date: &str, from: Fund, to: Fund, a: i64) -> Tx {
    let mut t = tx(id, date, TxType::Chuyen, None, a, 0);
    t.from = Some(from);
    t.to = Some(to);
    t
}
fn cfg(qcs: (&str, i64), q5: (&str, i64)) -> Config {
    let mut c = Config::default();
    c.set(Fund::Qcs, Some(FundCfg { ngay: qcs.0.into(), so: qcs.1 }));
    c.set(Fund::Q5, Some(FundCfg { ngay: q5.0.into(), so: q5.1 }));
    c
}
fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

#[test]
fn balance_per_fund() {
    let c = cfg(("2026-01-01", 1_000_000), ("2026-01-01", 5_000_000));
    let txs = vec![
        thu("a", "2026-01-02", Fund::Qcs, 200_000),
        chi("b", "2026-01-03", Fund::Qcs, 50_000),
        chi("c", "2026-01-03", Fund::Q5, 300_000),
    ];
    assert_eq!(fund_balance(&txs, &c, Fund::Qcs), Some(1_150_000));
    assert_eq!(fund_balance(&txs, &c, Fund::Q5), Some(4_700_000));
}

#[test]
fn no_config_means_no_balance() {
    let txs = vec![thu("a", "2026-01-02", Fund::Qcs, 1)];
    assert_eq!(fund_balance(&txs, &Config::default(), Fund::Qcs), None);
}

#[test]
fn rows_before_start_date_do_not_count() {
    let c = cfg(("2026-02-01", 100), ("2026-01-01", 0));
    let txs = vec![thu("old", "2026-01-31", Fund::Qcs, 999), thu("new", "2026-02-01", Fund::Qcs, 1)];
    assert_eq!(fund_balance(&txs, &c, Fund::Qcs), Some(101));
}

#[test]
fn transfer_keeps_total_of_both_funds() {
    let c = cfg(("2026-01-01", 1_000), ("2026-01-01", 2_000));
    let before = fund_balance(&[], &c, Fund::Qcs).unwrap() + fund_balance(&[], &c, Fund::Q5).unwrap();
    let txs = vec![chuyen("t", "2026-01-05", Fund::Qcs, Fund::Q5, 700)];
    let a = fund_balance(&txs, &c, Fund::Qcs).unwrap();
    let b = fund_balance(&txs, &c, Fund::Q5).unwrap();
    assert_eq!((a, b), (300, 2_700));
    assert_eq!(a + b, before);
}

#[test]
fn transfer_is_not_thu_or_chi_of_other_funds() {
    let t = chuyen("t", "2026-01-05", Fund::Q5, Fund::Qcs, 10);
    assert_eq!(effect(&t, Fund::Qcs), 10);
    assert_eq!(effect(&t, Fund::Q5), -10);
}

#[test]
fn net_loan_direction() {
    let txs = vec![
        chuyen("a", "2026-01-01", Fund::Q5, Fund::Qcs, 500),
        chuyen("b", "2026-01-02", Fund::Qcs, Fund::Q5, 200),
    ];
    // Positive: Quỹ cơ sở borrowed from Quỹ nóng.
    assert_eq!(net_loan(&txs), 300);
    assert_eq!(net_loan(&txs[1..]), -200);
}

#[test]
fn month_totals_count_in_and_out() {
    let txs = vec![
        thu("a", "2026-03-01", Fund::Qcs, 100),
        chi("b", "2026-03-31", Fund::Qcs, 40),
        chuyen("c", "2026-03-15", Fund::Qcs, Fund::Q5, 10),
        thu("d", "2026-04-01", Fund::Qcs, 1_000),
    ];
    assert_eq!(month_totals(&txs, Fund::Qcs, "2026-03"), InOut { thu: 100, chi: 50 });
    assert_eq!(month_totals(&txs, Fund::Q5, "2026-03"), InOut { thu: 10, chi: 0 });
}

#[test]
fn same_day_rows_follow_creation_order() {
    let c = cfg(("2026-01-01", 0), ("2026-01-01", 0));
    let mut a = thu("a", "2026-01-02", Fund::Q5, 100);
    a.created_at = 20;
    let mut b = chi("b", "2026-01-02", Fund::Q5, 30);
    b.created_at = 10;
    let weeks = build_weeks(&[a, b], &c, Fund::Q5);
    let bals: Vec<i64> = weeks[0].items.iter().map(|x| x.bal).collect();
    assert_eq!(weeks[0].items[0].t.id, "b");
    assert_eq!(bals, vec![-30, 70]);
}

#[test]
fn daily_report_balances() {
    let c = cfg(("2026-03-02", 1_000), ("2026-03-01", 0));
    let txs = vec![
        thu("a", "2026-03-02", Fund::Qcs, 100),
        chi("b", "2026-03-02", Fund::Qcs, 30),
        chi("c", "2026-03-05", Fund::Qcs, 70),
        thu("old", "2026-02-28", Fund::Qcs, 5_000),
    ];
    let days = month_days("2026-03");
    assert_eq!(days.len(), 31);
    let r = fund_month(&txs, &c, Fund::Qcs, &days);
    assert_eq!((r[1].start, r[1].thu, r[1].chi, r[1].end), (Some(1_000), 100, 30, Some(1_070)));
    assert_eq!(r[4].end, Some(1_000));
    assert_eq!(r[30].end, Some(1_000));
    // Day before the start date shows the opening balance, like the HTML.
    assert_eq!(r[0].end, Some(1_000));
    assert_eq!(month_days("2028-02").len(), 29);
    assert_eq!(r[1].items.iter().map(|x| x.e).collect::<Vec<_>>(), vec![100, -30]);
    // March 2026: Sun 1, then Mon 2 - Sun 8, …, Mon 30 - Tue 31.
    let w = by_period(r.clone(), false);
    assert_eq!(w.len(), 6);
    assert_eq!((w[1].date.as_str(), w[1].to.as_str()), ("2026-03-02", "2026-03-08"));
    assert_eq!((w[1].start, w[1].thu, w[1].chi, w[1].end, w[1].items.len()), (Some(1_000), 100, 100, Some(1_000), 3));
    assert_eq!(w[5].to, "2026-03-31");
    let m = by_period(r, true);
    assert_eq!((m.len(), m[0].to.as_str(), m[0].thu, m[0].chi, m[0].end), (1, "2026-03-31", 100, 100, Some(1_000)));
    let y = year_days("2026-03");
    assert_eq!((y.len(), y[0].as_str(), y[364].as_str()), (365, "2026-01-01", "2026-12-31"));
}

#[test]
fn weeks_start_on_monday() {
    assert_eq!(week_key("2026-12-20"), "2026-12-14"); // Sunday
    assert_eq!(week_key("2026-12-14"), "2026-12-14"); // Monday
    assert_eq!(week_key("2027-01-01"), "2026-12-28"); // across the year
    assert_eq!(short_range("2026-12-01", "2026-12-04"), "01/12 - 04/12");
    assert_eq!(short_range("2026-11-30", "2026-12-04"), "30/11 - 04/12");
    assert_eq!(short_range("2026-12-20", "2026-12-20"), "20/12");
}

#[test]
fn weekly_totals_and_end_balance() {
    let c = cfg(("2026-01-01", 0), ("2026-12-01", 5_000_000));
    let mut m = chi("m", "2026-12-08", Fund::Q5, 200_000);
    m.danhmuc = "Mua ngoài / hàng hóa".into();
    m.hoso = true;
    let mut s = chi("s", "2026-12-09", Fund::Q5, 100_000);
    s.danhmuc = "Ship / vận chuyển".into();
    let txs = vec![
        chi("x", "2026-12-01", Fund::Q5, 1_000_000),
        thu("y", "2026-12-03", Fund::Q5, 1_000_000),
        m,
        s,
        chuyen("t", "2026-12-10", Fund::Q5, Fund::Qcs, 50_000),
    ];
    let w = build_weeks(&txs, &c, Fund::Q5);
    assert_eq!(w.len(), 2);
    let cur = &w[0];
    assert_eq!(cur.key, "2026-12-07");
    assert_eq!(cur.end_date, "2026-12-13");
    assert_eq!((cur.thu, cur.chi, cur.end), (0, 350_000, 4_650_000));
    assert_eq!((cur.outs, cur.done, cur.unpaid), (3, 1, 150_000));
    assert_eq!(cur.chi_pct, Some(8)); // 350000 / 4650000 = 7.5% → 8
    let cats: Vec<&str> = cur.cats.iter().map(|g| g.cat.as_str()).collect();
    assert_eq!(cats, vec!["Mua ngoài", "Ship / vận chuyển", "Quỹ nóng"]);
    assert!(!cur.is_done);
    assert_eq!(w[1].end, 5_000_000);
    // A week with money out all done is "done"; a week with only money in is not.
    assert!(!build_weeks(&[thu("y", "2026-12-03", Fund::Q5, 1)], &c, Fund::Q5)[0].is_done);
}

#[test]
fn hoso_scope_by_week_and_category() {
    let c = cfg(("2026-01-01", 0), ("2026-12-01", 0));
    let mut m = chi("m", "2026-12-08", Fund::Q5, 2);
    m.danhmuc = "Mua ngoài / hàng hóa".into();
    let txs = vec![m, chi("k", "2026-12-08", Fund::Q5, 3), thu("in", "2026-12-08", Fund::Q5, 9)];
    let mut all = hoso_scope(&txs, &c, Fund::Q5, "2026-12-07", None);
    all.sort();
    assert_eq!(all, vec!["k", "m"]);
    assert_eq!(hoso_scope(&txs, &c, Fund::Q5, "2026-12-07", Some("Mua ngoài")), vec!["m"]);
}

#[test]
fn quantity_times_price() {
    let c = cfg(("2026-01-01", 0), ("2026-12-01", 0));
    let mut m = chi("m", "2026-12-08", Fund::Q5, 36_000);
    m.qty = 3;
    m.dongia = Some(12_000);
    m.danhmuc = "Mua ngoài / hàng hóa".into();
    let mut legacy = chi("l", "2026-12-09", Fund::Q5, 50_000);
    legacy.danhmuc = "Mua ngoài".into();
    legacy.dongia = None;
    let _ = c;
    let muc = vec!["Mua ngoài".to_string()];
    assert_eq!(group_name(&m, &muc), "Mua ngoài");
    assert_eq!(group_name(&legacy, &muc), "Mua ngoài");
    assert_eq!(unit_price(&m), 12_000);
    assert_eq!(unit_price(&legacy), 50_000);
    // Quỹ cơ sở purchases are not "mua ngoài".
    let mut q = m.clone();
    q.fund = Some(Fund::Qcs);
    assert!(!is_mua_ngoai(&q));
    assert_eq!(group_name(&q, &muc), "Quỹ cơ sở");
    // An added mục takes its own category; anything else stays with the fund.
    let mut cung = chi("c", "2026-12-09", Fund::Q5, 9);
    cung.danhmuc = "Đồ cúng".into();
    assert_eq!(group_name(&cung, &muc), "Quỹ nóng");
    assert_eq!(group_name(&cung, &["Mua ngoài".into(), "đồ CÚNG".into()]), "đồ CÚNG");
}

#[test]
fn waiting_rules() {
    let q5 = chi("a", "2026-01-01", Fund::Q5, 1);
    let mut qcs = chi("b", "2026-01-01", Fund::Qcs, 1);
    assert!(is_waiting(&q5));
    assert!(!is_waiting(&qcs));
    qcs.cho = true;
    assert!(is_waiting(&qcs));
    let mut paid = q5.clone();
    paid.da_ve = "2026-01-05".into();
    assert!(!is_waiting(&paid));
    assert_eq!(pending_refund_total(&[q5, qcs, paid], None), 2);
}

#[test]
fn reminders_use_3_and_7_day_thresholds() {
    let today = d("2026-12-20");
    let a = chi("a", "2026-12-17", Fund::Q5, 1); // 3 days, no hồ sơ → remind
    let b = chi("b", "2026-12-18", Fund::Q5, 1); // 2 days → not yet
    let g = chi("g", "2026-12-10", Fund::Qcs, 1); // Quỹ cơ sở needs no hồ sơ → never reminded
    let mut c = chi("c", "2026-12-01", Fund::Q5, 1);
    c.hoso = true;
    c.hoso_date = "2026-12-13".into(); // 7 days waiting since hồ sơ → remind
    let mut e = chi("e", "2026-12-01", Fund::Q5, 1);
    e.hoso = true;
    e.hoso_date = "2026-12-14".into(); // 6 days → not yet
    let mut f = chi("f", "2026-12-01", Fund::Qcs, 1);
    f.hoso = true; // Quỹ cơ sở, not waiting → never "chưa chi"
    assert!(stepper(&g, today).is_empty());
    let r = overdue_items(&[a, b, c, e, f, g], today);
    let got: Vec<(&str, &str, i64)> = r.iter().map(|x| (x.t.id.as_str(), x.kind, x.days)).collect();
    assert_eq!(got, vec![("c", "chi", 7), ("a", "hoso", 3)]);
}

#[test]
fn count_uses_balance_at_chosen_date() {
    let c = cfg(("2026-12-01", 1_000_000), ("2026-12-01", 0));
    let txs = vec![thu("a", "2026-12-05", Fund::Qcs, 500_000), chi("b", "2026-12-10", Fund::Qcs, 200_000)];
    let mut qty = std::collections::BTreeMap::new();
    qty.insert("500000".to_string(), 3);
    let past = count_result(&txs, &c, Fund::Qcs, "2026-12-05", &qty);
    assert_eq!((past.total, past.book, past.diff), (1_500_000, Some(1_500_000), Some(0)));
    let now = count_result(&txs, &c, Fund::Qcs, "2026-12-20", &qty);
    assert_eq!((now.book, now.diff), (Some(1_300_000), Some(200_000)));
    assert_eq!(count_result(&txs, &c, Fund::Qcs, "2026-11-30", &qty).book, None);
}

#[test]
fn count_total_all_denominations() {
    let mut qty = std::collections::BTreeMap::new();
    for dn in DENOMS {
        qty.insert(dn.to_string(), 1);
    }
    qty.insert("12345".into(), 99); // not a denomination: ignored
    assert_eq!(count_total(&qty), 888_700);
}

#[test]
fn ledger_filters_and_stats() {
    let c = cfg(("2026-01-01", 100), ("2026-01-01", 0));
    let mut a = thu("a", "2026-02-02", Fund::Qcs, 10);
    a.nguoigd = "Nguyễn Văn Á".into();
    let txs = vec![a, chi("b", "2026-03-01", Fund::Qcs, 5), chuyen("c", "2026-03-02", Fund::Qcs, Fund::Q5, 1)];
    let l = ledger(&txs, &c, Fund::Qcs, "2026-03", "", d("2026-12-20"));
    assert_eq!((l.thu, l.chi, l.balance), (0, 6, Some(104)));
    assert_eq!(l.rows[0].t.id, "c");
    assert_eq!(l.rows[0].sub, "Chuyển sang Quỹ nóng");
    let s = ledger(&txs, &c, Fund::Qcs, "", "NGUYỄN", d("2026-12-20"));
    assert_eq!(s.rows.len(), 1);
    assert_eq!(s.rows[0].t.id, "a");
}

#[test]
fn stepper_marks_late_paperwork() {
    let t = chi("a", "2026-12-10", Fund::Q5, 1);
    let s = stepper(&t, d("2026-12-20"));
    assert_eq!(s[1].sub, "10 ngày chưa làm");
    assert!(s[1].bad);
    assert_eq!(s[2].sub, "Chờ làm hồ sơ");
}
