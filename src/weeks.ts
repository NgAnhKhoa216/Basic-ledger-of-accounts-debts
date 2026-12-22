// Quỹ nóng screens: Chờ giải chi, Sổ quỹ nóng theo tuần, Mua ngoài (with PNG copy/save).
import { save } from "@tauri-apps/plugin-dialog";
import { api, type MuaNgoaiWeek, type RefundGroup, type Week, type WeekItem } from "./api";
import { confirmDialog } from "./data";
import { app } from "./state";
import { $, dmy, errText, esc, FUNDS, isWeekly, MA_CS, money, nd, remember, stepper, toast } from "./util";

// ---------- chờ giải chi ----------

export async function renderCho(): Promise<void> {
  // This fund's groups. Old "chờ giải chi" rows of a daily fund stay with Quỹ nóng, as before.
  const groups = (await api.refunds()).filter((g) => g.fund === app.mode || (app.mode === "q5" && !isWeekly(g.fund)));
  const total = groups.reduce((s, g) => s + g.total, 0);
  const count = groups.reduce((s, g) => s + g.rows.length, 0);
  $("choSummary").textContent = groups.length
    ? groups.length + " khoản giải chi (" + count + " dòng chi) · tổng " + money(total) + " đang chờ"
    : "Không có khoản nào đang chờ giải chi.";
  $("choBody").innerHTML = groups.length ? groups.map((g, gi) =>
    '<tr class="weekrow"><td colspan="3"><b>' + esc(g.label) + '</b> <span class="small muted">· ' + g.rows.length + " dòng chi" +
    (g.fund && g.fund !== app.mode ? " · " + esc(FUNDS[g.fund]) : "") + "</span></td>" +
    '<td class="r"><b>' + money(g.total) + "</b></td><td></td>" +
    '<td><label class="check"><input type="checkbox" class="cho-tick" data-group="' + gi + '"> Giải chi</label></td></tr>' +
    g.rows.map(({ t, steps }) =>
      '<tr data-id="' + esc(remember(t)) + '"><td class="num" style="padding-left:22px">' + dmy(t.date) + '</td><td class="small">' + esc(t.fund ? FUNDS[t.fund] : "") + "</td><td>" + nd(t) +
      (t.danhmuc ? '<div class="small muted">' + esc(t.danhmuc) + "</div>" : "") + stepper(steps) + "</td>" +
      '<td class="r">' + money(t.amount) + "</td><td>" + esc(t.nguoigd) + "</td><td></td></tr>").join("")
  ).join("") : '<tr><td colspan="6"><div class="empty"><strong>Không có khoản chờ</strong>Mỗi khoản chi của quỹ này sẽ hiện ở đây cho đến khi giải chi.</div></td></tr>';
  shownGroups = groups;
}

let shownGroups: RefundGroup[] = [];

/** Tick "Giải chi" on a group: Rust writes one THU for the group total and marks every chi, in one transaction. */
async function onTick(e: Event): Promise<void> {
  const cb = e.target as HTMLInputElement;
  if (!cb.classList.contains("cho-tick")) return;
  const g = shownGroups[Number(cb.dataset.group)];
  // Ask first, and check the group is still the same: a fast double click could otherwise tick the next group after a redraw.
  const fresh = await api.refunds();
  if (!g || !fresh.some((x) => x.label === g.label && x.ids.join() === g.ids.join())) {
    cb.checked = false;
    toast("Khoản giải chi này đã thay đổi. Danh sách được tải lại.");
    await app.refresh();
    return;
  }
  const ok = await confirmDialog("Giải chi",
    "<p style='margin:0'>Ghi <b>THU " + money(g.total) + "</b> vào <b>" + esc(g.fund ? FUNDS[g.fund] : "") +
    "</b>, ngày hôm nay, nội dung “Giải chi " + esc(g.label) + "” (" + g.rows.length + " dòng chi)?</p>", "Giải chi");
  if (!ok) { cb.checked = false; return; }
  cb.disabled = true;
  try {
    const thu = await api.refundGroup(g.ids);
    toast("Đã giải chi, tiền về được ghi vào " + (thu.fund ? FUNDS[thu.fund] : ""));
  } catch (err) {
    cb.checked = false;
    toast(errText(err));
  }
  await app.refresh();
}

