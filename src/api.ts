// Types returned by the Rust backend and thin wrappers around its commands.
// All money is integer đồng. All calculations happen in Rust; the UI only displays them.
import { invoke } from "@tauri-apps/api/core";

/** Fund code: "qcs" (Quỹ cơ sở), "q5" (Quỹ nóng) or the code of a fund the user added. */
export type Fund = string;
/** weekly: thu chi theo tuần with giải chi, like Quỹ nóng. Otherwise like Quỹ cơ sở. */
export interface FundInfo { code: Fund; name: string; weekly: boolean }
export type TxType = "thu" | "chi" | "chuyen";

export interface Tx {
  id: string;
  date: string;
  type: TxType;
  fund: Fund | null;
  from: Fund | null;
  to: Fund | null;
  amount: number;
  qty: number;
  dvt: string;
  dongia: number | null;
  noidung: string;
  danhmuc: string;
  nguoigd: string;
  ghichu: string;
  hoso: boolean;
  hosoDate: string;
  cho: boolean;
  daVe: string;
  veRef: string;
  createdAt: number;
}

export interface FundCfg { ngay: string; so: number }
/** Opening balance by fund code. */
export type Config = Record<Fund, FundCfg | null>;
export interface Step { label: string; sub: string; on: boolean; bad: boolean }
export interface InOut { thu: number; chi: number }

export interface FundSummary {
  fund: Fund;
  cfg: FundCfg | null;
  balance: number | null;
  month: InOut;
  pendingHoso: number;
  waitingCount: number;
  waitingTotal: number;
}
export interface Reminder { t: Tx; kind: "hoso" | "chi"; days: number }
export interface Overview {
  funds: FundSummary[];
  netLoan: number;
  hasCfg: boolean;
  recent: Tx[];
  reminders: Reminder[];
}

export interface LedgerRow { t: Tx; e: number; sub: string; steps: Step[]; waiting: boolean }
export interface Ledger { hasCfg: boolean; opening: number; thu: number; chi: number; balance: number | null; rows: LedgerRow[] }

export interface WeekItem { t: Tx; e: number; bal: number }
export interface CatGroup { cat: string; items: WeekItem[]; sum: number; done: number }
export interface Week {
  key: string;
  endDate: string;
  items: WeekItem[];
  thu: number;
  chi: number;
  end: number;
  first: string;
  last: string;
  range: string;
  outs: number;
  done: number;
  unpaid: number;
  chiPct: number | null;
  isDone: boolean;
  cats: CatGroup[];
}
export interface WeeksView { hasCfg: boolean; balance: number | null; weeks: Week[] }
export interface RefundRow { t: Tx; steps: Step[]; week: string }
/** One giải chi group: one mục ("Mua ngoài", "Quỹ nóng", an added mục) of one week. */
export interface RefundGroup { name: string; label: string; fund: Fund | null; total: number; ids: string[]; rows: RefundRow[] }
export interface DayRow { date: string; to: string; start: number | null; thu: number; chi: number; end: number | null; items: { t: Tx; e: number }[] }
export type Role = "admin" | "nhanvien" | "xem";
export interface AuthState { loginOn: boolean; user: string; role: Role | ""; users: { name: string; role: Role }[] }
export interface HistoryRow { id: number; at: number; user: string; action: string; txId: string; before: string | null; after: string | null }
export interface TxImage { id: string; txId: string; name: string; mime: string; data: string; createdAt: number }
export interface CountResult { total: number; book: number | null; diff: number | null }
export interface CashCount {
  id: string; date: string; fund: Fund; qty: Record<string, number>;
  total: number; book: number; diff: number; reason: string; savedAt: number;
}
export interface AppInfo { today: string; dbPath: string; categories: string[]; config: Config; funds: FundInfo[] }
export interface RestorePreview {
  version: number; txTotal: number; txNew: number; txReplace: number;
  countTotal: number; countNew: number; countReplace: number;
  replacesConfig: boolean; replacesCategories: boolean; newFunds: string[];
}

/** What the entry form sends. Thành tiền is computed by Rust as dongia × qty. */
export interface TxInput {
  id: string | null;
  date: string;
  type: TxType;
  fund: Fund | null;
  from: Fund | null;
  to: Fund | null;
  qty: number;
  dvt: string;
  dongia: number;
  noidung: string;
  danhmuc: string;
  nguoigd: string;
  ghichu: string;
  hoso: boolean;
  cho: boolean;
  /** Picture files to attach with the save. */
  images: string[];
}

