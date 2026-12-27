// Entry point: tabs, Tổng quan, Sổ quỹ, and wiring of every screen.
import "@fontsource/be-vietnam-pro/400.css";
import "@fontsource/be-vietnam-pro/500.css";
import "@fontsource/be-vietnam-pro/600.css";
import "@fontsource/be-vietnam-pro/700.css";
import "./styles.css";
import { api, type Fund, type Tx, type Week } from "./api";
import { ensureLogin, logout, renderAccounts, renderHistory, wireAuth } from "./auth";
import { renderCount, wireCount } from "./count";
import { confirmDialog, exportSo, renderReport, wireData } from "./data";
import { fillCategories, openEntry, setEntryType, wireEntry } from "./entry";
import { renderSettings, wireSettings } from "./settings";
import { app } from "./state";
import {
  $, dm, dmy, errText, esc, fillFundSelects, fundDesc, FUNDS, groupName, hosoTag, isWeekly, money, nd, num, remember, setFunds, show,
  shown, signed, toast, waitTag,
} from "./util";
import { LOAN_CAT, renderLoanCard, renderLoans, wireLoans } from "./loans";
import { addMuc, deleteMuc, maTable, onMaClick, renderMuc, renderMucTree, renderTuan, wireWeeks } from "./weeks";

const TABS = ["tongquan", "so", "tuan", "muc", "theodoi", "muon", "lichsu", "dulieu", "kiem", "caidat"];

// ---------- tổng quan ----------

