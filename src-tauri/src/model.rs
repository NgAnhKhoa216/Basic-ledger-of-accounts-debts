//! Data types shared by the database, the business rules and the frontend.
//! Field names follow the old HTML app (camelCase JSON) so backups stay compatible.
//! Money is always `i64` đồng. Dates are ISO `YYYY-MM-DD` strings.

use serde::{Deserialize, Serialize};

/// A quỹ. The two built-in funds are `Fund::Qcs` and `Fund::Q5`; the user can add more, which are
/// kept in the `funds` table and loaded into a process-wide list at startup (see `db::load_funds`).
/// Serialized as its code ("qcs", "q5", "f…"), like the HTML app did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Fund(u16);

struct FundEntry {
    code: &'static str,
    name: &'static str,
    weekly: bool,
}

static FUNDS: std::sync::RwLock<Vec<FundEntry>> = std::sync::RwLock::new(Vec::new());

fn funds() -> std::sync::RwLockReadGuard<'static, Vec<FundEntry>> {
    {
        let r = FUNDS.read().unwrap_or_else(|e| e.into_inner());
        if !r.is_empty() {
            return r;
        }
    }
    let mut w = FUNDS.write().unwrap_or_else(|e| e.into_inner());
    if w.is_empty() {
        w.push(FundEntry { code: "qcs", name: "Quỹ cơ sở", weekly: false });
        w.push(FundEntry { code: "q5", name: "Quỹ nóng", weekly: true });
    }
    drop(w);
    FUNDS.read().unwrap_or_else(|e| e.into_inner())
}

/// What the frontend needs to show a fund.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FundInfo {
    pub code: String,
    pub name: String,
    /// Thu chi theo tuần with giải chi, like Quỹ nóng. Otherwise thu chi thẳng vào sổ, like Quỹ cơ sở.
    pub weekly: bool,
}

#[allow(non_upper_case_globals)]
impl Fund {
    /// Quỹ cơ sở
    pub const Qcs: Fund = Fund(0);
    /// Quỹ nóng (Quỹ 5 triệu)
    pub const Q5: Fund = Fund(1);

    /// Every fund, built-in first, then in the order they were added.
    pub fn all() -> Vec<Fund> {
        (0..funds().len() as u16).map(Fund).collect()
    }

    pub fn code(self) -> &'static str {
        funds()[self.0 as usize].code
    }

    pub fn name(self) -> &'static str {
        funds()[self.0 as usize].name
    }

    pub fn weekly(self) -> bool {
        funds()[self.0 as usize].weekly
    }

    pub fn info(self) -> FundInfo {
        FundInfo { code: self.code().into(), name: self.name().into(), weekly: self.weekly() }
    }

    pub fn parse(s: &str) -> Option<Fund> {
        funds().iter().position(|e| e.code == s).map(|i| Fund(i as u16))
    }

    /// Add a fund to the list (or return it if the code is already there).
    /// Names live for the whole run; a handful of funds is all this ever holds.
    pub fn register(f: &FundInfo) -> Fund {
        if let Some(x) = Fund::parse(&f.code) {
            return x;
        }
        let mut w = FUNDS.write().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = w.iter().position(|e| e.code == f.code) {
            return Fund(i as u16);
        }
        w.push(FundEntry {
            code: Box::leak(f.code.clone().into_boxed_str()),
            name: Box::leak(f.name.clone().into_boxed_str()),
            weekly: f.weekly,
        });
        Fund((w.len() - 1) as u16)
    }
}

impl Serialize for Fund {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for Fund {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Fund, D::Error> {
        let s = String::deserialize(d)?;
        Fund::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("quỹ “{s}” không có")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TxType {
    Thu,
    Chi,
    Chuyen,
}

impl TxType {
    pub fn code(self) -> &'static str {
        match self {
            TxType::Thu => "thu",
            TxType::Chi => "chi",
            TxType::Chuyen => "chuyen",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TxType::Thu => "Thu",
            TxType::Chi => "Chi",
            TxType::Chuyen => "Chuyển quỹ",
        }
    }

