// Small display helpers shared by every screen. Formatting only, no money math.
import type { Fund, FundInfo, Step, Tx } from "./api";

/** Fund code → name. Filled from the backend at start and when a fund is added (see setFunds). */
export const FUNDS: Record<Fund, string> = { qcs: "Quỹ cơ sở", q5: "Quỹ nóng" };
const WEEKLY: Record<Fund, boolean> = { q5: true };
export const isWeekly = (f: Fund | null | undefined): boolean => !!f && !!WEEKLY[f];
export const fundDesc = (f: Fund): string =>
  isWeekly(f) ? "Thu chi theo tuần, chi trước rồi chờ giải chi" : "Thu chi hằng ngày, không cần giải chi";

export function setFunds(list: FundInfo[]): void {
  for (const f of list) {
    FUNDS[f.code] = f.name;
    WEEKLY[f.code] = f.weekly;
  }
}

/** Mục of a chi, same rule as Rust calc::group_name: first mục its category starts with, else the fund. */
export function groupName(t: Tx, muc: string[]): string {
  const fund = t.fund ? FUNDS[t.fund] : "Khác";
  if (t.type !== "chi" || !isWeekly(t.fund)) return fund;
  const cat = t.danhmuc.toLowerCase();
  return muc.find((m) => cat.startsWith(m.toLowerCase())) ?? fund;
}

/** Put every fund into the fund pickers (entry form, transfer, kiểm quỹ), keeping each one's choice. */
export function fillFundSelects(list: FundInfo[]): void {
  const opts = list.map((f) => '<option value="' + esc(f.code) + '">' + esc(f.name) + "</option>").join("");
  for (const id of ["eFund", "eFrom", "eTo", "cFund"]) {
    const sel = $<HTMLSelectElement>(id);
    const keep = sel.value;
    sel.innerHTML = opts;
    if (keep && list.some((f) => f.code === keep)) sel.value = keep;
  }
}
export const MA_CS = "DBT";
export const DENOMS = [500000, 200000, 100000, 50000, 20000, 10000, 5000, 2000, 1000, 500, 200];

export function $<T extends HTMLElement = HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) throw new Error("Thiếu phần tử #" + id);
  return el as T;
}

export function esc(s: unknown): string {
  return String(s == null ? "" : s).replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] as string);
}

export function num(n: number): string {
  return Math.abs(n).toLocaleString("vi-VN");
}

export function money(n: number | null | undefined): string {
  const v = Number(n) || 0;
  return (v < 0 ? "−" : "") + num(v) + " đ";
}

export function signed(v: number): string {
  return v ? (v > 0 ? "+" : "") + money(v) : "";
}

export function dmy(iso: string): string {
  if (!iso) return "";
  const p = iso.split("-");
  return p.length === 3 ? p[2] + "/" + p[1] + "/" + p[0] : iso;
}

/** "07/12" */
export function dm(iso: string): string {
  return iso ? iso.slice(8, 10) + "/" + iso.slice(5, 7) : "";
}

export function show(id: string, on: boolean): void {
  $(id).hidden = !on;
}

let toastTimer = 0;
export function toast(msg: string): void {
  const t = $("toast");
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (t.hidden = true), 2600);
}

/** Backend errors are plain Vietnamese strings; anything else gets a generic message. */
export function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Có lỗi, chưa lưu được.";
}

/** Content plus "× qty" when more than one. */
export function nd(t: Tx): string {
  return esc(t.noidung) + (t.qty > 1 ? ' <span class="muted">× ' + t.qty + "</span>" : "");
}

export function hosoTag(t: Tx): string {
  return t.hoso
    ? '<span class="tag" style="color:var(--in)">✓ Đã làm hồ sơ</span>'
    : '<span class="tag">Chưa hồ sơ</span>';
}

export function waitTag(waiting: boolean): string {
  return waiting ? ' <span class="tag chuyen">Chờ giải chi</span>' : "";
}

/** Status column of the ledger. The HTML called a missing statusTag(); this is what it was meant to show. */
export function statusTag(t: Tx, waiting: boolean): string {
  return (t.type === "chi" ? hosoTag(t) : "") + waitTag(waiting);
}

/** Phát sinh → làm chứng từ → công ty chi, as computed by the backend. */
export function stepper(steps: Step[]): string {
  if (!steps.length) return "";
  return '<div style="display:flex;align-items:flex-start;gap:6px;margin-top:8px;font-size:12px">' +
    steps.map((s, i) => {
      const dot = s.on ? "var(--in)" : s.bad ? "var(--out)" : "var(--line)";
      const seg = i < steps.length - 1
        ? '<div style="flex:1 1 12px;height:2px;margin-top:5px;background:' + (s.on ? "var(--in)" : "var(--line)") + '"></div>'
        : "";
      return '<div style="flex:0 0 auto;max-width:130px">' +
        '<div style="display:flex;align-items:center;gap:6px"><span style="width:10px;height:10px;border-radius:50%;background:' + dot + ';flex:0 0 auto"></span>' +
        "<b" + (s.bad ? ' style="color:var(--out)"' : "") + ">" + esc(s.label) + "</b></div>" +
        '<div class="muted" style="margin-left:16px' + (s.bad ? ";color:var(--out)" : "") + '">' + esc(s.sub) + "</div></div>" + seg;
    }).join("") + "</div>";
}

/** Tx objects of the rows currently on screen, so a click can open the edit sheet. */
export const shown = new Map<string, Tx>();
export function remember(t: Tx): string {
  shown.set(t.id, t);
  return t.id;
}
