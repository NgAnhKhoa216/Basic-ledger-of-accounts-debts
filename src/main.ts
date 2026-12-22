// Entry point: tabs, Tổng quan, Sổ quỹ, and wiring of every screen.
import "@fontsource/be-vietnam-pro/400.css";
import "@fontsource/be-vietnam-pro/500.css";
import "@fontsource/be-vietnam-pro/600.css";
import "@fontsource/be-vietnam-pro/700.css";
import "./styles.css";
import { api, type Fund, type Tx, type Week, type WeekItem } from "./api";
import { renderCount, wireCount } from "./count";
import { exportCSV, renderReport, wireData } from "./data";
import { fillCategories, openEntry, setEntryType, wireEntry } from "./entry";
import { renderSettings, wireSettings } from "./settings";
import { app } from "./state";
import {
  $, dm, dmy, errText, esc, FUNDS, FUNDS_DESC, hosoTag, money, nd, num, remember, show, shown, signed,
  statusTag, stepper,
} from "./util";
import { renderCho, renderMuaNgoai, renderTuan, wireWeeks } from "./weeks";

const TABS = ["tongquan", "so", "chott", "tuan", "muangoai", "dulieu", "kiem", "caidat"];

// ---------- tổng quan ----------

async function renderOverview(): Promise<void> {
  const o = await api.overview();
  // Only the picked fund's items; a transfer shows in both funds.
  const mine = (t: Tx) => !app.mode || t.fund === app.mode || t.from === app.mode || t.to === app.mode;
  o.reminders = o.reminders.filter((r) => mine(r.t));
  o.recent = o.recent.filter(mine);
  $("fundCards").innerHTML = o.funds.map((s) => {
    const body = !s.cfg
      ? '<p class="muted small" style="margin:14px 0 0">Chưa có số dư đầu. Vào mục “Số dư đầu” để nhập.</p>'
      : '<div class="balance num">' + money(s.balance) + "</div>" +
        '<div class="small muted">Số dư tính từ ' + dmy(s.cfg.ngay) + "</div>" +
        '<div class="kv"><span>Thu tháng này</span><span class="in">' + money(s.month.thu) + "</span>" +
        '<span>Chi tháng này</span><span class="out">' + money(s.month.chi) + "</span>" +
        (s.fund === "q5" || s.pendingHoso ? "<span>Chứng từ chưa làm hồ sơ</span><span>" + s.pendingHoso + " dòng</span>" : "") +
        (s.fund === "q5" || s.waitingCount ? "<span>Chờ giải chi</span><span>" + s.waitingCount + " khoản · " + money(s.waitingTotal) + "</span>" : "") + "</div>";
    return '<article class="card fund lane-' + s.fund + '"><div class="label">' + FUNDS[s.fund] + '</div><div class="small muted" style="margin-top:2px">' +
      FUNDS_DESC[s.fund] + "</div>" + body +
      '<div class="row" style="margin-top:14px"><button class="btn primary" type="button" data-flow-new="' + s.fund + '">+ Ghi thu chi</button>' +
      '<button class="btn" type="button" data-flow-open="' + s.fund + '">' + (s.fund === "q5" ? "Xem sổ theo tuần" : "Xem sổ thu chi") + "</button></div></article>";
  }).join("");

  document.getElementById("loanNote")?.remove();
  let loanNote = "";
  if (o.hasCfg) {
    if (o.netLoan > 0) loanNote = "Quỹ cơ sở đang mượn của Quỹ nóng: ";
    else if (o.netLoan < 0) loanNote = "Quỹ nóng đang mượn của Quỹ cơ sở: ";
  }
  if (loanNote) {
    const div = document.createElement("div");
    div.id = "loanNote";
    div.innerHTML = '<div class="note" style="margin-top:14px">' + loanNote + '<b class="num">' + money(Math.abs(o.netLoan)) + "</b></div>";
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

// ---------- sổ quỹ ----------

let ledgerFund: Fund = "qcs";
const ledgerOpen: Record<string, boolean> = {};
const month = () => $<HTMLInputElement>("ledgerMonth").value;

function statBlock(label: string, value: string, cls: string): string {
  return '<div style="min-width:120px"><div class="label">' + label + "</div>" +
    '<div class="num ' + cls + '" style="font-size:16px;font-weight:700;margin-top:2px">' + value + "</div></div>";
}

async function renderLedger(): Promise<void> {
  $("ledgerFundSeg").querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.f === ledgerFund)));
  show("ledgerQWrap", ledgerFund === "qcs");
  if (ledgerFund === "q5") return renderLedgerWeeks();
  $("ledgerTitle").textContent = "Sổ quỹ cơ sở · thu chi hằng ngày của chi nhánh";
  $("ledgerHead").innerHTML = "<th>Ngày</th><th>Nội dung</th><th class='r'>Thu</th><th class='r'>Chi</th><th class='r'>Số tiền</th><th>Người giao dịch</th><th>Ghi chú</th>";
  const m = month();
  const l = await api.ledger(m, $<HTMLInputElement>("ledgerQ").value);
  if (l.hasCfg) {
    const scope = m ? " trong tháng" : "";
    $("ledgerSummary").textContent = m ? "Tháng " + m.split("-").reverse().join("/") : "Toàn bộ thời gian theo dõi";
    $("ledgerStats").innerHTML = statBlock("Số dư đầu", money(l.opening), "") + statBlock("Thu" + scope, money(l.thu), "in") +
      statBlock("Chi" + scope, money(l.chi), "out") + statBlock("Số dư hiện tại", money(l.balance), "");
  } else {
    $("ledgerStats").innerHTML = "";
    $("ledgerSummary").textContent = "Chưa có số dư đầu cho " + FUNDS.qcs + ". Nhập ở mục “Số dư đầu”.";
  }
  if (!l.rows.length) {
    $("ledgerBody").innerHTML = '<tr><td colspan="7"><div class="empty"><strong>Không có dòng nào</strong>' +
      (l.hasCfg ? "Thử bỏ bớt bộ lọc tháng hoặc từ khóa, hoặc bấm “+ Ghi giao dịch”." : "Nhập số dư đầu trước.") + "</div></td></tr>";
    return;
  }
  $("ledgerBody").innerHTML = l.rows.map(({ t, e, sub, steps, waiting }) =>
    '<tr data-id="' + esc(remember(t)) + '"' + (steps.length && !t.hoso ? ' class="pending"' : "") + ">" +
    '<td class="num">' + dmy(t.date) + "</td>" +
    "<td>" + nd(t) + '<div class="small muted">' + esc(sub) + "</div>" + stepper(steps) + "</td>" +
    '<td class="r in">' + (e > 0 ? money(e) : "") + "</td>" +
    '<td class="r out">' + (e < 0 ? money(-e) : "") + "</td>" +
    '<td class="r ' + (e >= 0 ? "in" : "out") + '"><b>' + signed(e) + "</b></td>" +
    "<td>" + esc(t.nguoigd) + "</td>" +
    "<td>" + statusTag(t, waiting) + (t.ghichu ? '<div class="small muted">' + esc(t.ghichu) + "</div>" : "") + "</td></tr>"
  ).join("");
}

