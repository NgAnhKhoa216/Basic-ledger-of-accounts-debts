//! Data types shared by the database, the business rules and the frontend.
//! Field names follow the old HTML app (camelCase JSON) so backups stay compatible.
//! Money is always `i64` đồng. Dates are ISO `YYYY-MM-DD` strings.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fund {
    /// Quỹ cơ sở
    Qcs,
    /// Quỹ nóng (Quỹ 5 triệu)
    Q5,
}

impl Fund {
    pub const ALL: [Fund; 2] = [Fund::Qcs, Fund::Q5];

    pub fn code(self) -> &'static str {
        match self {
            Fund::Qcs => "qcs",
            Fund::Q5 => "q5",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Fund::Qcs => "Quỹ cơ sở",
            Fund::Q5 => "Quỹ nóng",
        }
    }

    pub fn parse(s: &str) -> Option<Fund> {
        match s {
            "qcs" => Some(Fund::Qcs),
            "q5" => Some(Fund::Q5),
            _ => None,
        }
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

/// Opening balances. `None` until the user saves "Số dư đầu".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub qcs: Option<FundCfg>,
    pub q5: Option<FundCfg>,
}

impl Config {
    pub fn get(&self, f: Fund) -> Option<&FundCfg> {
        match f {
            Fund::Qcs => self.qcs.as_ref(),
            Fund::Q5 => self.q5.as_ref(),
        }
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

/// True if `s` is a real calendar date written as YYYY-MM-DD.
pub fn valid_date(s: &str) -> bool {
    s.len() == 10 && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

pub fn valid_month(s: &str) -> bool {
    s.len() == 7 && valid_date(&format!("{s}-01"))
}
