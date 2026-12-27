// "Sổ theo dõi" tab (thu chi theo ngày / tuần) and "Dữ liệu" tab: JSON/Excel backup and restore.
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, type DayRow } from "./api";
import { resetCatDraft } from "./settings";
import { app } from "./state";
import { $, dmy, errText, esc, fillFundSelects, FUNDS, money, nd, remember, setFunds, toast } from "./util";

const repMonth = () => $<HTMLInputElement>("repMonth").value || app.today.slice(0, 7);

let repBy: "day" | "week" | "month" = "day";

/** Sổ theo dõi: one row per day (or week) with its balances, then each line's nội dung under it. */
/** Periods whose khoản are shown ("Chi tiết" ticked), by period start. Closed by default: one line per period. */
const repOpen: Record<string, boolean> = {};

export async function renderReport(): Promise<void> {
  const m = repMonth();
  const f = app.mode!;
  let r: DayRow[];
  try {
    r = await api.report(f, m, repBy);
  } catch (e) {
    $("repSummary").textContent = errText(e);
    return;
  }
  const all = $<HTMLInputElement>("repAll").checked;
  const repWeek = repBy !== "day";
  const unit = { day: "ngày", week: "tuần", month: "tháng" }[repBy];
  $("repHeadDate").textContent = unit[0].toUpperCase() + unit.slice(1);
  const moved = r.filter((d) => d.items.length);
  $("repSummary").textContent = !r.length || r[0].start == null ? FUNDS[f] + ": chưa có số dư đầu"
    : FUNDS[f] + (repBy === "month" ? " năm " + m.slice(0, 4) + ": đầu năm " : ": đầu tháng ") + money(r[0].start) +
      " · thu " + money(r.reduce((s, d) => s + d.thu, 0)) + " · chi " + money(r.reduce((s, d) => s + d.chi, 0)) +
      (repBy === "month" ? " · cuối năm " : " · cuối tháng ") + money(r[r.length - 1].end) + " · " + moved.length + " " + unit + " có phát sinh";
  const label = (d: DayRow) => repBy === "month" ? "Tháng " + d.date.slice(5, 7) + "/" + d.date.slice(0, 4)
    : d.date === d.to ? dmy(d.date) : dmy(d.date).slice(0, 5) + " - " + dmy(d.to);
  const rows = (all ? r : moved).map((d) =>
    '<tr class="weekrow"><td class="num"><b>' + label(d) + "</b></td><td>" +
    (d.items.length ? '<span class="small muted">' + d.items.length + " khoản</span>" : '<span class="small muted">Không phát sinh</span>') + "</td>" +
    (d.end == null ? '<td class="r muted" colspan="4">—</td>'
      : '<td class="r">' + money(d.start) + '</td><td class="r in"><b>' + (d.thu ? money(d.thu) : "") + "</b></td>" +
        '<td class="r out"><b>' + (d.chi ? money(d.chi) : "") + '</b></td><td class="r"><b>' + money(d.end) + "</b></td>") +
    "<td>" + (d.items.length ? '<label class="check nowrap"><input type="checkbox" data-rep-open="' + esc(d.date) + '"' + (repOpen[d.date] ? " checked" : "") + "> Chi tiết</label>" : "") + "</td></tr>" +
    (repOpen[d.date] ? d.items : []).map(({ t, e }) =>
      '<tr data-id="' + esc(remember(t)) + '"><td class="num small muted" style="padding-left:22px">' + (repWeek ? dmy(t.date) : "") + "</td>" +
      "<td>" + nd(t) + '<div class="small muted">' + esc([t.type === "chuyen" ? (e > 0 ? "Nhận từ " + FUNDS[t.from!] : "Chuyển sang " + FUNDS[t.to!]) : t.danhmuc, t.nguoigd].filter(Boolean).join(" · ")) + "</div></td>" +
      '<td></td><td class="r in">' + (e > 0 ? money(e) : "") + '</td><td class="r out">' + (e < 0 ? money(-e) : "") + "</td><td></td><td></td></tr>").join(""));
  $("repBody").innerHTML = rows.join("") ||
    '<tr><td colspan="7"><div class="empty"><strong>Chưa có phát sinh</strong>Chọn tháng khác, hoặc tick “Hiện cả kỳ không phát sinh”.</div></td></tr>';
}

const JSON_F = [{ name: "File sao lưu JSON", extensions: ["json"] }];
const XLSX_F = [{ name: "Excel", extensions: ["xlsx"] }];
const RESTORE_F = [{ name: "Sao lưu JSON hoặc Excel", extensions: ["json", "xlsx"] }];
const dataMsg = (t: string) => ($("dataMsg").textContent = t);

