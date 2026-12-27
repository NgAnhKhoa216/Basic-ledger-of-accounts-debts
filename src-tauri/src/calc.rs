//! Business rules, ported one-to-one from `reference/So-quy-co-so.html`.
//! Every function here is pure: it reads a list of transactions and the config, and never touches the database.
//! Where the desktop app deliberately differs from the HTML, the comment says so and docs/PROJECT_STATUS.md explains why.

use crate::model::*;
use chrono::{Datelike, Duration, NaiveDate};
use serde::Serialize;

pub const REMIND_HOSO_DAYS: i64 = 3;
pub const REMIND_CHI_DAYS: i64 = 7;

fn parse(iso: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()
}

fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn month_of(iso: &str) -> &str {
    iso.get(..7).unwrap_or("")
}

/// Effect of one transaction on one fund's balance.
pub fn effect(t: &Tx, f: Fund) -> i64 {
    match t.kind {
        TxType::Thu if t.fund == Some(f) => t.amount,
        TxType::Chi if t.fund == Some(f) => -t.amount,
        TxType::Chuyen if t.to == Some(f) => t.amount,
        TxType::Chuyen if t.from == Some(f) => -t.amount,
        _ => 0,
    }
}

/// Date, then creation time. The id breaks exact ties so the order never depends on load order.
pub fn sort_asc(list: &mut [&Tx]) {
    list.sort_by(|x, y| {
        x.date
            .cmp(&y.date)
            .then(x.created_at.cmp(&y.created_at))
            .then(x.id.cmp(&y.id))
    });
}

pub fn sorted(txs: &[Tx]) -> Vec<&Tx> {
    let mut v: Vec<&Tx> = txs.iter().collect();
    sort_asc(&mut v);
    v
}

/// Transactions that count for a fund: on/after its start date and touching the fund. Sorted.
pub fn fund_rows<'a>(txs: &'a [Tx], cfg: &Config, f: Fund) -> Vec<&'a Tx> {
    let Some(c) = cfg.get(f) else { return vec![] };
    let mut v: Vec<&Tx> = txs
        .iter()
        .filter(|t| t.date.as_str() >= c.ngay.as_str() && effect(t, f) != 0)
        .collect();
    sort_asc(&mut v);
    v
}

pub fn fund_balance(txs: &[Tx], cfg: &Config, f: Fund) -> Option<i64> {
    let c = cfg.get(f)?;
    Some(c.so + fund_rows(txs, cfg, f).iter().map(|t| effect(t, f)).sum::<i64>())
}

/// Balance at the end of `date` (every row dated on or before it).
/// Used by kiểm quỹ. The HTML compared against today's balance whatever the chosen date; see PROJECT_STATUS.md.
/// `None` if the fund has no opening balance or `date` is before its start date.
pub fn balance_at_end_of(txs: &[Tx], cfg: &Config, f: Fund, date: &str) -> Option<i64> {
    let c = cfg.get(f)?;
    if date < c.ngay.as_str() {
        return None;
    }
    Some(
        c.so + fund_rows(txs, cfg, f)
            .iter()
            .filter(|t| t.date.as_str() <= date)
            .map(|t| effect(t, f))
            .sum::<i64>(),
    )
}

/// Balance at the start of `date` (after every earlier day). Same as the HTML's balanceBefore.
pub fn balance_before(txs: &[Tx], cfg: &Config, f: Fund, date: &str) -> Option<i64> {
    let c = cfg.get(f)?;
    Some(
        c.so + fund_rows(txs, cfg, f)
            .iter()
            .filter(|t| t.date.as_str() < date)
            .map(|t| effect(t, f))
            .sum::<i64>(),
    )
}

