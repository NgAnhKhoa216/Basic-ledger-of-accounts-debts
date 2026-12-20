// "Kiểm quỹ" tab. Totals, book balance and difference come from Rust.
// The book balance is the fund's balance at the end of the chosen date, not today's balance.
import { api, type Fund } from "./api";
import { app } from "./state";
import { $, DENOMS, dmy, errText, esc, FUNDS, money, num, toast } from "./util";

const fund = () => $<HTMLSelectElement>("cFund").value as Fund;
const date = () => $<HTMLInputElement>("cDate").value;

function quantities(): Record<string, number> {
  const qty: Record<string, number> = {};
  for (const d of DENOMS) {
    const n = Math.max(0, Math.floor(Number($<HTMLInputElement>("n" + d).value) || 0));
    qty[String(d)] = n;
    $("a" + d).textContent = num(n * d) + " đ";
  }
  return qty;
}

let seq = 0;
async function updateCountTotals(): Promise<void> {
  const my = ++seq;
  const qty = quantities();
  const r = await api.countPreview(fund(), date(), qty);
  if (my !== seq) return; // a newer keystroke already asked
  $("cCounted").textContent = money(r.total);
  const box = $("cDiff");
  const c = app.config[fund()];
  if (r.book == null) {
    $("cBook").textContent = c ? "—" : "Chưa có số dư đầu";
    box.className = "diffbox";
    box.textContent = c
      ? "Ngày kiểm trước ngày bắt đầu theo dõi (" + dmy(c.ngay) + ")."
      : "Nhập số dư đầu trước khi kiểm quỹ.";
    return;
  }
  $("cBook").textContent = money(r.book) + (date() !== app.today ? " (cuối ngày " + dmy(date()) + ")" : "");
  const diff = r.diff ?? 0;
  box.className = "diffbox " + (diff === 0 ? "ok" : "bad");
  box.innerHTML = diff === 0
    ? '<div class="label" style="color:inherit">Khớp sổ sách</div><div class="balance num" style="font-size:22px">0 đ</div>'
    : '<div class="label" style="color:inherit">' + (diff > 0 ? "Thừa tiền so với sổ" : "Thiếu tiền so với sổ") +
      '</div><div class="balance num" style="font-size:22px">' + money(diff) + "</div>";
}

async function renderCountHistory(): Promise<void> {
  const list = (await api.listCounts()).slice(0, 15);
  if (!list.length) { $("countHist").innerHTML = '<div class="muted small">Chưa có lần kiểm quỹ nào được lưu.</div>'; return; }
  $("countHist").innerHTML = '<div class="table-wrap" style="margin-top:0"><table style="min-width:420px"><thead><tr><th>Ngày</th><th>Quỹ</th><th class="r">Thực đếm</th><th class="r">Sổ sách</th><th class="r">Lệch</th><th>Giải trình</th></tr></thead><tbody>' +
    list.map((c) => '<tr><td class="num">' + dmy(c.date) + "</td><td>" + esc(FUNDS[c.fund] || c.fund) + '</td><td class="r">' + money(c.total) +
      '</td><td class="r">' + money(c.book) + '</td><td class="r ' + (c.diff === 0 ? "" : "out") + '">' + (c.diff === 0 ? "Khớp" : money(c.diff)) +
      '</td><td class="small">' + esc(c.reason) + "</td></tr>").join("") + "</tbody></table></div>";
}

export async function renderCount(): Promise<void> {
  if (!date()) $<HTMLInputElement>("cDate").value = app.today;
  const wrap = $("denoms");
  if (!wrap.dataset.built) {
    // Build once, so typed values survive re-renders.
    wrap.dataset.built = "1";
    wrap.innerHTML = DENOMS.map((d) =>
      '<div class="denom"><label for="n' + d + '" class="num">' + num(d) + " đ</label>" +
      '<input type="number" inputmode="numeric" min="0" step="1" id="n' + d + '" data-d="' + d + '" value="" placeholder="0 tờ">' +
      '<div class="amt num" id="a' + d + '">0 đ</div></div>').join("");
    wrap.querySelectorAll("input").forEach((el) => el.addEventListener("input", () => void updateCountTotals()));
  }
  await Promise.all([updateCountTotals(), renderCountHistory()]);
}

async function saveCount(): Promise<void> {
  const err = $("cErr");
  err.textContent = "";
  const btn = $<HTMLButtonElement>("btnSaveCount");
  btn.disabled = true;
  try {
    await api.saveCount(fund(), date(), quantities(), $<HTMLTextAreaElement>("cReason").value);
    toast("Đã lưu kiểm quỹ");
    await renderCountHistory();
  } catch (e) {
    err.textContent = errText(e);
  } finally {
    btn.disabled = false;
  }
}

export function wireCount(): void {
  // The HTML cleared the typed notes when the fund changed; keep that.
  $("cFund").addEventListener("change", () => {
    $("cErr").textContent = "";
    $("denoms").dataset.built = "";
    void renderCount();
  });
  $("cDate").addEventListener("change", () => {
    $("cErr").textContent = "";
    void updateCountTotals();
  });
  $("btnSaveCount").addEventListener("click", () => void saveCount());
  $("cReason").addEventListener("input", () => ($("cErr").textContent = ""));
}
