// "Ghi giao dịch" sheet: create, edit and delete one transaction.
import { api, type Fund, type Tx, type TxType } from "./api";
import { resetCatDraft } from "./settings";
import { app } from "./state";
import { $, errText, esc, isWeekly, money, show, toast } from "./util";

let editing: Tx | null = null;
let entryType: TxType = "thu";
let pendingDelete = false;

const val = (id: string) => $<HTMLInputElement>(id).value;

export function fillCategories(): void {
  $("eCat").innerHTML = app.categories.map((c) => "<option>" + esc(c) + "</option>").join("") +
    '<option value="' + NEW_CAT + '">+ Tạo danh mục mới…</option>';
  updateCatNew();
}

const NEW_CAT = "__new__";

function updateCatNew(): void {
  const on = val("eCat") === NEW_CAT;
  $("eCatNew").hidden = !on;
  if (!on) $<HTMLInputElement>("eCatNew").value = "";
}

/** The chosen category, or the typed name of a new one. */
function pickedCategory(): string {
  if (val("eCat") !== NEW_CAT) return val("eCat");
  const name = val("eCatNew").trim();
  if (!name) throw "Nhập tên danh mục mới.";
  return name;
}

/** Called after the transaction is saved, so a refused entry adds nothing to the list.
 *  A failure here must not keep the form open: saving again would write the row twice. */
async function addCategory(name: string): Promise<void> {
  if (!name || app.categories.includes(name)) return;
  try {
    app.categories = await api.saveCategories([...app.categories, name]);
    resetCatDraft();
  } catch (e) {
    toast("Đã lưu giao dịch nhưng chưa thêm được danh mục: " + errText(e));
  }
}

/** Preview only. The saved Thành tiền is computed again by Rust from the same two numbers. */
function updateTotal(): void {
  const q = Math.max(1, Math.floor(Number(val("eQty")) || 1));
  const p = Math.round(Number(val("eAmount")) || 0);
  $("eTotal").textContent = money(p * q);
}

function updateChoVisibility(): void {
  // Quỹ cơ sở has no giải chi. Only an old row already marked "chờ" still shows the box.
  $("eChoWrap").hidden = !(entryType === "chi" && !isWeekly(val("eFund")) && !!editing?.cho && !editing.daVe);
  // Quỹ cơ sở goes straight into the book: no category, no hồ sơ (an old row that has them keeps them).
  const plain = !isWeekly(val("eFund")) && !editing?.danhmuc && !editing?.cho && !editing?.daVe;
  $("eDoneWrap").hidden = entryType !== "chi" || plain;
  $("eCatWrap").hidden = entryType === "chuyen" || plain;
}

export function setEntryType(t: TxType): void {
  entryType = t;
  $("eType").querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.t === t)));
  const transfer = t === "chuyen";
  show("eFundWrap", !transfer);
  show("eFromWrap", transfer);
  show("eToWrap", transfer);
  $<HTMLInputElement>("eContent").placeholder = transfer ? "Ví dụ: Mượn quỹ để mua hàng" : "Ví dụ: Mua đồ cúng đầu năm";
  updateChoVisibility();
}

export function openEntry(t: Tx | null, fund: Fund = "qcs"): void {
  editing = t;
  $("entryTitle").textContent = t ? "Sửa giao dịch" : "Ghi giao dịch";
  $("eErr").textContent = "";
  pendingDelete = false;
  $("eDelete").textContent = "Xóa";
  $("eDelete").hidden = !t;
  const set = (id: string, v: string | number) => ($<HTMLInputElement>(id).value = String(v));
  set("eDate", t ? t.date : app.today);
  set("eQty", t && t.qty ? t.qty : 1);
  set("eDvt", t ? t.dvt : "");
  set("eAmount", t ? (t.dongia != null ? t.dongia : t.amount) : "");
  updateTotal();
  set("eFund", t && t.fund ? t.fund : fund);
  // A new transfer starts from the fund being worked on, to the next fund in the list.
  const from = t && t.from ? t.from : app.mode || "qcs";
  set("eFrom", from);
  set("eTo", t && t.to ? t.to : app.funds.find((f) => f.code !== from)?.code || "q5");
  // A category that was renamed or deleted still shows on the row being edited.
  if (t && t.danhmuc && !app.categories.includes(t.danhmuc)) {
    $("eCat").insertAdjacentHTML("beforeend", "<option>" + esc(t.danhmuc) + "</option>");
  }
  set("eCat", t && t.danhmuc ? t.danhmuc : app.categories[0] || "");
  set("eContent", t ? t.noidung : "");
  set("eWho", t ? t.nguoigd : "");
  set("eNote", t ? t.ghichu : "");
  $<HTMLInputElement>("eDone").checked = t ? t.hoso : false;
  $<HTMLInputElement>("eCho").checked = t ? t.cho && !t.daVe : false;
  setEntryType(t ? t.type : "thu");
  $("entryScrim").hidden = false;
  setTimeout(() => $("eAmount").focus(), 50);
}

