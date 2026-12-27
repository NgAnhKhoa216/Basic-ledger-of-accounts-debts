// Khoản mượn: who borrowed (or lent) how much and when, and a tick for the day it was paid back.
// Open loans hang on the overview; the "Khoản mượn" tab lists them all.
import { api, type LoanRow } from "./api";
import { auth } from "./auth";
import { confirmDialog } from "./data";
import { app } from "./state";
import { $, dmy, errText, esc, FUNDS, money, toast } from "./util";

/** Danh mục of the rows a khoản mượn writes (Rust model::LOAN_CAT). */
export const LOAN_CAT = "Mượn tiền";

const dayMs = 86_400_000;
const daysBetween = (a: string, b: string) => Math.round((Date.parse(b) - Date.parse(a)) / dayMs);

function rowsHtml(list: LoanRow[]): string {
  const canWrite = auth.role !== "xem";
  return list.map((l) => {
    const paid = !!l.backDate;
    const days = daysBetween(l.date, paid ? l.backDate : app.today);
    const who = l.dir === "cho" ? esc(l.person) + ' <span class="small muted">mượn của quỹ</span>' : '<span class="small muted">Quỹ mượn của</span> ' + esc(l.person);
    // Unticking deletes the pay-back row, so only admin may (Rust refuses the others anyway).
    const lock = !canWrite || (paid && auth.role !== "admin");
    return "<tr" + (paid ? "" : ' class="pending"') + '><td class="num">' + dmy(l.date) + "</td><td>" + who +
      (l.ghichu ? '<div class="small muted">' + esc(l.ghichu) + "</div>" : "") + "</td>" +
      '<td class="r ' + (l.dir === "cho" ? "out" : "in") + '"><b>' + money(l.amount) + "</b></td>" +
      '<td><label class="check nowrap"><input type="checkbox" data-loan="' + esc(l.id) + '"' + (paid ? " checked" : "") + (lock ? " disabled" : "") + "> " +
      (paid ? '<span class="in">Đã trả ' + dmy(l.backDate) + "</span>" : "Đã trả") + "</label>" +
      '<div class="small muted">' + (paid ? "sau " + days + " ngày" : "đã " + days + " ngày") + "</div></td></tr>";
  }).join("");
}

const HEAD = '<thead><tr><th>Ngày mượn</th><th>Ai mượn</th><th class="r">Số tiền</th><th>Trả</th></tr></thead>';
let cache: LoanRow[] = [];

/** Loans of the fund being worked on. */
async function load(): Promise<LoanRow[]> {
  cache = (await api.loans()).filter((l) => !app.mode || l.fund === app.mode);
  return cache;
}

/** Overview card: only what is still owed. */
export async function renderLoanCard(): Promise<void> {
  const open = (await load()).filter((l) => !l.backDate);
  const card = $("loanCard");
  card.hidden = !open.length;
  if (!open.length) return;
  const out = open.filter((l) => l.dir === "cho").reduce((s, l) => s + l.amount, 0);
  const inn = open.filter((l) => l.dir === "muon").reduce((s, l) => s + l.amount, 0);
  card.innerHTML = '<div class="row spread"><div><div class="label">Khoản mượn chưa trả</div><div style="font-weight:700;margin-top:4px">' +
    open.length + " khoản" + (out ? " · người khác đang mượn " + money(out) : "") + (inn ? " · quỹ đang nợ " + money(inn) : "") + "</div></div>" +
    '<button class="btn ghost small" type="button" data-goto="muon">Xem tất cả</button></div>' +
    '<div class="table-wrap" style="margin-top:10px"><table>' + HEAD + "<tbody>" + rowsHtml(open) + "</tbody></table></div>";
}

/** "Khoản mượn" tab: open ones first, then paid. */
export async function renderLoans(): Promise<void> {
  const list = await load();
  const open = list.filter((l) => !l.backDate).length;
  $("loanSummary").textContent = list.length
    ? FUNDS[app.mode!] + ": " + open + " khoản chưa trả, " + (list.length - open) + " khoản đã trả. Tick “Đã trả” vào ngày tiền về."
    : "Chưa có khoản mượn nào. Bấm “+ Ghi giao dịch”, chọn “Mượn”.";
  $("loanBody").innerHTML = rowsHtml(list) ||
    '<tr><td colspan="4"><div class="empty"><strong>Chưa có khoản mượn</strong>Ghi ở “+ Ghi giao dịch” → “Mượn”.</div></td></tr>';
}

async function onTick(cb: HTMLInputElement): Promise<void> {
  const l = cache.find((x) => x.id === cb.dataset.loan);
  if (!l) return;
  cb.checked = !cb.checked; // the dialog decides
  try {
    if (!l.backDate) {
      const ok = await confirmDialog("Đã trả tiền mượn",
        "<p style='margin:0 0 10px'>" + esc(l.dir === "cho" ? l.person + " trả lại quỹ " : "Quỹ trả lại " + l.person + " ") + "<b>" + money(l.amount) +
        "</b>, mượn ngày " + dmy(l.date) + ".</p>" +
        '<label class="field"><span>Ngày trả</span><input type="date" id="loanBackDate" value="' + app.today + '" min="' + l.date + '"></label>' +
        "<p class='small muted' style='margin:8px 0 0'>Sổ quỹ ghi một dòng " + (l.dir === "cho" ? "thu" : "chi") + " đúng ngày này.</p>", "Ghi đã trả");
      if (!ok) return;
      await api.payBackLoan(l.id, $<HTMLInputElement>("loanBackDate").value);
      toast("Đã ghi trả " + money(l.amount));
    } else {
      if (!(await confirmDialog("Bỏ đánh dấu đã trả", "<p style='margin:0'>Xóa dòng trả ngày " + dmy(l.backDate) + " khỏi sổ quỹ và đưa khoản mượn của <b>" +
        esc(l.person) + "</b> về chưa trả?</p>", "Bỏ đã trả"))) return;
      await api.undoPayBack(l.id);
      toast("Đã đưa về chưa trả");
    }
  } catch (e) {
    toast(errText(e));
  }
  await app.refresh();
}

export function wireLoans(goto: (tab: string) => void): void {
  for (const id of ["loanCard", "loanBody"]) {
    $(id).addEventListener("change", (e) => {
      const cb = (e.target as HTMLElement).closest<HTMLInputElement>("[data-loan]");
      if (cb) void onTick(cb);
    });
  }
  $("loanCard").addEventListener("click", (e) => {
    if ((e.target as HTMLElement).closest("[data-goto]")) goto("muon");
  });
}
