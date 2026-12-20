// "Dữ liệu" tab: monthly report, CSV export, JSON/Excel backup and restore.
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, type DayRow } from "./api";
import { resetCatDraft } from "./settings";
import { app } from "./state";
import { $, dmy, errText, esc, FUNDS, money, toast } from "./util";

const repMonth = () => $<HTMLInputElement>("repMonth").value || app.today.slice(0, 7);

export async function renderReport(): Promise<void> {
  $("dbPath").textContent = app.dbPath;
  const m = repMonth();
  let r;
  try {
    r = await api.report(m);
  } catch (e) {
    $("repSummary").textContent = errText(e);
    return;
  }
  const sumTxt = (name: string, arr: DayRow[]) => {
    if (!arr.length || arr[0].start == null) return name + ": chưa có số dư đầu";
    return name + ": đầu tháng " + money(arr[0].start) + " · cuối tháng " + money(arr[arr.length - 1].end);
  };
  $("repSummary").textContent = sumTxt(FUNDS.qcs, r.qcs) + "  |  " + sumTxt(FUNDS.q5, r.q5);
  const cells = (a: DayRow) => {
    if (a.end == null) return '<td class="r muted" colspan="3">—</td>';
    return '<td class="r in">' + (a.thu ? money(a.thu) : "") + "</td>" +
      '<td class="r out">' + (a.chi ? money(a.chi) : "") + "</td>" +
      '<td class="r"><b>' + money(a.end) + "</b></td>";
  };
  $("repBody").innerHTML = r.qcs.map((d, i) =>
    '<tr><td class="num">' + dmy(d.date) + "</td>" + cells(d) + cells(r.q5[i]) + "</tr>").join("");
}

const CSV = [{ name: "CSV (Excel)", extensions: ["csv"] }];
const JSON_F = [{ name: "File sao lưu JSON", extensions: ["json"] }];
const XLSX_F = [{ name: "Excel", extensions: ["xlsx"] }];
const RESTORE_F = [{ name: "Sao lưu JSON hoặc Excel", extensions: ["json", "xlsx"] }];
const dataMsg = (t: string) => ($("dataMsg").textContent = t);

async function exportReport(): Promise<void> {
  const m = repMonth();
  const path = await save({ defaultPath: "bao-cao-quy-" + m + ".csv", filters: CSV });
  if (!path) return;
  try {
    await api.exportReportCsv(m, path);
    toast("Đã xuất báo cáo tháng");
  } catch (e) {
    toast(errText(e));
  }
}

export async function exportCSV(): Promise<void> {
  const path = await save({ defaultPath: "so-quy-" + app.today + ".csv", filters: CSV });
  if (!path) return;
  try {
    const n = await api.exportTxCsv(path);
    toast("Đã xuất file CSV (" + n + " giao dịch)");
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
export function confirmDialog(title: string, html: string, yes = "Đồng ý"): Promise<boolean> {
  $("confirmTitle").textContent = title;
  $("confirmBody").innerHTML = html;
  $("confirmYes").textContent = yes;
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
    };
    $("confirmYes").addEventListener("click", onYes);
    $("confirmNo").addEventListener("click", onNo);
    $("confirmScrim").addEventListener("click", onScrim);
    document.addEventListener("keydown", onKey);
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
  $("btnRepCsv").addEventListener("click", () => void exportReport());
  $("repMonth").addEventListener("input", () => void renderReport());
}
