// Weekly-fund screens: Hồ sơ theo tuần, Quản lý mục (with giải chi), and the Mua ngoài table (with PNG copy/save).
import { save } from "@tauri-apps/plugin-dialog";
import { api, type RefundGroup, type Tx, type Week, type WeekItem } from "./api";
import { confirmDialog } from "./data";
import { fillCategories } from "./entry";
import { resetCatDraft } from "./settings";
import { app } from "./state";
import { $, dmy, errText, esc, FUNDS, groupName, hosoTag, isWeekly, MA_CS, money, nd, remember, toast } from "./util";

// ---------- giải chi (inside a mục) ----------

/** Rows of giải chi groups, each with its "Giải chi" tick. The group line already names the mục, so rows show only what differs. */
function groupRows(groups: RefundGroup[]): string {
  return groups.map((g, gi) =>
    '<tr class="weekrow"><td colspan="2"><b>' + esc(g.label) + '</b> <span class="small muted">· ' + g.rows.length + " dòng chi" +
    (g.fund && g.fund !== app.mode ? " · " + esc(FUNDS[g.fund]) : "") + "</span></td>" +
    '<td class="r"><b>' + money(g.total) + "</b></td><td></td>" +
    '<td><label class="check"><input type="checkbox" class="cho-tick" data-group="' + gi + '"> Giải chi</label></td></tr>' +
    g.rows.map(({ t }) =>
      '<tr data-id="' + esc(remember(t)) + '"><td class="num" style="padding-left:22px">' + dmy(t.date) + "</td><td>" + nd(t) + "</td>" +
      '<td class="r">' + money(t.amount) + "</td><td>" + esc(t.nguoigd) + "</td><td>" + hosoTag(t) + "</td></tr>").join("")
  ).join("");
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
    "</b>, nội dung “Giải chi " + esc(g.label) + "” (" + g.rows.length + " dòng chi).</p>" +
    '<label class="field" style="margin-top:12px;max-width:220px"><span>Ngày giải chi (ngày tiền về)</span><input type="date" id="gcDate" value="' + esc(app.today) + '"></label>' +
    '<p class="small muted" style="margin:6px 0 0">Sổ quỹ ghi dòng THU vào đúng ngày này.</p>', "Giải chi");
  const date = $<HTMLInputElement>("gcDate").value;
  if (!ok) { cb.checked = false; return; }
  cb.disabled = true;
  try {
    const thu = await api.refundGroup(g.ids, date);
    toast("Đã giải chi ngày " + dmy(thu.date) + ", tiền về được ghi vào " + (thu.fund ? FUNDS[thu.fund] : ""));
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

// ---------- quản lý mục ----------

type MucFilter = "all" | "hoso" | "hsdone" | "cho" | "done";
let mucFilter: MucFilter = "all";
const MUC_CHIPS: [MucFilter, string][] = [
  ["all", "Tất cả"], ["hoso", "Chưa làm hồ sơ"], ["hsdone", "Đã làm hồ sơ"], ["cho", "Chờ giải chi"], ["done", "Đã giải chi"],
];

/** Mục of the open fund: the stored ones, then the fund's own (everything else). */
const mucNames = () => [...app.muc, FUNDS[app.mode!]];

/** Sidebar tree under the weekly fund, with the number of chi still waiting in each mục. */
export async function renderMucTree(): Promise<void> {
  const groups = (await api.refunds()).filter((g) => g.fund === app.mode);
  $("mucList").innerHTML = mucNames().map((name, i) => {
    const n = groups.filter((g) => g.name === name).reduce((s, g) => s + g.rows.length, 0);
    return '<button class="tab tree-item tc' + (i % 6) + '" role="tab" type="button" data-tab="muc" data-muc="' + esc(name) + '">' +
      '<span class="tree-dot" aria-hidden="true"></span><span class="tree-name">' + esc(name) + "</span>" +
      (n ? '<span class="tree-count" title="Khoản chờ giải chi">' + n + "</span>" : "") + "</button>";
  }).join("") + '<button class="tab tree-item tree-add" type="button" data-muc-add="1">+ Thêm mục</button>';
}

export async function renderMuc(): Promise<void> {
  const name = app.mucName;
  const own = name === FUNDS[app.mode!];
  $("btnMucDel").hidden = own;
  const [rows, all] = await Promise.all([api.mucRows(app.mode!, name), api.refunds()]);
  // Old "chờ giải chi" rows of a daily fund (before Quỹ cơ sở stopped waiting) stay payable under Quỹ nóng's own mục.
  const groups = all.filter((g) => (g.fund === app.mode && g.name === name) || (own && app.mode === "q5" && !isWeekly(g.fund)));
  const count: Record<MucFilter, number> = {
    all: rows.length,
    hoso: rows.filter((r) => !r.t.hoso).length,
    hsdone: rows.filter((r) => r.t.hoso).length,
    cho: rows.filter((r) => !r.t.daVe).length,
    done: rows.filter((r) => r.t.daVe).length,
  };
  $("mucChips").innerHTML = MUC_CHIPS.map(([k, label]) =>
    '<button class="chip chip-' + k + '" type="button" data-f="' + k + '" aria-pressed="' + (k === mucFilter) + '">' + label + " (" + count[k] + ")</button>").join("");
  $("mucSummary").textContent = groups.length
    ? groups.length + " khoản giải chi đang chờ · tổng " + money(groups.reduce((s, g) => s + g.total, 0))
    : "Không có khoản nào đang chờ giải chi.";
  const flat = (list: typeof rows, empty: string) => list.length ? list.map(({ t }) =>
    '<tr data-id="' + esc(remember(t)) + '"><td class="num">' + dmy(t.date) + "</td><td>" + nd(t) + "</td>" +
    '<td class="r">' + money(t.amount) + "</td><td>" + esc(t.nguoigd) + "</td><td>" +
    hosoTag(t) + (t.daVe ? ' <span class="tag" style="color:var(--in)">✓ Đã giải chi ' + dmy(t.daVe) + "</span>" : "") + "</td></tr>").join("")
    : '<tr><td colspan="5"><div class="empty"><strong>Không có khoản nào</strong>' + empty + "</div></td></tr>";
  const done = rows.filter((r) => r.t.daVe);
  let html = "";
  if (mucFilter === "hoso" || mucFilter === "hsdone") {
    // Chứng từ gathered by week, with one tick for the whole week of this mục.
    const want = mucFilter === "hsdone";
    const list = rows.filter((r) => r.t.hoso === want);
    const weeks = [...new Set(list.map((r) => r.week))];
    html = weeks.map((wk) => {
      const items = list.filter((r) => r.week === wk);
      const inWeek = rows.filter((r) => r.week === wk);
      const nDone = inWeek.filter((r) => r.t.hoso).length;
      return '<tr class="weekrow"><td colspan="2"><b>Tuần ' + weekRange(wk) + '</b> <span class="small muted">· ' + items.length + " khoản</span></td>" +
        '<td class="r"><b>' + money(items.reduce((s, r) => s + r.t.amount, 0)) + "</b></td><td></td>" +
        '<td><label class="check"><input type="checkbox" class="hs-tick" data-week="' + esc(wk) + '"' + (nDone === inWeek.length ? " checked" : "") +
        "> Đã làm hồ sơ tuần <span class=\"muted\">(" + nDone + "/" + inWeek.length + ")</span></label></td></tr>" + flat(items, "");
    }).join("") || flat([], want ? "Chưa có chứng từ nào đã làm hồ sơ." : "Mọi khoản chi của mục này đã làm hồ sơ.");
  }
  else if (mucFilter === "done") html = flat(done, "Chưa có khoản nào đã giải chi.");
  else {
    html = groups.length ? groupRows(groups) : flat([], "Không có khoản nào đang chờ giải chi.");
    if (mucFilter === "all" && done.length) {
      html += '<tr class="weekrow"><td colspan="5"><b>Đã giải chi</b> <span class="small muted">· ' + done.length + " dòng</span></td></tr>" + flat(done, "");
    }
  }
  $("mucBody").innerHTML = html;
  shownGroups = groups;
  await renderMucMa(name);
}

/** "21/12 - 27/12" from a week's Monday. */
function weekRange(monday: string): string {
  const d = new Date(monday + "T00:00:00");
  d.setDate(d.getDate() + 6);
  const sun = d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
  return dmy(monday).slice(0, 5) + " - " + dmy(sun).slice(0, 5);
}

/** "Đã làm hồ sơ tuần": Rust marks every chi of this mục in that week, in one transaction. */
async function onHosoTick(cb: HTMLInputElement): Promise<void> {
  cb.disabled = true;
  try {
    const n = await api.setMucWeekHoso(app.mode!, app.mucName, cb.dataset.week!, cb.checked);
    toast((cb.checked ? "Đã đánh dấu hồ sơ " : "Đã bỏ đánh dấu hồ sơ ") + n + " khoản tuần " + weekRange(cb.dataset.week!));
  } catch (e) {
    toast(errText(e));
  }
  await app.refresh();
}

let maWeek = "";

/** Every mục, gathered by week: pick a week, see its table, copy or save it as a picture (same table as in Sổ theo tuần). */
async function renderMucMa(name: string): Promise<void> {
  const box = $("mucMa");
  box.hidden = false;
  const weeks = (await api.weeks(app.mode!)).weeks
    .map((w) => ({ w, items: w.items.filter((x) => x.t.type === "chi" && groupName(x.t, app.muc) === name).map((x) => x.t) }))
    .filter((x) => x.items.length);
  if (!weeks.length) {
    box.innerHTML = '<div class="empty"><strong>Chưa có khoản chi nào trong mục ' + esc(name) + "</strong>Các khoản chi của mục sẽ tự gom theo tuần ở đây.</div>";
    return;
  }
  const cur = weeks.find((x) => x.w.key === maWeek) || weeks[0];
  maWeek = cur.w.key;
  box.innerHTML = '<label class="field" style="max-width:320px"><span>Tuần</span><select id="mucMaWeek">' +
    weeks.map((x) => '<option value="' + esc(x.w.key) + '"' + (x === cur ? " selected" : "") + ">" + esc(x.w.range) + "</option>").join("") +
    '</select></label><div style="margin-top:14px">' + maTable(cur.w.key, cur.w.range, cur.items, name) + "</div>";
}

/** Ask for a name and add the mục. A category with that name is added too, so the entry form can pick it. */
export async function addMuc(): Promise<string | null> {
  const ok = await confirmDialog("Thêm mục",
    '<label class="field"><span>Tên mục</span><input type="text" id="nmName" maxlength="60" placeholder="Ví dụ: Đồ cúng"></label>' +
    '<p class="small muted" style="margin:8px 0 0">Khoản chi có danh mục bắt đầu bằng tên này sẽ được giải chi riêng trong mục.</p>', "Thêm mục");
  const name = ok ? $<HTMLInputElement>("nmName").value.trim() : "";
  if (!name) return null;
  try {
    app.muc = await api.saveMuc([...app.muc, name]);
    if (!app.categories.some((c) => c.toLowerCase().startsWith(name.toLowerCase()))) {
      app.categories = await api.saveCategories([...app.categories, name]);
      resetCatDraft();
      fillCategories();
    }
    toast("Đã thêm mục " + name);
    return name;
  } catch (e) {
    toast(errText(e));
    return null;
  }
}

/** Remove the open mục. Its chi go back to the fund's own mục; nothing else changes. */
export async function deleteMuc(): Promise<boolean> {
  const name = app.mucName;
  const ok = await confirmDialog("Bỏ mục",
    "<p style='margin:0'>Bỏ mục <b>" + esc(name) + "</b>? Các khoản chi của mục này sẽ về mục " + esc(FUNDS[app.mode!]) +
    ". Danh mục và giao dịch không bị xóa.</p>", "Bỏ mục");
  if (!ok) return false;
  try {
    app.muc = await api.saveMuc(app.muc.filter((m) => m !== name));
    return true;
  } catch (e) {
    toast(errText(e));
    return false;
  }
}

// ---------- mua ngoài: bảng chi tiết trong Sổ theo tuần, copy / lưu thành hình ----------

interface MaData { key: string; title: string; note: string; total: number; rows: (string | number)[][] }
const maByWeek: Record<string, MaData> = {};
const unit = (t: Tx) => (t.dongia != null ? t.dongia : t.amount);

/** The Mua ngoài table of one week, as shown in "Chi tiết", with Copy hình / Lưu hình PNG. */
export function maTable(key: string, range: string, items: Tx[], muc = "Mua ngoài"): string {
  const total = items.reduce((s, t) => s + t.amount, 0);
  const goods = muc.toLowerCase().startsWith("mua ngoài");
  key = muc + " " + key;
  const d: MaData = {
    key, total,
    title: "CHI TIẾT CÁC KHOẢN " + muc.toUpperCase() + (goods ? " (HÀNG HÓA)" : "") + " · " + MA_CS + " · " + range,
    note: items.length + " khoản · tổng " + money(total) + " · đã làm hồ sơ " + items.filter((t) => t.hoso).length + "/" + items.length,
    rows: items.map((t) => [dmy(t.date), t.noidung, t.qty || 1, t.dvt, money(unit(t)), money(t.amount)]),
  };
  maByWeek[key] = d;
  return '<div class="ma-box"><div class="row spread"><div><div class="label">' + esc(d.title) + '</div><div class="small muted">' + esc(d.note) + "</div></div>" +
    '<div class="row"><button class="btn primary small" type="button" data-ma-copy="' + esc(key) + '">Copy hình</button>' +
    '<button class="btn small" type="button" data-ma-save="' + esc(key) + '">Lưu hình PNG</button></div></div>' +
    '<table style="margin-top:8px"><thead><tr><th>Ngày</th><th>Tên hàng hóa</th><th class="r">Số lượng</th><th>Đơn vị tính</th><th class="r">Đơn giá</th><th class="r">Thành tiền</th></tr></thead><tbody>' +
    items.map((t) => '<tr data-id="' + esc(remember(t)) + '"><td class="num">' + dmy(t.date) + "</td><td>" + nd(t) + "</td>" +
      '<td class="r">' + (t.qty || 1) + "</td><td>" + esc(t.dvt) + '</td><td class="r">' + money(unit(t)) + '</td><td class="r"><b>' + money(t.amount) + "</b></td></tr>").join("") +
    '<tr><td colspan="5" class="r"><b>Tổng cộng</b></td><td class="r"><b>' + money(total) + "</b></td></tr></tbody></table></div>";
}

/** Handle Copy hình / Lưu hình PNG inside the weekly book. True if the click was one of them. */
export function onMaClick(e: Event): boolean {
  const b = (e.target as HTMLElement).closest<HTMLElement>("[data-ma-copy],[data-ma-save]");
  if (!b) return false;
  const d = maByWeek[b.dataset.maCopy || b.dataset.maSave || ""];
  if (d) void (b.dataset.maCopy ? copyMuaNgoaiImage(d) : saveMuaNgoaiImage(d));
  return true;
}

function fitText(ctx: CanvasRenderingContext2D, text: string, maxW: number): string {
  if (ctx.measureText(text).width <= maxW) return text;
  let t = text;
  while (t.length > 1 && ctx.measureText(t + "…").width > maxW) t = t.slice(0, -1);
  return t + "…";
}

/** Draw the table as a PNG from the same data, so it can be copied or saved. Same layout as the HTML. */
function buildMuaCanvas(d: MaData): HTMLCanvasElement {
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

function pngBlob(d: MaData): Promise<Blob | null> {
  return new Promise((res) => buildMuaCanvas(d).toBlob(res, "image/png"));
}

async function copyMuaNgoaiImage(d: MaData): Promise<void> {
  const blob = await pngBlob(d);
  if (!blob) { toast("Không tạo được hình."); return; }
  try {
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
    toast("Đã copy hình. Dán vào nơi cần gửi.");
  } catch {
    toast("Máy này chưa cho copy hình. Bấm “Lưu hình PNG”.");
  }
}

async function saveMuaNgoaiImage(d: MaData): Promise<void> {
  const path = await save({ defaultPath: d.key.replace(/[\\/:*?"<>|]/g, "") + ".png", filters: [{ name: "Hình PNG", extensions: ["png"] }] });
  if (!path) return;
  const blob = await pngBlob(d);
  if (!blob) { toast("Không tạo được hình."); return; }
  try {
    await api.savePng(path, Array.from(new Uint8Array(await blob.arrayBuffer())));
    toast("Đã lưu hình.");
  } catch (e) {
    toast(errText(e));
  }
}

export function wireWeeks(onRowClick: (e: Event) => void): void {
  $("tuanList").addEventListener("click", (e) => {
    if (!onTuanClick(e) && !(e.target as HTMLElement).closest("label")) onRowClick(e);
  });
  $("tuanList").addEventListener("change", (e) => void onTuanChange(e));
  $("mucBody").addEventListener("change", (e) => {
    const cb = e.target as HTMLInputElement;
    if (cb.classList.contains("hs-tick")) void onHosoTick(cb);
    else void onTick(e);
  });
  $("mucBody").addEventListener("click", (e) => {
    if (!(e.target as HTMLElement).closest("label")) onRowClick(e);
  });
  $("mucMa").addEventListener("click", (e) => {
    if (!onMaClick(e)) onRowClick(e);
  });
  $("mucMa").addEventListener("change", (e) => {
    const sel = e.target as HTMLSelectElement;
    if (sel.id !== "mucMaWeek") return;
    maWeek = sel.value;
    void renderMuc();
  });
  $("mucChips").addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-f]");
    if (!b) return;
    mucFilter = b.dataset.f as MucFilter;
    void renderMuc();
  });
}