/// Net amount one fund owes the other: positive means Quỹ cơ sở borrowed from Quỹ nóng.
/// Counts every transfer ever made, not only those after the start dates (as in the HTML).
pub fn net_loan(txs: &[Tx]) -> i64 {
    txs.iter()
        .filter(|t| t.kind == TxType::Chuyen)
        .map(|t| match (t.from, t.to) {
            (Some(Fund::Q5), Some(Fund::Qcs)) => t.amount,
            (Some(Fund::Qcs), Some(Fund::Q5)) => -t.amount,
            _ => 0,
        })
        .sum()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct InOut {
    pub thu: i64,
    pub chi: i64,
}

/// Thu/chi of a fund in a month. Like the HTML, this does not apply the start date.
pub fn month_totals(txs: &[Tx], f: Fund, month: &str) -> InOut {
    let mut r = InOut::default();
    for t in txs.iter().filter(|t| month_of(&t.date) == month) {
        let e = effect(t, f);
        if e > 0 {
            r.thu += e
        } else {
            r.chi -= e
        }
    }
    r
}

/// Hồ sơ chứng từ only matters for spending the company pays back: every Quỹ nóng chi, and an old
/// Quỹ cơ sở chi that was marked "chờ giải chi". A normal Quỹ cơ sở chi goes straight into the book.
pub fn needs_hoso(t: &Tx) -> bool {
    t.kind == TxType::Chi && t.danhmuc != LOAN_CAT && (t.fund.is_some_and(Fund::weekly) || t.cho || !t.da_ve.is_empty())
}

/// Chi rows of this fund that still need hồ sơ.
pub fn pending_count(txs: &[Tx], f: Fund) -> usize {
    txs.iter().filter(|t| needs_hoso(t) && !t.hoso && t.fund == Some(f)).count()
}

/// A chi waits for giải chi until the money comes back. Every Quỹ nóng chi waits; a Quỹ cơ sở chi waits only if ticked.
pub fn is_waiting(t: &Tx) -> bool {
    t.kind == TxType::Chi && t.danhmuc != LOAN_CAT && t.da_ve.is_empty() && (t.cho || t.fund.is_some_and(Fund::weekly))
}

pub fn pending_refunds(txs: &[Tx]) -> Vec<&Tx> {
    let mut v: Vec<&Tx> = txs.iter().filter(|t| is_waiting(t)).collect();
    sort_asc(&mut v);
    v
}

pub fn pending_refund_total(txs: &[Tx], f: Option<Fund>) -> i64 {
    pending_refunds(txs)
        .iter()
        .filter(|t| f.is_none() || t.fund == f)
        .map(|t| t.amount)
        .sum()
}

pub fn days_since(date: &str, today: NaiveDate) -> i64 {
    match parse(date) {
        Some(d) => (today - d).num_days(),
        None => 0,
    }
}

// ---------- nhắc nhở ----------

#[derive(Debug, Clone, Serialize)]
pub struct Reminder {
    pub t: Tx,
    /// "hoso": chưa làm chứng từ; "chi": công ty chưa chi.
    pub kind: &'static str,
    pub days: i64,
}

pub fn overdue_items(txs: &[Tx], today: NaiveDate) -> Vec<Reminder> {
    let mut list = vec![];
    for t in sorted(txs).into_iter().filter(|t| needs_hoso(t)) {
        if !t.hoso {
            let d = days_since(&t.date, today);
            if d >= REMIND_HOSO_DAYS {
                list.push(Reminder { t: t.clone(), kind: "hoso", days: d });
            }
        } else if is_waiting(t) {
            let from = if t.hoso_date.is_empty() { &t.date } else { &t.hoso_date };
            let d = days_since(from, today);
            if d >= REMIND_CHI_DAYS {
                list.push(Reminder { t: t.clone(), kind: "chi", days: d });
            }
        }
    }
    // Stable sort: equal days keep date order.
    list.sort_by_key(|r| std::cmp::Reverse(r.days));
    list
}

/// The three milestones shown under a chi: phát sinh → làm chứng từ → công ty chi.
#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub label: &'static str,
    pub sub: String,
    pub on: bool,
    pub bad: bool,
}

pub fn dmy(iso: &str) -> String {
    let p: Vec<&str> = iso.split('-').collect();
    if p.len() == 3 {
        format!("{}/{}/{}", p[2], p[1], p[0])
    } else {
        iso.to_string()
    }
}