// ---------- theo tuần ----------

const openWeeks: Record<string, boolean> = {};
let showDoneWeeks = false;

function itemRow(x: WeekItem): string {
  const t = x.t;
  return '<tr data-id="' + esc(remember(t)) + '"><td class="num small" style="padding:6px 8px 6px 0;white-space:nowrap">' + dmy(t.date) + "</td>" +
    '<td style="padding:6px 8px">' + nd(t) + "</td>" +
    '<td class="small muted" style="padding:6px 8px">' + esc(t.nguoigd) + "</td>" +
    '<td class="out num" style="padding:6px 0 6px 8px;text-align:right;white-space:nowrap">' + money(-x.e) + "</td>" +
    '<td style="padding:6px 0 6px 8px">' + (t.hoso ? "✓" : '<span class="tag">Chưa</span>') + "</td></tr>";
}

function weekCard(w: Week): string {
  const open = !!openWeeks[w.key];
  const hasOut = w.outs > 0;
  const head = '<div class="row spread" style="align-items:flex-start">' +
    '<div style="min-width:0"><div class="label">Chi - ' + esc(MA_CS) + "</div>" +
    '<div style="font-weight:600;font-size:16px;margin-top:4px">' + esc(w.range) + "</div></div>" +
    '<div class="kv" style="margin-top:0;grid-template-columns:auto auto">' +
    '<span>Thu</span><span class="in">' + money(w.thu) + "</span>" +
    '<span>Chi</span><span class="out">' + money(w.chi) + "</span>" +
    "<span>Tồn quỹ cuối tuần</span><span>" + money(w.end) + "</span>" +
    '<span>Chưa làm hồ sơ</span><span class="out">' + money(w.unpaid) + "</span>" +
    "<span>Chi / tồn quỹ</span><span>" + (w.chiPct != null ? w.chiPct + "%" : "—") + "</span></div></div>";
  const cats = w.cats.map((g) => {
    const n = g.items.length;
    return '<div style="border:1px solid var(--line);border-radius:8px;padding:12px;margin-top:12px">' +
      '<div class="row spread"><div><b>' + esc(MA_CS + " - " + g.cat) + "</b></div>" +
      '<div class="out num">' + money(g.sum) + " · " + n + " khoản</div></div>" +
      '<label class="check"><input type="checkbox" data-act="hoso" data-key="' + esc(w.key) + '" data-cat="' + esc(g.cat) + '"' +
      (g.done === n ? " checked" : "") + '> Đã làm hồ sơ mục này <span class="muted">(' + g.done + "/" + n + ")</span></label>" +
      '<div style="overflow-x:auto;margin-top:6px"><table style="width:100%;min-width:460px;border-collapse:collapse"><tbody>' +
      g.items.map(itemRow).join("") + "</tbody></table></div></div>";
  }).join("");
  const foot = '<div class="row spread" style="margin-top:12px">' +
    '<label class="check"><input type="checkbox" data-act="hoso" data-key="' + esc(w.key) + '"' +
    (w.isDone ? " checked" : "") + (hasOut ? "" : " disabled") + '> Đã làm hồ sơ cả tuần <span class="muted">(' + w.done + "/" + w.outs + ")</span></label>" +
    '<button class="btn" type="button" data-act="detail" data-key="' + esc(w.key) + '">' + (open ? "Ẩn chi tiết" : "Chi tiết") + "</button></div>";
  let table = "";
  if (open) {
    table = '<div class="table-wrap" style="margin-top:12px"><table style="min-width:640px"><thead><tr>' +
      '<th>Ngày</th><th>Nội dung</th><th>Người GD</th><th class="r">Thu</th><th class="r">Chi</th><th>Hồ sơ</th><th class="r">Tồn</th>' +
      "</tr></thead><tbody>" + w.items.map((x) => {
        const t = x.t;
        const sub = t.type === "chuyen"
          ? (x.e > 0 ? "Nhận từ " + FUNDS[t.from!] : "Chuyển sang " + FUNDS[t.to!])
          : t.danhmuc;
        return '<tr data-id="' + esc(remember(t)) + '"><td class="num">' + dmy(t.date) + "</td>" +
          "<td>" + nd(t) + '<div class="small muted">' + esc(sub) + "</div></td>" +
          "<td>" + esc(t.nguoigd) + "</td>" +
          '<td class="r in">' + (x.e > 0 ? money(x.e) : "") + "</td>" +
          '<td class="r out">' + (x.e < 0 ? money(-x.e) : "") + "</td>" +
          "<td>" + (x.e < 0 ? (t.hoso ? "✓" : '<span class="tag">Chưa</span>') : "") + "</td>" +
          '<td class="r">' + money(x.bal) + "</td></tr>";
      }).join("") + "</tbody></table></div>";
  }
  return '<article class="card">' + head + cats + foot + table + "</article>";
}