async function renderOverview(): Promise<void> {
  const o = await api.overview();
  // Only the picked fund's items; a transfer shows in both funds.
  const mine = (t: Tx) => !app.mode || t.fund === app.mode || t.from === app.mode || t.to === app.mode;
  // Quỹ cơ sở keeps no hồ sơ: only weekly funds are reminded of one.
  o.reminders = o.reminders.filter((r) => mine(r.t) && (r.kind !== "hoso" || isWeekly(r.t.fund)));
  o.recent = o.recent.filter(mine);
  // Each fund is its own cash flow: the overview shows the fund being worked on.
  $("fundCards").innerHTML = o.funds.filter((s) => !app.mode || s.fund === app.mode).map((s) => {
    const weekly = isWeekly(s.fund);
    const body = !s.cfg
      ? '<p class="muted small" style="margin:14px 0 0">Chưa có số dư đầu. Vào mục “Số dư đầu” để nhập.</p>'
      : '<div class="balance num">' + money(s.balance) + "</div>" +
        '<div class="small muted">Số dư tính từ ' + dmy(s.cfg.ngay) + "</div>" +
        '<div class="kv"><span>Thu tháng này</span><span class="in">' + money(s.month.thu) + "</span>" +
        '<span>Chi tháng này</span><span class="out">' + money(s.month.chi) + "</span>" +
        (weekly ? "<span>Chứng từ chưa làm hồ sơ</span><span>" + s.pendingHoso + " dòng</span>" : "") +
        (weekly || s.waitingCount ? "<span>Chờ giải chi</span><span>" + s.waitingCount + " khoản · " + money(s.waitingTotal) + "</span>" : "") + "</div>";
    return '<article class="card fund lane-' + (weekly ? "q5" : "qcs") + '"><div class="label">' + esc(FUNDS[s.fund]) + '</div><div class="small muted" style="margin-top:2px">' +
      fundDesc(s.fund) + "</div>" + body +
      '<div class="row" style="margin-top:14px"><button class="btn primary" type="button" data-flow-new="' + s.fund + '">+ Ghi thu chi</button>' +
      '<button class="btn" type="button" data-flow-open="' + s.fund + '">' + (weekly ? "Xem sổ theo tuần" : "Xem sổ thu chi") + "</button></div></article>";
  }).join("");

  document.getElementById("loanNote")?.remove();
  let loanNote = "";
  // The loan note is about Quỹ cơ sở and Quỹ nóng only.
  if (o.hasCfg && (app.mode === "qcs" || app.mode === "q5")) {
    if (o.netLoan > 0) loanNote = "Quỹ cơ sở đang mượn của Quỹ nóng: ";
    else if (o.netLoan < 0) loanNote = "Quỹ nóng đang mượn của Quỹ cơ sở: ";
  }
  if (loanNote) {
    const div = document.createElement("div");
    div.id = "loanNote";
    div.innerHTML = '<div class="note row spread" style="margin-top:14px"><span>' + loanNote + '<b class="num">' + money(Math.abs(o.netLoan)) + "</b></span>" +
      '<button class="btn small" type="button">Trả lại quỹ mượn</button></div>';
    div.querySelector("button")!.addEventListener("click", () => void repayLoan(Math.abs(o.netLoan)));
    $("fundCards").after(div);
  }

  $("recent").innerHTML = !o.recent.length
    ? '<div class="empty"><strong>Chưa có giao dịch nào</strong>Bấm “+ Ghi giao dịch” để ghi khoản thu hoặc chi đầu tiên.</div>'
    : '<div class="table-wrap" style="margin-top:0"><table style="min-width:600px"><thead><tr><th>Ngày</th><th>Nội dung</th><th>Quỹ</th><th class="r">Số tiền</th></tr></thead><tbody>' +
      o.recent.map((t) => {
        const sign = t.type === "chi" ? "out" : t.type === "thu" ? "in" : "";
        const fundLabel = t.type === "chuyen" ? FUNDS[t.from!] + " → " + FUNDS[t.to!] : FUNDS[t.fund!];
        const amt = (t.type === "chi" ? "−" : t.type === "thu" ? "+" : "") + num(t.amount);
        return '<tr data-id="' + esc(remember(t)) + '"><td class="num">' + dmy(t.date) + "</td><td>" + nd(t) + '</td><td class="small">' +
          esc(fundLabel) + '</td><td class="r ' + sign + '">' + amt + "</td></tr>";
      }).join("") + "</tbody></table></div>";

  const card = $("remindCard");
  card.hidden = !o.reminders.length;
  card.innerHTML = !o.reminders.length ? "" : '<div class="label">Nhắc nhở</div>' +
    '<div style="font-weight:700;margin-top:4px">' + o.reminders.length + " khoản cần theo dõi</div>" +
    '<div class="table-wrap" style="margin-top:10px"><table style="min-width:560px"><thead><tr>' +
    '<th>Việc cần làm</th><th>Khoản</th><th class="r">Số tiền</th><th class="r">Đã chờ</th></tr></thead><tbody>' +
    o.reminders.map((r) => {
      const t = r.t;
      const what = r.kind === "hoso" ? "Chưa làm chứng từ" : "Công ty chưa chi";
      return '<tr data-id="' + esc(remember(t)) + '"><td><span class="tag ' + (r.kind === "hoso" ? "" : "chuyen") + '">' + what + "</span></td>" +
        "<td>" + nd(t) + '<div class="small muted">' + esc(t.fund ? FUNDS[t.fund] : "") + " · " + dmy(t.date) + "</div></td>" +
        '<td class="r out">' + money(t.amount) + '</td><td class="r">' + r.days + " ngày</td></tr>";
    }).join("") + "</tbody></table></div>";
}

/** Trả lại quỹ mượn: all of it, or the amount typed. Rust checks it is not more than what is owed. */
async function repayLoan(owed: number): Promise<void> {
  const asked = confirmDialog("Trả lại quỹ mượn",
    '<label class="field"><span>Số tiền trả (đ)</span><input type="number" id="rlAmount" inputmode="numeric" min="1" step="1000" value="' + owed + '"></label>' +
    '<div class="row spread" style="margin-top:8px"><span class="small muted">Đang mượn ' + money(owed) + '. Để nguyên là trả hết.</span>' +
    '<button class="btn small" type="button" id="rlAll">Trả hết</button></div>', "Trả");
  // The dialog body is drawn by now; the Trả hết button goes away with it, so its listener needs no removal.
  $("rlAll").addEventListener("click", () => { $<HTMLInputElement>("rlAmount").value = String(owed); });
  if (!(await asked)) return;
  const amount = Math.round(Number($<HTMLInputElement>("rlAmount").value));
  try {
    const t = await api.repayLoan(amount);
    toast("Đã ghi " + t.noidung.toLowerCase() + " " + money(t.amount) + ": " + FUNDS[t.from!] + " → " + FUNDS[t.to!]);
  } catch (e) {
    toast(errText(e));
  }
  await app.refresh();
}