    pub fn parse(s: &str) -> Option<TxType> {
        match s {
            "thu" => Some(TxType::Thu),
            "chi" => Some(TxType::Chi),
            "chuyen" => Some(TxType::Chuyen),
            _ => None,
        }
    }
}

/// One giao dịch. Same fields as the HTML app's `giaodich` documents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tx {
    pub id: String,
    pub date: String,
    #[serde(rename = "type")]
    pub kind: TxType,
    /// Set for thu/chi.
    pub fund: Option<Fund>,
    /// Set for chuyen.
    pub from: Option<Fund>,
    pub to: Option<Fund>,
    /// Thành tiền = dongia × qty for rows written by this app.
    pub amount: i64,
    pub qty: i64,
    pub dvt: String,
    /// Null for old rows that only stored `amount`.
    pub dongia: Option<i64>,
    pub noidung: String,
    pub danhmuc: String,
    pub nguoigd: String,
    pub ghichu: String,
    /// Đã làm hồ sơ chứng từ.
    pub hoso: bool,
    pub hoso_date: String,
    /// Chờ giải chi (ticked by hand for Quỹ cơ sở; every Quỹ nóng chi counts as waiting).
    pub cho: bool,
    /// Date the company paid back (giải chi). Empty while waiting.
    pub da_ve: String,
    /// On a chi: id of the THU written at giải chi. On that THU: id of the chi.
    pub ve_ref: String,
    /// Milliseconds since epoch; orders rows on the same date.
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FundCfg {
    /// Ngày bắt đầu theo dõi.
    pub ngay: String,
    /// Số dư đầu at that date.
    pub so: i64,
}

/// Opening balances by fund code. A fund is missing until the user saves its "Số dư đầu".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Config(pub std::collections::BTreeMap<String, Option<FundCfg>>);

impl Config {
    pub fn get(&self, f: Fund) -> Option<&FundCfg> {
        self.0.get(f.code()).and_then(Option::as_ref)
    }

    pub fn set(&mut self, f: Fund, c: Option<FundCfg>) {
        self.0.insert(f.code().to_string(), c);
    }

    pub fn is_empty(&self) -> bool {
        self.0.values().all(Option::is_none)
    }
}

pub const DENOMS: [i64; 11] = [
    500_000, 200_000, 100_000, 50_000, 20_000, 10_000, 5_000, 2_000, 1_000, 500, 200,
];

/// One saved kiểm quỹ. Id is `{date}_{fund}`, so a new count on the same day replaces the old one (as in the HTML).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CashCount {
    pub id: String,
    pub date: String,
    pub fund: Fund,
    /// Denomination (as string key, like the HTML) → number of notes.
    pub qty: std::collections::BTreeMap<String, i64>,
    pub total: i64,
    pub book: i64,
    pub diff: i64,
    pub reason: String,
    pub saved_at: i64,
}

pub const DEFAULT_CATEGORIES: [&str; 11] = [
    "Mua ngoài / hàng hóa",
    "Đồ cúng",
    "Ship / vận chuyển",
    "Sửa chữa / bảo trì",
    "Tài sản / công cụ",
    "Chi phí chính quyền / phường",
    "Thưởng / phúc lợi",
    "Đồ ăn nhân viên",
    "Tạm ứng",
    "Thu khác",
    "Khác",
];

/// Shop code used in the week labels ("DBT - Mua ngoài").
pub const MA_CS: &str = "DBT";

/// Danh mục of the rows a khoản mượn writes. They never wait for giải chi and need no hồ sơ.
pub const LOAN_CAT: &str = "Mượn tiền";

/// A khoản mượn: the row that moved the money (`tx_id`) and, once paid back, the row that moved it back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Loan {
    pub id: String,
    pub tx_id: String,
    /// "cho": the fund lent the money (chi, paid back by a thu). "muon": the fund borrowed it (thu, paid back by a chi).
    pub dir: String,
    pub person: String,
    /// Empty while not paid back.
    #[serde(default)]
    pub back_tx: String,
    pub created_at: i64,
}

/// True if `s` is a real calendar date written as YYYY-MM-DD.
pub fn valid_date(s: &str) -> bool {
    s.len() == 10 && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

pub fn valid_month(s: &str) -> bool {
    s.len() == 7 && valid_date(&format!("{s}-01"))
}