export async function renderTuan(): Promise<void> {
  const list = $("tuanList");
  const v = await api.weeks(app.mode!);
  if (!v.hasCfg) {
    $("tuanSummary").textContent = "Chưa có số dư đầu cho " + FUNDS[app.mode!] + ". Nhập ở mục “Số dư đầu”.";
    list.innerHTML = "";
    return;
  }
  if (!v.weeks.length) {
    $("tuanSummary").textContent = "Chưa có giao dịch nào của " + FUNDS[app.mode!] + ".";
    list.innerHTML = '<div class="card empty"><strong>Chưa có tuần nào</strong>Các khoản thu chi của quỹ sẽ tự gom theo tuần.</div>';
    return;
  }
  const pendingW = v.weeks.filter((w) => !w.isDone);
  const doneW = v.weeks.filter((w) => w.isDone);
  $("tuanSummary").textContent = pendingW.length + " tuần đang chờ làm hồ sơ · " + doneW.length + " tuần đã xong";
  let html = pendingW.length
    ? pendingW.map(weekCard).join("")
    : '<div class="card empty"><strong>Không còn tuần nào chờ làm hồ sơ</strong>Các tuần đã xong nằm ở mục bên dưới.</div>';
  if (doneW.length) {
    html += '<div class="row"><button class="btn" type="button" data-act="toggle-done">' +
      (showDoneWeeks ? "Ẩn" : "Xem") + " các tuần đã làm hồ sơ xong (" + doneW.length + ")</button></div>";
    if (showDoneWeeks) html += doneW.map(weekCard).join("");
  }
  list.innerHTML = html;
}

function onTuanClick(e: Event): boolean {
  const t = (e.target as HTMLElement).closest<HTMLElement>("[data-act]");
  if (!t) return false;
  if (t.dataset.act === "detail") {
    openWeeks[t.dataset.key!] = !openWeeks[t.dataset.key!];
    void renderTuan();
    return true;
  }
  if (t.dataset.act === "toggle-done") {
    showDoneWeeks = !showDoneWeeks;
    void renderTuan();
    return true;
  }
  return t.dataset.act === "hoso";
}

/** Tick a week or one category in it: every money-out line in scope gets hồ sơ = ticked state, in one transaction. */
async function onTuanChange(e: Event): Promise<void> {
  const cb = e.target as HTMLInputElement;
  if (cb.dataset.act !== "hoso") return;
  cb.disabled = true;
  try {
    await api.setWeekHoso(app.mode!, cb.dataset.key!, cb.dataset.cat ?? null, cb.checked);
    toast(cb.checked ? "Đã đánh dấu hồ sơ" : "Đã bỏ đánh dấu hồ sơ");
  } catch (err) {
    toast(errText(err));
  }
  await app.refresh();
}