// ---------- sổ quỹ ----------

const ledgerOpen: Record<string, boolean> = {};
const month = () => $<HTMLInputElement>("ledgerMonth").value;

function statBlock(label: string, value: string, cls: string): string {
  return '<div style="min-width:120px"><div class="label">' + label + "</div>" +
    '<div class="num ' + cls + '" style="font-size:16px;font-weight:700;margin-top:2px">' + value + "</div></div>";
}

async function renderLedger(): Promise<void> {
  const f = app.mode!;
  show("ledgerQWrap", !isWeekly(f));
  if (isWeekly(f)) return renderLedgerWeeks();
  $("ledgerTitle").textContent = "Sổ " + FUNDS[f] + " · thu chi hằng ngày";
  $("ledgerHead").innerHTML = "<th>Ngày</th><th>Nội dung</th><th class='r'>Thu</th><th class='r'>Chi</th><th class='r'>Số tiền</th><th>Người giao dịch</th><th>Ghi chú</th>";
  const m = month();
  const l = await api.ledger(f, m, $<HTMLInputElement>("ledgerQ").value);
  if (l.hasCfg) {
    const scope = m ? " trong tháng" : "";
    $("ledgerSummary").textContent = m ? "Tháng " + m.split("-").reverse().join("/") : "Toàn bộ thời gian theo dõi";
    $("ledgerStats").innerHTML = statBlock("Số dư đầu", money(l.opening), "") + statBlock("Thu" + scope, money(l.thu), "in") +
      statBlock("Chi" + scope, money(l.chi), "out") + statBlock("Số dư hiện tại", money(l.balance), "");
  } else {
    $("ledgerStats").innerHTML = "";
    $("ledgerSummary").textContent = "Chưa có số dư đầu cho " + FUNDS[f] + ". Nhập ở mục “Số dư đầu”.";
  }
  if (!l.rows.length) {
    $("ledgerBody").innerHTML = '<tr><td colspan="7"><div class="empty"><strong>Không có dòng nào</strong>' +
      (l.hasCfg ? "Thử bỏ bớt bộ lọc tháng hoặc từ khóa, hoặc bấm “+ Ghi giao dịch”." : "Nhập số dư đầu trước.") + "</div></td></tr>";
    return;
  }
  $("ledgerBody").innerHTML = l.rows.map(({ t, e, sub, waiting }) =>
    '<tr data-id="' + esc(remember(t)) + '">' +
    '<td class="num">' + dmy(t.date) + "</td>" +
    "<td>" + nd(t) + '<div class="small muted">' + esc(sub) + "</div></td>" +
    '<td class="r in">' + (e > 0 ? money(e) : "") + "</td>" +
    '<td class="r out">' + (e < 0 ? money(-e) : "") + "</td>" +
    '<td class="r ' + (e >= 0 ? "in" : "out") + '"><b>' + signed(e) + "</b></td>" +
    "<td>" + esc(t.nguoigd) + "</td>" +
    "<td>" + waitTag(waiting) + (t.ghichu ? '<div class="small muted">' + esc(t.ghichu) + "</div>" : "") + "</td></tr>"
  ).join("");
}