pub fn stepper(t: &Tx, today: NaiveDate) -> Vec<Step> {
    if !needs_hoso(t) {
        return vec![];
    }
    // A row dated in the future has waited 0 days, not a negative number.
    let age = days_since(&t.date, today).max(0);
    let hoso_sub = if t.hoso {
        if t.hoso_date.is_empty() { "Đã làm".to_string() } else { dmy(&t.hoso_date) }
    } else {
        format!("{age} ngày chưa làm")
    };
    let hoso_bad = !t.hoso && age >= REMIND_HOSO_DAYS;
    let (chi_sub, chi_bad) = if !t.da_ve.is_empty() {
        (dmy(&t.da_ve), false)
    } else if !is_waiting(t) {
        ("—".to_string(), false)
    } else if !t.hoso {
        ("Chờ làm hồ sơ".to_string(), false)
    } else {
        let from = if t.hoso_date.is_empty() { &t.date } else { &t.hoso_date };
        let d = days_since(from, today);
        (format!("Chờ chi {d} ngày"), d >= REMIND_CHI_DAYS)
    };
    vec![
        Step { label: "Phát sinh", sub: dmy(&t.date), on: true, bad: false },
        Step { label: "Làm chứng từ", sub: hoso_sub, on: t.hoso, bad: hoso_bad },
        Step { label: "Công ty chi", sub: chi_sub, on: !t.da_ve.is_empty(), bad: chi_bad },
    ]
}

// ---------- tuần (Quỹ nóng) ----------

/// Monday of the week that holds this date.
pub fn week_key(date: &str) -> String {
    match parse(date) {
        Some(d) => iso(d - Duration::days(d.weekday().num_days_from_monday() as i64)),
        None => date.to_string(),
    }
}

pub fn add_days(date: &str, n: i64) -> String {
    parse(date).map(|d| iso(d + Duration::days(n))).unwrap_or_default()
}

/// "01/12 - 04/12" style range ("04/12" when both ends are the same day), as in the giải chi labels.
pub fn short_range(a: &str, b: &str) -> String {
    if a == b { dd_mm(a) } else { format!("{} - {}", dd_mm(a), dd_mm(b)) }
}

pub fn is_mua_ngoai(t: &Tx) -> bool {
    t.kind == TxType::Chi && t.fund.is_some_and(Fund::weekly) && t.danhmuc.starts_with("Mua ngoài")
}

pub fn unit_price(t: &Tx) -> i64 {
    t.dongia.unwrap_or(t.amount)
}