// ---------- mua ngoài ----------

let maWeekKey = "";
let maCurrent: { title: string; note: string; total: number; rows: (string | number)[][] } | null = null;

export async function renderMuaNgoai(): Promise<void> {
  const weeks: MuaNgoaiWeek[] = await api.muaNgoai(app.mode!);
  if (!weeks.length) {
    $("maWeek").innerHTML = "";
    $("maNote").textContent = "Chưa có khoản mua ngoài nào của " + FUNDS[app.mode!] + ".";
    $("maTitle").textContent = "";
    $("maBody").innerHTML = "";
    maCurrent = null;
    return;
  }
  if (!weeks.some((w) => w.key === maWeekKey)) maWeekKey = weeks[0].key;
  $("maWeek").innerHTML = weeks.map((w) =>
    '<option value="' + esc(w.key) + '"' + (w.key === maWeekKey ? " selected" : "") + ">" + esc(w.range) + "</option>").join("");
  const w = weeks.find((x) => x.key === maWeekKey)!;
  const unit = (t: { dongia: number | null; amount: number }) => (t.dongia != null ? t.dongia : t.amount);
  const title = "CHI TIẾT CÁC KHOẢN MUA NGOÀI (HÀNG HÓA) · " + MA_CS + " · " + w.range;
  const note = w.items.length + " khoản · tổng " + money(w.total) + " · đã làm hồ sơ " + w.hosoDone + "/" + w.items.length;
  $("maTitle").textContent = title;
  $("maNote").textContent = note;
  maCurrent = {
    title, note, total: w.total,
    rows: w.items.map((t) => [dmy(t.date), t.noidung, t.qty || 1, t.dvt, money(unit(t)), money(t.amount)]),
  };
  $("maBody").innerHTML = w.items.map((t) =>
    '<tr data-id="' + esc(remember(t)) + '"><td class="num">' + dmy(t.date) + "</td><td>" + nd(t) + "</td>" +
    '<td class="r">' + (t.qty || 1) + "</td><td>" + esc(t.dvt) + "</td>" +
    '<td class="r">' + money(unit(t)) + '</td><td class="r"><b>' + money(t.amount) + "</b></td></tr>").join("") +
    '<tr><td colspan="5" class="r"><b>Tổng cộng</b></td><td class="r"><b>' + money(w.total) + "</b></td></tr>";
}

function fitText(ctx: CanvasRenderingContext2D, text: string, maxW: number): string {
  if (ctx.measureText(text).width <= maxW) return text;
  let t = text;
  while (t.length > 1 && ctx.measureText(t + "…").width > maxW) t = t.slice(0, -1);
  return t + "…";
}