/** Quỹ nóng by week: one row per week; "Chi tiết" opens money out and money in with their lines. */
async function renderLedgerWeeks(): Promise<void> {
  const f = app.mode!;
  $("ledgerTitle").textContent = "Sổ " + FUNDS[f] + " · gom theo tuần";
  $("ledgerStats").innerHTML = "";
  const m = month();
  const v = await api.weeks(f);
  const weeks = v.weeks.filter((w: Week) => !m || w.items.some((x) => x.t.date.slice(0, 7) === m));
  const totThu = weeks.reduce((s, w) => s + w.thu, 0);
  const totChi = weeks.reduce((s, w) => s + w.chi, 0);
  $("ledgerSummary").textContent = !v.hasCfg ? "Chưa có số dư đầu cho " + FUNDS[f] + ". Nhập ở mục “Số dư đầu”."
    : weeks.length
      ? weeks.length + " tuần · tổng thu " + money(totThu) + " · tổng chi " + money(totChi) + " · số dư hiện tại " + money(v.balance) + " · tick “Chi tiết” để xem từng khoản"
      : "Chưa có tuần nào trong bộ lọc.";
  $("ledgerHead").innerHTML = "<th>Ngày</th><th>Nội dung</th><th class='r'>Thu</th><th class='r'>Chi</th><th class='r'>Số tiền</th><th>Người GD</th><th>Ghi chú</th><th></th>";
  const rows: string[] = [];
  for (const w of weeks) {
    const open = !!ledgerOpen[w.key];
    // Each week gives one line per mục (same split as giải chi, Rust calc::group_name), then money in.
    // Khoản mượn rows (danh mục LOAN_CAT) are not giải chi: they get their own line, without hồ sơ.
    const outs = w.items.filter((x) => x.e < 0 && x.t.danhmuc !== LOAN_CAT);
    const branches = [
      ...[...app.muc, FUNDS[f]].map((cat) => ({ cat, cls: "out", items: outs.filter((x) => (x.t.type === "chi" ? groupName(x.t, app.muc) : FUNDS[f]) === cat) })),
      { cat: LOAN_CAT, cls: "out", items: w.items.filter((x) => x.e < 0 && x.t.danhmuc === LOAN_CAT) },
      { cat: "Thu", cls: "in", items: w.items.filter((x) => x.e > 0) },
    ];
    const span = (items: { t: Tx }[]) => {
      const d = items.map((x) => x.t.date).sort();
      return d[0] === d[d.length - 1] ? dm(d[0]) : dm(d[0]) + " - " + dm(d[d.length - 1]);
    };
    const doneTag = (items: { t: Tx }[]) => {
      if (items[0].t.danhmuc === LOAN_CAT) return "";
      const done = items.filter((x) => x.t.hoso).length;
      return done === items.length ? '<span class="tag" style="color:var(--in)">✓ Đã làm hồ sơ</span>'
        : '<span class="tag chuyen">' + done + "/" + items.length + " hồ sơ</span>";
    };
    // The closed week names each mục with its days and hồ sơ, so it reads without opening.
    const note = branches.filter((br) => br.cls === "out" && br.items.length).map((br) =>
      '<div class="wk-note"><span>' + esc(br.cat + " " + span(br.items)) + "</span> " + doneTag(br.items) + "</div>").join("");
    rows.push('<tr class="weekrow"><td class="num"><b>' + dmy(w.endDate) + "</b></td>" +
      "<td><b>" + esc("Tuần " + dm(w.key) + " - " + dm(w.endDate)) + '</b> <span class="small muted">· ' + w.items.length + " khoản</span></td>" +
      '<td class="r in">' + (w.thu ? money(w.thu) : "") + "</td>" +
      '<td class="r out">' + (w.chi ? money(w.chi) : "") + "</td>" +
      '<td class="r ' + (w.thu - w.chi >= 0 ? "in" : "out") + '"><b>' + signed(w.thu - w.chi) + "</b></td>" +
      "<td></td><td>" + note + "</td>" +
      '<td><label class="check nowrap"><input type="checkbox" data-ledger-week="' + esc(w.key) + '"' + (open ? " checked" : "") + "> Chi tiết</label></td></tr>");
    // Closed weeks stay one line; "Chi tiết" opens the mục lines and their khoản.
    if (!open) continue;
    for (const br of branches) {
      if (!br.items.length) continue;
      const sum = br.items.reduce((s, x) => s + Math.abs(x.e), 0);
      const range = span(br.items);
      const cnote = br.cls === "in" ? "" : doneTag(br.items);
      rows.push('<tr class="catrow"><td></td>' +
        '<td style="padding-left:22px">' + esc(br.cat + " ngày " + range) + ' <span class="small muted">· ' + br.items.length + " khoản</span></td>" +
        '<td class="r in">' + (br.cls === "in" ? money(sum) : "") + "</td>" +
        '<td class="r out">' + (br.cls === "out" ? money(sum) : "") + "</td>" +
        '<td class="r ' + br.cls + '"><b>' + signed(br.cls === "in" ? sum : -sum) + "</b></td>" +
        "<td></td><td>" + cnote + "</td><td></td></tr>");
      // Mua ngoài opens as its goods table, ready to copy or save as a picture.
      if (br.cat.toLowerCase().startsWith("mua ngoài")) {
        rows.push('<tr class="ma-row"><td colspan="8">' + maTable(w.key, range, br.items.map((x) => x.t)) + "</td></tr>");
        continue;
      }
      for (const x of br.items) {
        const t = x.t;
        rows.push('<tr data-id="' + esc(remember(t)) + '"' + (x.e < 0 && !t.hoso ? ' class="pending"' : "") + ">" +
          '<td class="num" style="padding-left:40px">' + dmy(t.date) + "</td>" +
          "<td>" + nd(t) + "</td>" +
          '<td class="r in">' + (x.e > 0 ? money(x.e) : "") + "</td>" +
          '<td class="r out">' + (x.e < 0 ? money(-x.e) : "") + "</td>" +
          '<td class="r ' + (x.e >= 0 ? "in" : "out") + '"><b>' + signed(x.e) + "</b></td>" +
          "<td>" + esc(t.nguoigd) + "</td><td>" + esc(t.ghichu) + "</td>" +
          "<td>" + (x.e < 0 && t.danhmuc !== LOAN_CAT ? hosoTag(t) : "") + "</td></tr>");
      }
    }
  }
  $("ledgerBody").innerHTML = rows.length ? rows.join("")
    : '<tr><td colspan="8"><div class="empty"><strong>Không có tuần nào khớp bộ lọc</strong>Thử bỏ bớt bộ lọc tháng.</div></td></tr>';
}