/// Category a Quỹ nóng line is grouped under.
pub fn cat_of(t: &Tx) -> String {
    if is_mua_ngoai(t) {
        "Mua ngoài".into()
    } else if t.kind == TxType::Chuyen {
        "Quỹ nóng".into()
    } else if t.danhmuc.is_empty() {
        "Khác".into()
    } else {
        t.danhmuc.clone()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WeekItem {
    pub t: Tx,
    /// Effect on Quỹ nóng.
    pub e: i64,
    /// Running balance after this line.
    pub bal: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatGroup {
    pub cat: String,
    pub items: Vec<WeekItem>,
    pub sum: i64,
    pub done: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Week {
    /// Monday, YYYY-MM-DD.
    pub key: String,
    /// Sunday that closes the week.
    pub end_date: String,
    pub items: Vec<WeekItem>,
    pub thu: i64,
    pub chi: i64,
    /// Balance after the week's last line.
    pub end: i64,
    pub first: String,
    pub last: String,
    pub range: String,
    /// Number of money-out lines (chi and transfers out).
    pub outs: usize,
    pub done: usize,
    /// Money out without hồ sơ.
    pub unpaid: i64,
    /// Chi / tồn quỹ in %, None when the end balance is not positive.
    pub chi_pct: Option<i64>,
    /// Week has money out and all of it has hồ sơ.
    pub is_done: bool,
    /// Money-out lines grouped by category, in order of first appearance.
    pub cats: Vec<CatGroup>,
}

/// Quỹ nóng rows grouped by week, newest week first, with the running balance.
pub fn build_weeks(txs: &[Tx], cfg: &Config, f: Fund) -> Vec<Week> {
    let rows = fund_rows(txs, cfg, f);
    let mut bal = cfg.get(f).map(|c| c.so).unwrap_or(0);
    let mut weeks: Vec<Week> = vec![];
    for t in rows {
        let k = week_key(&t.date);
        let e = effect(t, f);
        bal += e;
        let w = match weeks.iter().position(|w| w.key == k) {
            Some(i) => &mut weeks[i],
            None => {
                weeks.push(Week {
                    end_date: add_days(&k, 6),
                    key: k,
                    items: vec![],
                    thu: 0,
                    chi: 0,
                    end: 0,
                    first: String::new(),
                    last: String::new(),
                    range: String::new(),
                    outs: 0,
                    done: 0,
                    unpaid: 0,
                    chi_pct: None,
                    is_done: false,
                    cats: vec![],
                });
                weeks.last_mut().unwrap()
            }
        };
        w.end = bal;
        if e > 0 {
            w.thu += e
        } else {
            w.chi -= e
        }
        w.items.push(WeekItem { t: t.clone(), e, bal });
    }
    for w in weeks.iter_mut() {
        w.first = w.items[0].t.date.clone();
        w.last = w.items[w.items.len() - 1].t.date.clone();
        w.range = short_range(&w.first, &w.last);
        let outs: Vec<&WeekItem> = w.items.iter().filter(|x| x.e < 0).collect();
        w.outs = outs.len();
        w.done = outs.iter().filter(|x| x.t.hoso).count();
        w.unpaid = outs.iter().filter(|x| !x.t.hoso).map(|x| -x.e).sum();
        w.chi_pct = if w.end > 0 { Some(round_div(w.chi * 100, w.end)) } else { None };
        w.is_done = w.outs > 0 && w.done == w.outs;
        let mut cats: Vec<CatGroup> = vec![];
        for x in outs {
            let c = cat_of(&x.t);
            let g = match cats.iter().position(|g| g.cat == c) {
                Some(i) => &mut cats[i],
                None => {
                    cats.push(CatGroup { cat: c, items: vec![], sum: 0, done: 0 });
                    cats.last_mut().unwrap()
                }
            };
            g.sum -= x.e;
            if x.t.hoso {
                g.done += 1
            }
            g.items.push(x.clone());
        }
        w.cats = cats;
    }
    weeks.sort_by(|a, b| b.key.cmp(&a.key));
    weeks
}

/// Integer division rounded half up for non-negative results, like Math.round.
fn round_div(a: i64, b: i64) -> i64 {
    ((a as i128 * 2 + b as i128).div_euclid(b as i128 * 2)) as i64
}

/// Ids of the money-out lines a "Đã làm hồ sơ" tick applies to: a whole week, or one category in it.
pub fn hoso_scope(txs: &[Tx], cfg: &Config, f: Fund, week: &str, cat: Option<&str>) -> Vec<String> {
    build_weeks(txs, cfg, f)
        .into_iter()
        .filter(|w| w.key == week)
        .flat_map(|w| w.items)
        .filter(|x| x.e < 0 && cat.is_none_or(|c| cat_of(&x.t) == c))
        .map(|x| x.t.id)
        .collect()
}

// ---------- báo cáo tháng ----------

pub fn month_days(month: &str) -> Vec<String> {
    let Some(first) = parse(&format!("{month}-01")) else { return vec![] };
    let mut out = vec![];
    let mut d = first;
    while d.month() == first.month() {
        out.push(iso(d));
        d += Duration::days(1);
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct DayItem {
    pub t: Tx,
    /// Signed effect on the fund: + money in, - money out.
    pub e: i64,
}

/// One day (or, by_week, one week) of a fund: balances, totals and the lines with their nội dung.
#[derive(Debug, Clone, Serialize)]
pub struct DayRow {
    pub date: String,
    /// Last day of the period (same as date for a day).
    pub to: String,
    pub start: Option<i64>,
    pub thu: i64,
    pub chi: i64,
    pub end: Option<i64>,
    pub items: Vec<DayItem>,
}

pub fn fund_month(txs: &[Tx], cfg: &Config, f: Fund, days: &[String]) -> Vec<DayRow> {
    let rows = fund_rows(txs, cfg, f);
    let opening = cfg.get(f).map(|c| c.so);
    days.iter()
        .map(|d| {
            let start = opening.map(|so| {
                so + rows.iter().filter(|t| t.date.as_str() < d.as_str()).map(|t| effect(t, f)).sum::<i64>()
            });
            let mut fl = InOut::default();
            let mut items = vec![];
            for t in rows.iter().filter(|t| t.date == *d) {
                let e = effect(t, f);
                if e > 0 {
                    fl.thu += e
                } else {
                    fl.chi -= e
                }
                items.push(DayItem { t: (*t).clone(), e });
            }
            DayRow { date: d.clone(), to: d.clone(), start, thu: fl.thu, chi: fl.chi, end: start.map(|s| s + fl.thu - fl.chi), items }
        })
        .collect()
}

/// Fold day rows into Monday-to-Sunday weeks (cut at the month's edges), or into calendar months.
pub fn by_period(days: Vec<DayRow>, month: bool) -> Vec<DayRow> {
    let key = |d: &str| if month { month_of(d).to_string() } else { week_key(d) };
    let mut out: Vec<DayRow> = vec![];
    for d in days {
        match out.last_mut() {
            Some(w) if key(&w.date) == key(&d.date) => {
                w.to = d.to;
                w.thu += d.thu;
                w.chi += d.chi;
                w.end = d.end;
                w.items.extend(d.items);
            }
            _ => out.push(d),
        }
    }
    out
}

/// Every day of the year that `month` (YYYY-MM) is in, for the "theo tháng" view.
pub fn year_days(month: &str) -> Vec<String> {
    let y = month.get(..4).unwrap_or("");
    (1..=12).flat_map(|m| month_days(&format!("{y}-{m:02}"))).collect()
}

// ---------- sổ quỹ ----------

#[derive(Debug, Clone, Serialize)]
pub struct LedgerRow {
    pub t: Tx,
    pub e: i64,
    /// Counterparty text: category, or "Chuyển sang …"/"Nhận từ …".
    pub sub: String,
    pub steps: Vec<Step>,
    pub waiting: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ledger {
    pub has_cfg: bool,
    pub opening: i64,
    pub thu: i64,
    pub chi: i64,
    pub balance: Option<i64>,
    /// Newest first, after the month and search filters.
    pub rows: Vec<LedgerRow>,
}

pub fn describe_counterparty(t: &Tx, f: Fund) -> String {
    if t.kind != TxType::Chuyen {
        return t.danhmuc.clone();
    }
    if t.from == Some(f) {
        format!("Chuyển sang {}", t.to.map(Fund::name).unwrap_or(""))
    } else {
        format!("Nhận từ {}", t.from.map(Fund::name).unwrap_or(""))
    }
}

/// Lowercase for search. Vietnamese letters lowercase correctly with Rust's Unicode tables.
fn lower(s: &str) -> String {
    s.to_lowercase()
}

pub fn ledger(txs: &[Tx], cfg: &Config, f: Fund, month: &str, q: &str, today: NaiveDate) -> Ledger {
    let q = lower(q.trim());
    let items: Vec<(&Tx, i64, String)> = fund_rows(txs, cfg, f)
        .into_iter()
        .rev()
        .map(|t| (t, effect(t, f), describe_counterparty(t, f)))
        .collect();
    let in_month = |t: &Tx| month.is_empty() || month_of(&t.date) == month;
    let mut thu = 0;
    let mut chi = 0;
    for (t, e, _) in &items {
        if in_month(t) {
            if *e > 0 {
                thu += e
            } else {
                chi -= e
            }
        }
    }
    let rows = items
        .iter()
        .filter(|(t, _, sub)| {
            in_month(t)
                && (q.is_empty() || {
                    let hay = lower(&[t.noidung.as_str(), t.nguoigd.as_str(), t.ghichu.as_str(), t.danhmuc.as_str(), sub.as_str()].join(" "));
                    hay.contains(&q)
                })
        })
        .map(|(t, e, sub)| LedgerRow {
            t: (*t).clone(),
            e: *e,
            sub: sub.clone(),
            steps: stepper(t, today),
            waiting: is_waiting(t),
        })
        .collect();
    Ledger {
        has_cfg: cfg.get(f).is_some(),
        opening: cfg.get(f).map(|c| c.so).unwrap_or(0),
        thu,
        chi,
        balance: fund_balance(txs, cfg, f),
        rows,
    }
}

// ---------- tổng quan ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundSummary {
    pub fund: Fund,
    pub cfg: Option<FundCfg>,
    pub balance: Option<i64>,
    pub month: InOut,
    pub pending_hoso: usize,
    pub waiting_count: usize,
    pub waiting_total: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub funds: Vec<FundSummary>,
    pub net_loan: i64,
    pub has_cfg: bool,
    /// Last 8 transactions, newest first.
    pub recent: Vec<Tx>,
    pub reminders: Vec<Reminder>,
}

pub fn overview(txs: &[Tx], cfg: &Config, today: NaiveDate) -> Overview {
    let month = iso(today)[..7].to_string();
    let waiting = pending_refunds(txs);
    // Built-in funds always show; an added fund always has a start date. A fund only seen in a
    // restore file the user then cancelled has neither, and stays hidden.
    let funds = Fund::all()
        .into_iter()
        .filter(|&f| f == Fund::Qcs || f == Fund::Q5 || cfg.get(f).is_some())
        .map(|f| FundSummary {
            fund: f,
            cfg: cfg.get(f).cloned(),
            balance: fund_balance(txs, cfg, f),
            month: month_totals(txs, f, &month),
            pending_hoso: pending_count(txs, f),
            waiting_count: waiting.iter().filter(|t| t.fund == Some(f)).count(),
            waiting_total: pending_refund_total(txs, Some(f)),
        })
        .collect();
    let all = sorted(txs);
    Overview {
        funds,
        net_loan: net_loan(txs),
        has_cfg: !cfg.is_empty(),
        recent: all.iter().rev().take(8).map(|t| (*t).clone()).collect(),
        reminders: overdue_items(txs, today),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RefundRow {
    pub t: Tx,
    pub steps: Vec<Step>,
    /// Monday of the row's week (week_key), to gather rows by week.
    pub week: String,
}

fn refund_row(t: &Tx, today: NaiveDate) -> RefundRow {
    RefundRow { t: t.clone(), steps: stepper(t, today), week: week_key(&t.date) }
}

/// Mục giải chi of a chi: in a weekly fund, the first mục its category starts with ("Mua ngoài" takes
/// "Mua ngoài / hàng hóa"); otherwise the fund's own name, so "Quỹ nóng" holds everything else.
pub fn group_name(t: &Tx, muc: &[String]) -> String {
    let fund = t.fund.map(Fund::name).unwrap_or("Khác");
    if t.kind != TxType::Chi || !t.fund.is_some_and(Fund::weekly) {
        return fund.to_string();
    }
    let cat = t.danhmuc.to_lowercase();
    muc.iter().find(|m| cat.starts_with(&m.to_lowercase())).cloned().unwrap_or_else(|| fund.to_string())
}

fn dd_mm(iso: &str) -> String {
    let p: Vec<&str> = iso.split('-').collect();
    if p.len() == 3 { format!("{}/{}", p[2], p[1]) } else { iso.to_string() }
}

/// "Mua ngoài ngày 15/12 - 20/12" from the first and last date of the group.
pub fn group_label(name: &str, items: &[&Tx]) -> String {
    let first = items.iter().map(|t| t.date.as_str()).min().unwrap_or("");
    let last = items.iter().map(|t| t.date.as_str()).max().unwrap_or("");
    format!("{name} ngày {}", short_range(first, last))
}

#[derive(Debug, Clone, Serialize)]
pub struct RefundGroup {
    /// Mục giải chi ("Mua ngoài", "Quỹ nóng", …).
    pub name: String,
    pub label: String,
    pub fund: Option<Fund>,
    pub total: i64,
    pub ids: Vec<String>,
    pub rows: Vec<RefundRow>,
}

/// Waiting chi grouped per week and per group name, oldest first. Each group is paid back with one THU.
pub fn refund_groups(txs: &[Tx], muc: &[String], today: NaiveDate) -> Vec<RefundGroup> {
    let mut keys: Vec<(String, String, Option<Fund>)> = vec![];
    let mut members: Vec<Vec<&Tx>> = vec![];
    for t in pending_refunds(txs) {
        let k = (week_key(&t.date), group_name(t, muc), t.fund);
        match keys.iter().position(|x| *x == k) {
            Some(i) => members[i].push(t),
            None => {
                keys.push(k);
                members.push(vec![t]);
            }
        }
    }
    keys.into_iter()
        .zip(members)
        .map(|((_, name, fund), items)| RefundGroup {
            label: group_label(&name, &items),
            name,
            fund,
            total: items.iter().map(|t| t.amount).sum(),
            ids: items.iter().map(|t| t.id.clone()).collect(),
            rows: items.iter().map(|t| refund_row(t, today)).collect(),
        })
        .collect()
}

/// Every chi of one fund in one mục, whatever its state, newest first: the "Quản lý mục" screen.
/// Ids of one mục's chi in one week (the "Đã làm hồ sơ tuần" tick on the mục screen).
pub fn muc_week_ids(txs: &[Tx], f: Fund, name: &str, muc: &[String], week: &str) -> Vec<String> {
    txs.iter()
        .filter(|t| t.kind == TxType::Chi && t.fund == Some(f) && group_name(t, muc) == name && week_key(&t.date) == week)
        .map(|t| t.id.clone())
        .collect()
}

pub fn muc_rows(txs: &[Tx], f: Fund, name: &str, muc: &[String], today: NaiveDate) -> Vec<RefundRow> {
    let mut v: Vec<&Tx> = txs.iter().filter(|t| t.kind == TxType::Chi && t.fund == Some(f) && group_name(t, muc) == name).collect();
    sort_asc(&mut v);
    v.into_iter().rev().map(|t| refund_row(t, today)).collect()
}

pub fn refund_rows(txs: &[Tx], today: NaiveDate) -> Vec<RefundRow> {
    pending_refunds(txs)
        .into_iter()
        .map(|t| refund_row(t, today))
        .collect()
}

// ---------- kiểm quỹ ----------

#[derive(Debug, Clone, Serialize)]
pub struct CountResult {
    pub total: i64,
    pub book: Option<i64>,
    pub diff: Option<i64>,
}

/// Sum of notes, and the difference against the book balance at the end of the count date.
pub fn count_result(txs: &[Tx], cfg: &Config, f: Fund, date: &str, qty: &std::collections::BTreeMap<String, i64>) -> CountResult {
    let total = count_total(qty);
    let book = balance_at_end_of(txs, cfg, f, date);
    CountResult { total, book, diff: book.map(|b| total - b) }
}

pub fn count_total(qty: &std::collections::BTreeMap<String, i64>) -> i64 {
    DENOMS
        .iter()
        .map(|d| d * qty.get(&d.to_string()).copied().unwrap_or(0).max(0))
        .sum()
}

#[cfg(test)]
mod tests;

// ---------- khoản mượn ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoanRow {
    pub id: String,
    pub tx_id: String,
    pub dir: String,
    pub person: String,
    pub fund: Option<Fund>,
    pub date: String,
    pub amount: i64,
    pub noidung: String,
    pub ghichu: String,
    /// Date of the pay-back row; empty while open (or when that row was deleted).
    pub back_date: String,
    pub back_tx: String,
}

/// Loans with the numbers of their rows. A loan whose row was deleted is left out. Open ones first, oldest first.
pub fn loan_rows(loans: &[Loan], txs: &[Tx]) -> Vec<LoanRow> {
    let by_id = |id: &str| txs.iter().find(|t| !id.is_empty() && t.id == id);
    let mut out: Vec<LoanRow> = loans
        .iter()
        .filter_map(|l| {
            let t = by_id(&l.tx_id)?;
            let back = by_id(&l.back_tx);
            Some(LoanRow {
                id: l.id.clone(),
                tx_id: t.id.clone(),
                dir: l.dir.clone(),
                person: l.person.clone(),
                fund: t.fund,
                date: t.date.clone(),
                amount: t.amount,
                noidung: t.noidung.clone(),
                ghichu: t.ghichu.clone(),
                back_date: back.map(|b| b.date.clone()).unwrap_or_default(),
                back_tx: back.map(|b| b.id.clone()).unwrap_or_default(),
            })
        })
        .collect();
    out.sort_by(|a, b| (!a.back_date.is_empty(), &a.date).cmp(&(!b.back_date.is_empty(), &b.date)));
    out
}