/** Quỹ nóng by week: one row per week; "Chi tiết" opens money out and money in with their lines. */
async function renderLedgerWeeks(): Promise<void> {
  $("ledgerTitle").textContent = "Sổ quỹ nóng · gom theo tuần";
  $("ledgerStats").innerHTML = "";
  const m = month();
  const v = await api.weeks();
  const weeks = v.weeks.filter((w: Week) => !m || w.items.some((x) => x.t.date.slice(0, 7) === m));
  const totThu = weeks.reduce((s, w) => s + w.thu, 0);
  const totChi = weeks.reduce((s, w) => s + w.chi, 0);
  $("ledgerSummary").textContent = !v.hasCfg ? "Chưa có số dư đầu cho Quỹ nóng. Nhập ở mục “Số dư đầu”."
    : weeks.length
      ? weeks.length + " tuần · tổng thu " + money(totThu) + " · tổng chi " + money(totChi) + " · số dư hiện tại " + money(v.balance) + " · tick “Chi tiết” để xem từng khoản"
      : "Chưa có tuần nào trong bộ lọc.";
  $("ledgerHead").innerHTML = "<th>Ngày</th><th>Nội dung</th><th class='r'>Thu</th><th class='r'>Chi</th><th class='r'>Số tiền</th><th>Người giao dịch</th><th>Ghi chú</th><th>Chi tiết</th>";
  const rows: string[] = [];
  for (const w of weeks) {
    const open = !!ledgerOpen[w.key];
    const note = !w.outs ? "" : w.unpaid
      ? '<span class="tag chuyen">Chưa hồ sơ ' + money(w.unpaid) + "</span>"
      : '<span class="tag" style="color:var(--in)">✓ Đã làm hồ sơ</span>';
    rows.push('<tr class="weekrow"><td class="num"><b>' + dmy(w.endDate) + "</b></td>" +
      "<td><b>" + esc("Tuần " + dm(w.key) + " - " + dm(w.endDate)) + '</b> <span class="small muted">· ' + w.items.length + " dòng</span></td>" +
      '<td class="r in">' + (w.thu ? money(w.thu) : "") + "</td>" +
      '<td class="r out">' + (w.chi ? money(w.chi) : "") + "</td>" +
      '<td class="r ' + (w.thu - w.chi >= 0 ? "in" : "out") + '"><b>' + signed(w.thu - w.chi) + "</b></td>" +
      "<td></td><td>" + note + "</td>" +
      '<td><label class="check"><input type="checkbox" data-ledger-week="' + esc(w.key) + '"' + (open ? " checked" : "") + "> Chi tiết</label></td></tr>");
    // Each week gives one line per group: Mua ngoài, the rest of Quỹ nóng's spending, and money in.
    // Same split as giải chi (Rust refund_group_name): chi with a "Mua ngoài…" category.
    const isMua = (x: WeekItem) => x.e < 0 && x.t.type === "chi" && x.t.danhmuc.startsWith("Mua ngoài");
    const branches = [
      { cat: "Mua ngoài", cls: "out", items: w.items.filter(isMua) },
      { cat: "Quỹ nóng", cls: "out", items: w.items.filter((x) => x.e < 0 && !isMua(x)) },
      { cat: "Thu", cls: "in", items: w.items.filter((x) => x.e > 0) },
    ];
    for (const br of branches) {
      if (!br.items.length) continue;
      const sum = br.items.reduce((s, x) => s + Math.abs(x.e), 0);
      const done = br.items.filter((x) => x.t.hoso).length;
      const dates = br.items.map((x) => x.t.date).sort();
      const range = dates[0] === dates[dates.length - 1] ? dm(dates[0]) : dm(dates[0]) + " - " + dm(dates[dates.length - 1]);
      const cnote = br.cls === "in" ? ""
        : done === br.items.length ? '<span class="tag" style="color:var(--in)">✓ Đã làm hồ sơ</span>'
        : '<span class="tag chuyen">' + done + "/" + br.items.length + " hồ sơ</span>";
      rows.push('<tr class="catrow"><td></td>' +
        '<td style="padding-left:22px">' + esc(br.cat + " ngày " + range) + ' <span class="small muted">· ' + br.items.length + " khoản</span></td>" +
        '<td class="r in">' + (br.cls === "in" ? money(sum) : "") + "</td>" +
        '<td class="r out">' + (br.cls === "out" ? money(sum) : "") + "</td>" +
        '<td class="r ' + br.cls + '"><b>' + signed(br.cls === "in" ? sum : -sum) + "</b></td>" +
        "<td></td><td>" + cnote + "</td><td></td></tr>");
      if (!open) continue;
      for (const x of br.items) {
        const t = x.t;
        rows.push('<tr data-id="' + esc(remember(t)) + '"' + (x.e < 0 && !t.hoso ? ' class="pending"' : "") + ">" +
          '<td class="num" style="padding-left:40px">' + dmy(t.date) + "</td>" +
          "<td>" + nd(t) + "</td>" +
          '<td class="r in">' + (x.e > 0 ? money(x.e) : "") + "</td>" +
          '<td class="r out">' + (x.e < 0 ? money(-x.e) : "") + "</td>" +
          '<td class="r ' + (x.e >= 0 ? "in" : "out") + '"><b>' + signed(x.e) + "</b></td>" +
          "<td>" + esc(t.nguoigd) + "</td><td>" + esc(t.ghichu) + "</td>" +
          "<td>" + (x.e < 0 ? hosoTag(t) : "") + "</td></tr>");
      }
    }
  }
  $("ledgerBody").innerHTML = rows.length ? rows.join("")
    : '<tr><td colspan="8"><div class="empty"><strong>Không có tuần nào khớp bộ lọc</strong>Thử bỏ bớt bộ lọc tháng.</div></td></tr>';
}