// ---------- tabs and refresh ----------

async function renderTab(name: string): Promise<void> {
  shown.clear();
  app.pics = await api.imageCounts();
  if (name === "tongquan") { await renderOverview(); await renderLoanCard(); }
  if (name === "muon") await renderLoans();
  if (name === "so") await renderLedger();
  if (name === "tuan") await renderTuan();
  if (name === "muc") await renderMuc();
  if (isWeekly(app.mode)) {
    await renderMucTree();
    markTabs();
  }
  if (name === "theodoi") await renderReport();
  if (name === "dulieu") $("dbPath").textContent = app.dbPath;
  if (name === "lichsu") await renderHistory();
  if (name === "kiem") await renderCount();
  if (name === "caidat") { renderSettings(); renderAccounts(); }
}

/** Highlight the sidebar item for the open screen. "Sổ" appears in both fund lanes; only one lane shows. */
function markTabs(): void {
  let title = "";
  document.querySelectorAll<HTMLElement>(".tab").forEach((b) => {
    const lane = b.closest(".lane-qcs,.lane-q5");
    const visible = !lane || lane.classList.contains(isWeekly(app.mode) ? "lane-q5" : "lane-qcs");
    const on = visible && b.dataset.tab === app.tab && (!b.dataset.muc || b.dataset.muc === app.mucName);
    b.setAttribute("aria-selected", String(on));
    if (on) title = (lane && app.mode ? FUNDS[app.mode] + " · " : "") + (b.dataset.muc || b.textContent);
  });
  $("pageTitle").textContent = title;
}