/** Draw the table as a PNG from the same data, so it can be copied or saved. Same layout as the HTML. */
function buildMuaCanvas(): HTMLCanvasElement {
  const d = maCurrent || { title: "", note: "", rows: [], total: 0 };
  const widths = [96, 280, 84, 104, 120, 130];
  const heads = ["Ngày", "Tên hàng hóa", "Số lượng", "Đơn vị tính", "Đơn giá", "Thành tiền"];
  const rightCols = [2, 4, 5];
  const rowH = 34, pad = 20, lead = 64, k = 2;
  const W = pad * 2 + widths.reduce((a, b) => a + b, 0);
  const H = pad + lead + rowH * (d.rows.length + 2) + pad;
  const cv = document.createElement("canvas");
  cv.width = W * k;
  cv.height = H * k;
  const ctx = cv.getContext("2d")!;
  ctx.scale(k, k);
  const font = '13px "Be Vietnam Pro", system-ui, sans-serif';
  ctx.fillStyle = "#ffffff";
  ctx.fillRect(0, 0, W, H);
  ctx.textBaseline = "middle";
  ctx.fillStyle = "#18202b";
  ctx.font = 'bold 16px "Be Vietnam Pro", system-ui, sans-serif';
  ctx.fillText(fitText(ctx, d.title, W - pad * 2), pad, pad + 14);
  ctx.font = '12px "Be Vietnam Pro", system-ui, sans-serif';
  ctx.fillStyle = "#5f6b7a";
  ctx.fillText(fitText(ctx, d.note, W - pad * 2), pad, pad + 38);
  const drawRow = (y: number, cells: (string | number)[], bold: boolean, bg: string | null) => {
    if (bg) { ctx.fillStyle = bg; ctx.fillRect(pad, y, W - pad * 2, rowH); }
    ctx.font = (bold ? "bold " : "") + font;
    ctx.fillStyle = "#18202b";
    let x = pad;
    cells.forEach((c, i) => {
      const right = rightCols.includes(i);
      ctx.textAlign = right ? "right" : "left";
      ctx.fillText(fitText(ctx, String(c ?? ""), widths[i] - 12), right ? x + widths[i] - 6 : x + 6, y + rowH / 2);
      x += widths[i];
    });
    ctx.textAlign = "left";
    ctx.strokeStyle = "#dde3ea";
    ctx.beginPath();
    ctx.moveTo(pad, y + rowH - 0.5);
    ctx.lineTo(W - pad, y + rowH - 0.5);
    ctx.stroke();
  };
  const top = pad + lead;
  drawRow(top, heads, true, "#eef2f5");
  d.rows.forEach((r, i) => drawRow(top + rowH * (i + 1), r, false, null));
  drawRow(top + rowH * (d.rows.length + 1), ["", "", "", "", "Tổng cộng", money(d.total)], true, null);
  return cv;
}

function pngBlob(): Promise<Blob | null> {
  return new Promise((res) => buildMuaCanvas().toBlob(res, "image/png"));
}

async function copyMuaNgoaiImage(): Promise<void> {
  if (!maCurrent) { toast("Chưa có danh sách để copy."); return; }
  const blob = await pngBlob();
  if (!blob) { toast("Không tạo được hình."); return; }
  try {
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
    toast("Đã copy hình. Dán vào nơi cần gửi.");
  } catch {
    toast("Máy này chưa cho copy hình. Bấm “Lưu hình PNG”.");
  }
}

async function saveMuaNgoaiImage(): Promise<void> {
  if (!maCurrent) { toast("Chưa có danh sách để lưu."); return; }
  const path = await save({ defaultPath: "mua-ngoai-" + maWeekKey + ".png", filters: [{ name: "Hình PNG", extensions: ["png"] }] });
  if (!path) return;
  const blob = await pngBlob();
  if (!blob) { toast("Không tạo được hình."); return; }
  try {
    await api.savePng(path, Array.from(new Uint8Array(await blob.arrayBuffer())));
    toast("Đã lưu hình.");
  } catch (e) {
    toast(errText(e));
  }
}

export function wireWeeks(onRowClick: (e: Event) => void): void {
  $("choBody").addEventListener("change", (e) => void onTick(e));
  $("choBody").addEventListener("click", (e) => {
    if (!(e.target as HTMLElement).closest("label")) onRowClick(e);
  });
  $("tuanList").addEventListener("click", (e) => {
    if (!onTuanClick(e) && !(e.target as HTMLElement).closest("label")) onRowClick(e);
  });
  $("tuanList").addEventListener("change", (e) => void onTuanChange(e));
  $("maWeek").addEventListener("change", (e) => {
    maWeekKey = (e.target as HTMLSelectElement).value;
    void renderMuaNgoai();
  });
  $("maBody").addEventListener("click", onRowClick);
  $("btnMaCopy").addEventListener("click", () => void copyMuaNgoaiImage());
  $("btnMaSave").addEventListener("click", () => void saveMuaNgoaiImage());
}