// ---------- tabs and refresh ----------

async function renderTab(name: string): Promise<void> {
  shown.clear();
  if (name === "tongquan") await renderOverview();
  if (name === "so") await renderLedger();
  if (name === "chott") await renderCho();
  if (name === "tuan") await renderTuan();
  if (name === "muangoai") await renderMuaNgoai();
  if (name === "dulieu") await renderReport();
  if (name === "kiem") await renderCount();
  if (name === "caidat") renderSettings();
}

/** Highlight the sidebar item for the open screen. "Sổ quỹ" appears twice, once per fund. */
function markTabs(): void {
  let title = "";
  document.querySelectorAll<HTMLElement>(".tab").forEach((b) => {
    const on = b.dataset.tab === app.tab && (!b.dataset.fund || b.dataset.fund === ledgerFund);
    b.setAttribute("aria-selected", String(on));
    if (on) title = (b.dataset.fund ? (b.dataset.fund === "q5" ? "Quỹ nóng · " : "Quỹ cơ sở · ") : "") + b.textContent;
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
  document.querySelectorAll<HTMLElement>(".tab").forEach((b) => b.addEventListener("click", () => {
    if (b.dataset.fund) ledgerFund = b.dataset.fund as Fund;
    setTab(b.dataset.tab!);
  }));
  document.querySelectorAll<HTMLElement>("[data-goto]").forEach((b) => b.addEventListener("click", () => setTab(b.dataset.goto!)));
  $("btnNew").addEventListener("click", () => openEntry(null, app.mode || "qcs"));
  document.querySelectorAll<HTMLElement>("[data-pick]").forEach((b) => b.addEventListener("click", () => enterFund(b.dataset.pick as Fund)));
  $("btnSwitch").addEventListener("click", () => void showChooser());
  $("btnTransfer").addEventListener("click", () => { openEntry(null); setEntryType("chuyen"); });
  $("btnExport").addEventListener("click", () => void exportCSV());
  // Two entry points: Quỹ cơ sở (thu chi hằng ngày, không giải chi) and Quỹ nóng (thu chi theo tuần).
  $("fundCards").addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-flow-new],[data-flow-open]");
    if (!b) return;
    if (b.dataset.flowNew) {
      openEntry(null, b.dataset.flowNew as Fund);
      return;
    }
    ledgerFund = b.dataset.flowOpen as Fund;
    setTab("so");
  });
  $("ledgerMonth").addEventListener("input", () => void safe(renderLedger()));
  $("ledgerQ").addEventListener("input", () => void safe(renderLedger()));
  $("ledgerFundSeg").querySelectorAll("button").forEach((b) => b.addEventListener("click", () => {
    ledgerFund = b.dataset.f as Fund;
    markTabs();
    void safe(renderLedger());
  }));
  $("ledgerBody").addEventListener("click", (e) => {
    const wk = (e.target as HTMLElement).closest<HTMLInputElement>("[data-ledger-week]");
    if (wk) { ledgerOpen[wk.dataset.ledgerWeek!] = wk.checked; void safe(renderLedger()); return; }
    onRowClick(e);
  });
  $("recent").addEventListener("click", onRowClick);
  $("remindCard").addEventListener("click", onRowClick);
  wireEntry();
  wireWeeks(onRowClick);
  wireData();
  wireCount();
  wireSettings();
}