/** A khoản mượn. dir "cho": the fund lent `person` the money; "muon": the fund borrowed it from them. */
export interface LoanRow {
  id: string; txId: string; dir: "cho" | "muon"; person: string; fund: Fund | null; date: string;
  amount: number; noidung: string; ghichu: string; backDate: string; backTx: string;
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  overview: () => invoke<Overview>("get_overview"),
  ledger: (fund: Fund, month: string, q: string) => invoke<Ledger>("get_ledger", { fund, month, q }),
  weeks: (fund: Fund) => invoke<WeeksView>("get_weeks", { fund }),
  refunds: () => invoke<RefundGroup[]>("get_refunds"),
  muc: () => invoke<string[]>("get_muc"),
  saveMuc: (list: string[]) => invoke<string[]>("save_muc", { list }),
  mucRows: (fund: Fund, name: string) => invoke<RefundRow[]>("get_muc_rows", { fund, name }),
  report: (fund: Fund, month: string, by: "day" | "week" | "month") => invoke<DayRow[]>("get_report", { fund, month, by }),
  setMucWeekHoso: (fund: Fund, name: string, week: string, val: boolean) => invoke<number>("set_muc_week_hoso", { fund, name, week, val }),
  countPreview: (fund: Fund, date: string, qty: Record<string, number>) =>
    invoke<CountResult>("count_preview", { fund, date, qty }),
  listCounts: () => invoke<CashCount[]>("list_counts"),
  saveTx: (input: TxInput) => invoke<Tx>("save_tx", { input }),
  repayLoan: (amount: number) => invoke<Tx>("repay_loan", { amount }),
  deleteTx: (id: string) => invoke<void>("delete_tx", { id }),
  refund: (id: string) => invoke<Tx>("refund", { id }),
  refundGroup: (ids: string[], date: string) => invoke<Tx>("refund_group", { ids, date }),
  authState: () => invoke<AuthState>("auth_state"),
  login: (name: string, password: string) => invoke<AuthState>("login", { name, password }),
  logout: () => invoke<AuthState>("logout"),
  saveUser: (name: string, password: string, role: Role | null = null) => invoke<AuthState>("save_user", { name, password, role }),
  deleteUser: (name: string) => invoke<AuthState>("delete_user", { name }),
  history: (txId: string | null) => invoke<HistoryRow[]>("get_history", { txId }),
  images: (txId: string) => invoke<TxImage[]>("get_images", { txId }),
  imageCounts: () => invoke<Record<string, number>>("image_counts"),
  addImages: (txId: string, paths: string[]) => invoke<number>("add_images", { txId, paths }),
  deleteImage: (id: string) => invoke<void>("delete_image", { id }),
  setWeekHoso: (fund: Fund, week: string, cat: string | null, val: boolean) => invoke<number>("set_week_hoso", { fund, week, cat, val }),
  addFund: (name: string, weekly: boolean, start: FundCfg) => invoke<FundInfo>("add_fund", { name, weekly, start }),
  saveConfig: (config: Config) => invoke<void>("save_config", { config }),
  saveCategories: (list: string[]) => invoke<string[]>("save_categories", { list }),
  saveCount: (fund: Fund, date: string, qty: Record<string, number>, reason: string) =>
    invoke<CashCount>("save_count", { fund, date, qty, reason }),
  /** Sổ of one fund in the paper-workbook layout; month null = everything since the start date. */
  exportReportXlsx: (fund: Fund, month: string | null, path: string) => invoke<number>("export_report_xlsx", { fund, month, path }),
  backupJson: (path: string) => invoke<number>("backup_json", { path }),
  exportXlsx: (path: string) => invoke<number>("export_xlsx", { path }),
  restorePreview: (path: string) => invoke<RestorePreview>("restore_preview", { path }),
  restoreApply: (path: string) => invoke<{ written: number; safetyCopy: string }>("restore_apply", { path }),
  savePng: (path: string, data: number[]) => invoke<void>("save_png", { path, data }),
  loans: () => invoke<LoanRow[]>("get_loans"),
  addLoan: (fund: Fund, dir: "cho" | "muon", person: string, amount: number, date: string, note: string) =>
    invoke<LoanRow>("add_loan", { fund, dir, person, amount, date, note }),
  payBackLoan: (id: string, date: string) => invoke<Tx>("pay_back_loan", { id, date }),
  undoPayBack: (id: string) => invoke<void>("undo_pay_back", { id }),
};