function setTab(name: string): void {
  app.tab = name;
  markTabs();
  TABS.forEach((p) => show("p-" + p, p === name));
  void safe(renderTab(name));
}

async function safe(p: Promise<void>): Promise<void> {
  try {
    await p;
    setStatus(true, "Đã lưu trên máy");
  } catch (e) {
    setStatus(false, errText(e));
  }
}

function setStatus(ok: boolean, text: string): void {
  $("dot").className = "dot " + (ok ? "ok" : "bad");
  $("statusText").textContent = text;
}

function onRowClick(e: Event): void {
  const tr = (e.target as HTMLElement).closest<HTMLElement>("tr[data-id]");
  if (!tr) return;
  const t = shown.get(tr.dataset.id || "");
  if (t) openEntry(t);
}

function wire(): void {
  document.querySelectorAll<HTMLElement>(".tab").forEach((b) => b.addEventListener("click", () => setTab(b.dataset.tab!)));
  // "Quản lý mục": the tree is redrawn with the counts, so clicks are handled on the list.
  $("mucList").addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-muc],[data-muc-add]");
    if (b?.dataset.muc) { app.mucName = b.dataset.muc; setTab("muc"); }
    else if (b) void addMuc().then((name) => { if (name) { app.mucName = name; setTab("muc"); } });
  });
  $("mucToggle").addEventListener("click", () => {
    const open = $("mucToggle").getAttribute("aria-expanded") !== "true";
    $("mucToggle").setAttribute("aria-expanded", String(open));
    $("mucList").hidden = !open;
  });
  $("btnMucDel").addEventListener("click", () => void deleteMuc().then((ok) => { if (ok) setTab("so"); }));
  document.querySelectorAll<HTMLElement>("[data-goto]").forEach((b) => b.addEventListener("click", () => setTab(b.dataset.goto!)));
  $("btnNew").addEventListener("click", () => openEntry(null, app.mode || "qcs"));
  $("pickGrid").addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-pick],[data-add-fund]");
    if (b?.dataset.pick) enterFund(b.dataset.pick);
    else if (b) void addFund();
  });
  $("btnSwitch").addEventListener("click", () => void showChooser());
  $("btnTransfer").addEventListener("click", () => { openEntry(null); setEntryType("chuyen"); });
  $("btnExport").addEventListener("click", () => void exportSo(null));
  $("fundCards").addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-flow-new],[data-flow-open]");
    if (!b) return;
    if (b.dataset.flowNew) {
      openEntry(null, b.dataset.flowNew as Fund);
      return;
    }
    setTab("so");
  });
  $("ledgerMonth").addEventListener("input", () => void safe(renderLedger()));
  $("ledgerQ").addEventListener("input", () => void safe(renderLedger()));
  $("ledgerBody").addEventListener("click", (e) => {
    const wk = (e.target as HTMLElement).closest<HTMLInputElement>("[data-ledger-week]");
    if (wk) { ledgerOpen[wk.dataset.ledgerWeek!] = wk.checked; void safe(renderLedger()); return; }
    if (onMaClick(e)) return;
    onRowClick(e);
  });
  $("recent").addEventListener("click", onRowClick);
  $("repBody").addEventListener("click", onRowClick);
  $("remindCard").addEventListener("click", onRowClick);
  wireLoans(setTab);
  wireEntry();
  wireWeeks(onRowClick);
  wireData();
  wireCount();
  wireSettings();
  wireAuth(() => void logout().then(start2));
}

async function start(): Promise<void> {
  wire();
  app.refresh = () => safe(renderTab(app.tab));
  await start2();
}

/** Log in if needed, read the data, then show the fund chooser. Run again after "Đăng xuất". */
async function start2(): Promise<void> {
  try {
    await ensureLogin();
    const info = await api.appInfo();
    app.today = info.today;
    app.dbPath = info.dbPath;
    app.categories = info.categories;
    app.config = info.config;
    app.funds = info.funds;
    setFunds(info.funds);
    fillFundSelects(info.funds);
    app.muc = await api.muc();
  } catch (e) {
    setStatus(false, "Không mở được dữ liệu: " + errText(e));
    $<HTMLButtonElement>("btnNew").disabled = true;
    return;
  }
  fillCategories();
  $<HTMLInputElement>("repMonth").value = app.today.slice(0, 7);
  $<HTMLInputElement>("cDate").value = app.today;
  await showChooser();
}