async function start(): Promise<void> {
  wire();
  app.refresh = () => safe(renderTab(app.tab));
  try {
    const info = await api.appInfo();
    app.today = info.today;
    app.dbPath = info.dbPath;
    app.categories = info.categories;
    app.config = info.config;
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

/** Start screen: balance and number of open reminders per fund. */
async function showChooser(): Promise<void> {
  app.mode = null;
  $("shell").hidden = true;
  $("chooser").hidden = false;
  try {
    const o = await api.overview();
    for (const s of o.funds) {
      $("pickBal-" + s.fund).textContent = s.cfg ? money(s.balance) : "Chưa có số dư đầu";
      const n = o.reminders.filter((r) => r.t.fund === s.fund).length;
      const badge = $("pickBadge-" + s.fund);
      badge.hidden = n === 0;
      badge.textContent = String(n);
    }
  } catch (e) {
    $("pickHint").textContent = errText(e);
  }
}

/** Open the app for one fund: the sidebar and overview show only that fund (plus shared screens). */
function enterFund(f: Fund): void {
  app.mode = f;
  document.body.dataset.mode = f;
  ledgerFund = f;
  $<HTMLSelectElement>("cFund").value = f;
  $("chooser").hidden = true;
  $("shell").hidden = false;
  setTab("tongquan");
}

void start();
