// "Số dư đầu" tab: opening balance per fund and the category list.
import { api, type Config, type Fund } from "./api";
import { fillCategories } from "./entry";
import { app } from "./state";
import { $, errText, esc, FUNDS, toast } from "./util";

let catDraft: string[] | null = null;

/** Drop unsaved category edits (e.g. after restoring a backup file). */
export function resetCatDraft(): void {
  catDraft = null;
}

export function renderSettings(): void {
  const funds: Fund[] = ["qcs", "q5"];
  $("cfgCard").innerHTML = '<div class="stack">' + funds.map((k) => {
    const c = app.config[k] || { ngay: app.today, so: 0 };
    return '<div class="form-grid" data-fund="' + k + '">' +
      '<div class="field" style="grid-column:1/-1"><span>' + FUNDS[k] + "</span></div>" +
      '<label class="field"><span>Số dư tính từ ngày</span><input type="date" data-k="ngay" value="' + esc(c.ngay) + '"></label>' +
      '<label class="field"><span>Số dư đầu (đ)</span><input type="number" inputmode="numeric" step="1" data-k="so" value="' + esc(c.so) + '"></label>' +
      "</div>";
  }).join("") + '<div class="err" id="cfgErr"></div><div class="row"><button class="btn primary" type="button" id="btnSaveCfg">Lưu số dư đầu</button></div></div>';
  renderCatCard();
}

function renderCatCard(): void {
  if (catDraft === null) catDraft = app.categories.slice();
  $("catCard").innerHTML = '<div class="label">Danh mục chi thu</div>' +
    '<p class="small muted" style="margin:6px 0 12px">Danh mục dùng để chọn khi ghi giao dịch và để gom chi theo nhóm. Sửa tên ô nào thì ô đó đổi. Bấm “Lưu danh mục” để áp dụng. Đổi tên không sửa các giao dịch đã ghi.</p>' +
    '<div class="stack" style="gap:8px">' + catDraft.map((c, i) =>
      '<div class="row" style="flex-wrap:nowrap"><input type="text" maxlength="60" value="' + esc(c) + '" data-cat-i="' + i + '" aria-label="Danh mục ' + (i + 1) + '"><button class="btn ghost" type="button" data-cat-del="' + i + '" aria-label="Xóa danh mục này">✕</button></div>').join("") + "</div>" +
    '<div class="row" style="margin-top:12px;flex-wrap:nowrap"><input type="text" id="catNew" maxlength="60" placeholder="Thêm danh mục mới"><button class="btn" type="button" id="btnCatAdd">Thêm</button></div>' +
    '<div class="err" id="catErr" style="margin-top:8px"></div>' +
    '<div class="row" style="margin-top:10px"><button class="btn primary" type="button" id="btnCatSave">Lưu danh mục</button></div>';
}

async function saveSettings(): Promise<void> {
  const errEl = $("cfgErr");
  errEl.textContent = "";
  const out: Config = { qcs: null, q5: null };
  let ok = true;
  document.querySelectorAll<HTMLElement>("#cfgCard [data-fund]").forEach((row) => {
    const k = row.dataset.fund as Fund;
    const ngay = row.querySelector<HTMLInputElement>('[data-k="ngay"]')!.value;
    const raw = row.querySelector<HTMLInputElement>('[data-k="so"]')!.value;
    const so = Math.round(Number(raw));
    if (!ngay || raw.trim() === "" || !Number.isFinite(so)) ok = false;
    out[k] = { ngay, so: Number.isFinite(so) ? so : 0 };
  });
  if (!ok) { errEl.textContent = "Nhập đủ ngày và số dư đầu cho cả hai quỹ."; return; }
  try {
    await api.saveConfig(out);
    app.config = out;
    toast("Đã lưu số dư đầu");
    await app.refresh();
  } catch (e) {
    errEl.textContent = errText(e);
  }
}

async function saveCats(): Promise<void> {
  const err = $("catErr");
  err.textContent = "";
  try {
    app.categories = await api.saveCategories(catDraft || []);
    catDraft = null;
    fillCategories();
    renderCatCard();
    toast("Đã lưu danh mục");
  } catch (e) {
    err.textContent = errText(e);
  }
}

export function wireSettings(): void {
  $("cfgCard").addEventListener("click", (e) => {
    if ((e.target as HTMLElement).id === "btnSaveCfg") void saveSettings();
  });
  $("catCard").addEventListener("input", (e) => {
    const i = (e.target as HTMLElement).dataset.catI;
    if (i !== undefined && catDraft) catDraft[Number(i)] = (e.target as HTMLInputElement).value;
  });
  $("catCard").addEventListener("click", (e) => {
    const t = e.target as HTMLElement;
    const del = t.closest<HTMLElement>("[data-cat-del]");
    if (del && catDraft) { catDraft.splice(Number(del.dataset.catDel), 1); renderCatCard(); return; }
    if (t.id === "btnCatAdd" && catDraft) {
      const v = $<HTMLInputElement>("catNew").value.trim();
      if (!v) { $("catErr").textContent = "Nhập tên danh mục."; return; }
      if (catDraft.includes(v)) { $("catErr").textContent = "Danh mục này đã có."; return; }
      catDraft.push(v);
      renderCatCard();
      return;
    }
    if (t.id === "btnCatSave") void saveCats();
  });
}