/** Start screen: one card per fund with its balance and open reminders, and a card to add a fund. */
async function showChooser(): Promise<void> {
  app.mode = null;
  $("shell").hidden = true;
  $("chooser").hidden = false;
  let o = null;
  try {
    o = await api.overview();
  } catch (e) {
    $("pickHint").textContent = errText(e);
  }
  $("pickGrid").innerHTML = app.funds.map((f) => {
    const s = o?.funds.find((x) => x.fund === f.code);
    const n = o ? o.reminders.filter((r) => r.t.fund === f.code && (r.kind !== "hoso" || f.weekly)).length : 0;
    return '<button class="pick lane-' + (f.weekly ? "q5" : "qcs") + '" type="button" data-pick="' + esc(f.code) + '">' +
      '<span class="pick-badge"' + (n ? "" : " hidden") + ">" + n + "</span>" +
      '<span class="pick-name">' + esc(f.name) + "</span>" +
      '<span class="pick-note">' + fundDesc(f.code) + "</span>" +
      '<span class="pick-bal num">' + (!s ? "" : s.cfg ? money(s.balance) : "Chưa có số dư đầu") + "</span></button>";
  }).join("") +
    '<button class="pick pick-add" type="button" data-add-fund="1"><span class="pick-name">+ Thêm quỹ</span>' +
    '<span class="pick-note">Tạo một quỹ mới với số dư đầu riêng</span></button>';
}

/** Ask for name, kind and opening balance, then create the fund and open it. */
async function addFund(): Promise<void> {
  const ok = await confirmDialog("Thêm quỹ",
    '<div class="form-grid">' +
    '<label class="field" style="grid-column:1/-1"><span>Tên quỹ</span><input type="text" id="nfName" maxlength="60" placeholder="Ví dụ: Quỹ TACO"></label>' +
    '<label class="field" style="grid-column:1/-1"><span>Cách ghi sổ</span><select id="nfWeekly">' +
    '<option value="0">Thu chi hằng ngày, ghi thẳng vào sổ (như Quỹ cơ sở)</option>' +
    '<option value="1">Thu chi theo tuần, chi trước rồi chờ giải chi (như Quỹ nóng)</option></select></label>' +
    '<label class="field"><span>Tính từ ngày</span><input type="date" id="nfDate" value="' + esc(app.today) + '"></label>' +
    '<label class="field"><span>Số dư đầu (đ)</span><input type="number" inputmode="numeric" step="1" id="nfSo" value="0"></label>' +
    "</div>", "Tạo quỹ");
  if (!ok) return;
  const name = $<HTMLInputElement>("nfName").value;
  const so = Math.round(Number($<HTMLInputElement>("nfSo").value));
  try {
    const f = await api.addFund(name, $<HTMLSelectElement>("nfWeekly").value === "1",
      { ngay: $<HTMLInputElement>("nfDate").value, so: Number.isFinite(so) ? so : 0 });
    const info = await api.appInfo();
    app.funds = info.funds;
    app.config = info.config;
    setFunds(info.funds);
    fillFundSelects(info.funds);
    toast("Đã tạo " + f.name);
    enterFund(f.code);
  } catch (e) {
    toast(errText(e));
  }
}

/** Open the app for one fund: the sidebar and overview show only that fund (plus shared screens). */
function enterFund(f: Fund): void {
  const kind = isWeekly(f) ? "q5" : "qcs";
  app.mode = f;
  document.body.dataset.mode = kind;
  $("laneName-" + kind).textContent = FUNDS[f];
  $<HTMLSelectElement>("cFund").value = f;
  $("chooser").hidden = true;
  $("shell").hidden = false;
  setTab("tongquan");
}

void start();