/** File name without characters Windows refuses: "So quy - Quỹ cơ sở - 2026-12.xlsx". */
const fileName = (parts: string[]) => parts.join(" - ").replace(/[\\/:*?"<>|]/g, "") + ".xlsx";

/** Sổ of the fund being worked on: one month (from "Báo cáo theo tháng") or, month null, all of it. */
export async function exportSo(month: string | null): Promise<void> {
  const f = app.mode!;
  const path = await save({ defaultPath: fileName(["So quy", FUNDS[f], month || app.today]), filters: XLSX_F });
  if (!path) return;
  try {
    const n = await api.exportReportXlsx(f, month, path);
    toast("Đã xuất Excel " + FUNDS[f] + " (" + n + " khoản)");
  } catch (e) {
    toast(errText(e));
  }
}

async function backupData(): Promise<void> {
  const path = await save({ defaultPath: "sao-luu-quy-" + app.today + ".json", filters: JSON_F });
  if (!path) return;
  try {
    const n = await api.backupJson(path);
    dataMsg("Đã sao lưu " + n + " giao dịch vào\n" + path);
  } catch (e) {
    dataMsg("Chưa sao lưu được: " + errText(e));
  }
}

async function exportXlsx(): Promise<void> {
  const path = await save({ defaultPath: "so-quy-" + app.today + ".xlsx", filters: XLSX_F });
  if (!path) return;
  try {
    const n = await api.exportXlsx(path);
    dataMsg("Đã xuất " + n + " giao dịch ra Excel\n" + path);
  } catch (e) {
    dataMsg("Chưa xuất được: " + errText(e));
  }
}

/** Ask before writing. Resolves true on "Đồng ý". */
export function confirmDialog(title: string, html: string, yes = "Đồng ý", canCancel = true): Promise<boolean> {
  $("confirmTitle").textContent = title;
  $("confirmBody").innerHTML = html;
  $("confirmYes").textContent = yes;
  $("confirmNo").hidden = !canCancel;
  $("confirmScrim").hidden = false;
  return new Promise((resolve) => {
    const done = (v: boolean) => {
      $("confirmScrim").hidden = true;
      $("confirmYes").removeEventListener("click", onYes);
      $("confirmNo").removeEventListener("click", onNo);
      $("confirmScrim").removeEventListener("click", onScrim);
      document.removeEventListener("keydown", onKey);
      resolve(v);
    };
    const onYes = () => done(true);
    const onNo = () => done(false);
    const onScrim = (e: Event) => {
      if (e.target === $("confirmScrim")) done(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") done(false);
      // Enter in a text box of the dialog (Thêm quỹ, Thêm mục) means "Đồng ý".
      if (e.key === "Enter" && (e.target as HTMLElement).tagName === "INPUT") done(true);
    };
    $("confirmYes").addEventListener("click", onYes);
    $("confirmNo").addEventListener("click", onNo);
    $("confirmScrim").addEventListener("click", onScrim);
    document.addEventListener("keydown", onKey);
    $("confirmBody").querySelector<HTMLElement>("input,select")?.focus();
  });
}

/** Read and check the file, show what will change, and restore only after the user agrees. */
async function restoreData(): Promise<void> {
  const picked = await open({ multiple: false, directory: false, filters: RESTORE_F });
  if (!picked || Array.isArray(picked)) return;
  const path = picked;
  let p;
  try {
    p = await api.restorePreview(path);
  } catch (e) {
    dataMsg(errText(e));
    return;
  }
  const lines = [
    "<b>" + p.txTotal + "</b> giao dịch: " + p.txNew + " mới, " + p.txReplace + " trùng mã sẽ được ghi đè bằng bản trong file.",
    "<b>" + p.countTotal + "</b> lần kiểm quỹ: " + p.countNew + " mới, " + p.countReplace + " ghi đè.",
  ];
  if (p.replacesConfig) lines.push("Số dư đầu sẽ lấy theo file.");
  if (p.replacesCategories) lines.push("Danh mục sẽ lấy theo file.");
  if (p.newFunds.length) lines.push("Thêm quỹ: " + p.newFunds.map(esc).join(", ") + ".");
  lines.push("Giao dịch không có trong file được giữ nguyên. Trước khi khôi phục, app tự chép một bản dữ liệu hiện tại.");
  const ok = await confirmDialog(
    "Khôi phục từ file",
    '<p class="small muted" style="margin:0 0 8px">File: <span class="path">' + esc(path) + "</span>" +
      (p.version === 1 ? " · định dạng bản HTML cũ" : "") + "</p><ul style='margin:0;padding-left:18px'>" +
      lines.map((l) => "<li>" + l + "</li>").join("") + "</ul>",
    "Khôi phục",
  );
  if (!ok) { dataMsg("Đã hủy khôi phục."); return; }
  dataMsg("Đang khôi phục…");
  try {
    const r = await api.restoreApply(path);
    dataMsg("Đã khôi phục " + r.written + " mục.\nBản chép dữ liệu trước khi khôi phục: " + r.safetyCopy);
    const info = await api.appInfo();
    app.categories = info.categories;
    app.config = info.config;
    app.funds = info.funds;
    app.muc = await api.muc();
    setFunds(info.funds);
    fillFundSelects(info.funds);
    resetCatDraft();
    await app.refresh();
  } catch (e) {
    dataMsg("Chưa khôi phục được, dữ liệu không thay đổi: " + errText(e));
  }
}

export function wireData(): void {
  $("btnBackup").addEventListener("click", () => void backupData());
  $("btnXlsx").addEventListener("click", () => void exportXlsx());
  $("btnRestore").addEventListener("click", () => void restoreData());
  $("btnRepXlsx").addEventListener("click", () => void exportSo(repMonth()));
  $("repMonth").addEventListener("input", () => void renderReport());
  $("repAll").addEventListener("change", () => void renderReport());
  $("repBody").addEventListener("change", (e) => {
    const c = (e.target as HTMLElement).closest<HTMLInputElement>("[data-rep-open]");
    if (c) { repOpen[c.dataset.repOpen!] = c.checked; void renderReport(); }
  });
  $("repBy").addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-by]");
    if (!b) return;
    repBy = b.dataset.by as typeof repBy;
    $("repBy").querySelectorAll("button").forEach((x) => x.setAttribute("aria-pressed", String(x === b)));
    void renderReport();
  });
}