export function closeEntry(): void {
  $("entryScrim").hidden = true;
  editing = null;
  fillCategories();
}

async function saveEntry(): Promise<void> {
  const btn = $<HTMLButtonElement>("eSave");
  const isTransfer = entryType === "chuyen";
  const price = Number(val("eAmount"));
  if (!Number.isFinite(price) || val("eAmount").trim() === "") {
    $("eErr").textContent = "Nhập số tiền lớn hơn 0.";
    return;
  }
  btn.disabled = true;
  try {
    const cat = isTransfer || $("eCatWrap").hidden ? "" : pickedCategory();
    await api.saveTx({
      id: editing ? editing.id : null,
      date: val("eDate"),
      type: entryType,
      fund: isTransfer ? null : (val("eFund") as Fund),
      from: isTransfer ? (val("eFrom") as Fund) : null,
      to: isTransfer ? (val("eTo") as Fund) : null,
      qty: Math.max(1, Math.floor(Number(val("eQty")) || 1)),
      dvt: val("eDvt"),
      dongia: Math.round(price),
      noidung: val("eContent"),
      danhmuc: cat,
      nguoigd: val("eWho"),
      ghichu: val("eNote"),
      hoso: !$("eDoneWrap").hidden && $<HTMLInputElement>("eDone").checked,
      cho: $<HTMLInputElement>("eCho").checked,
    });
    await addCategory(cat);
    const wasEdit = !!editing;
    closeEntry();
    toast(wasEdit ? "Đã cập nhật" : "Đã lưu");
    await app.refresh();
  } catch (e) {
    $("eErr").textContent = errText(e);
  } finally {
    btn.disabled = false;
  }
}

async function deleteEntry(): Promise<void> {
  if (!editing) return;
  if (!pendingDelete) {
    pendingDelete = true;
    $("eDelete").textContent = "Bấm lần nữa để xóa";
    return;
  }
  const btn = $<HTMLButtonElement>("eDelete");
  btn.disabled = true;
  try {
    await api.deleteTx(editing.id);
    closeEntry();
    toast("Đã xóa giao dịch");
    await app.refresh();
  } catch (e) {
    $("eErr").textContent = errText(e);
  } finally {
    btn.disabled = false;
  }
}

export function wireEntry(): void {
  $("entryClose").addEventListener("click", closeEntry);
  $("eCancel").addEventListener("click", closeEntry);
  $("entryScrim").addEventListener("click", (e) => {
    if (e.target === $("entryScrim")) closeEntry();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !$("entryScrim").hidden) closeEntry();
    if (e.key === "Enter" && e.ctrlKey && !$("entryScrim").hidden) void saveEntry();
  });
  $("eSave").addEventListener("click", () => void saveEntry());
  $("eDelete").addEventListener("click", () => void deleteEntry());
  $("eType").querySelectorAll("button").forEach((b) =>
    b.addEventListener("click", () => setEntryType(b.dataset.t as TxType)));
  $("eFund").addEventListener("change", updateChoVisibility);
  $("eCat").addEventListener("change", () => {
    updateCatNew();
    if (val("eCat") === NEW_CAT) $("eCatNew").focus();
  });
  $("eQty").addEventListener("input", updateTotal);
  $("eAmount").addEventListener("input", updateTotal);
}
