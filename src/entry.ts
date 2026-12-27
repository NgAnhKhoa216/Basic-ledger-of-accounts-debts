// "Ghi giao dịch" sheet: create, edit and delete one transaction.
import { open } from "@tauri-apps/plugin-dialog";
import { api, type Fund, type Tx, type TxImage, type TxType } from "./api";
import { showTxHistory } from "./auth";
import { confirmDialog } from "./data";
import { resetCatDraft } from "./settings";
import { app } from "./state";
import { $, errText, esc, isWeekly, money, show, toast } from "./util";

let editing: Tx | null = null;
/** "muon" writes a khoản mượn (its own row plus the loan) instead of a plain transaction. */
let entryType: TxType | "muon" = "thu";
let pendingDelete = false;
/** Pictures already saved with the row, and files picked to attach on "Lưu". */
let pics: TxImage[] = [];
let newPics: string[] = [];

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

export function setEntryType(t: TxType | "muon"): void {
  entryType = t;
  $("eType").querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.t === t)));
  const transfer = t === "chuyen";
  const loan = t === "muon";
  show("eFundWrap", !transfer);
  show("eFromWrap", transfer);
  show("eToWrap", transfer);
  $<HTMLInputElement>("eContent").placeholder = transfer ? "Ví dụ: Mượn quỹ để mua hàng" : "Ví dụ: Mua đồ cúng đầu năm";
  updateChoVisibility();
  $("entryScrim").querySelector(".sheet")!.classList.toggle("loan", loan);
  $("eDateLabel").textContent = loan ? "Ngày mượn" : "Ngày chứng từ";
  $("eAmountLabel").textContent = loan ? "Số tiền (đ)" : "Đơn giá (đ)";
  updateLoanWho();
  if (loan) {
    $("eCatWrap").hidden = true;
    $("eDoneWrap").hidden = true;
    $("eChoWrap").hidden = true;
  }
}

function updateLoanWho(): void {
  $("eWhoLabel").textContent = entryType !== "muon" ? "Người giao dịch" : val("eLoanDir") === "cho" ? "Ai mượn" : "Mượn của ai";
}

export function openEntry(t: Tx | null, fund: Fund = "qcs"): void {
  editing = t;
  $("entryTitle").textContent = t ? "Sửa giao dịch" : "Ghi giao dịch";
  $("eErr").textContent = "";
  pendingDelete = false;
  $("eDelete").textContent = "Xóa";
  $("eDelete").hidden = !t;
  // A loan is written once here; afterwards its rows are edited like any other, and it is paid back from "Khoản mượn".
  $("eTypeLoan").hidden = !!t;
  $<HTMLSelectElement>("eLoanDir").value = "cho";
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
  pics = [];
  newPics = [];
  $("eHist").hidden = !t;
  renderPics();
  if (t) void api.images(t.id).then((list) => { if (editing === t) { pics = list; renderPics(); } }).catch((e) => toast(errText(e)));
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
  if (entryType === "muon") {
    try {
      if (!val("eWho").trim()) throw "Nhập tên người mượn hoặc cho mượn.";
      const l = await api.addLoan(val("eFund") as Fund, val("eLoanDir") as "cho" | "muon", val("eWho"), Math.round(price), val("eDate"), val("eNote"));
      closeEntry();
      toast("Đã ghi khoản mượn " + money(l.amount) + " · " + l.person);
      await app.refresh();
    } catch (e) {
      $("eErr").textContent = errText(e);
    } finally {
      btn.disabled = false;
    }
    return;
  }
  try {
    const cat = isTransfer || $("eCatWrap").hidden ? "" : pickedCategory();
    await api.saveTx({
      id: editing ? editing.id : null,
      date: val("eDate"),
      type: entryType as TxType,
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
      images: newPics,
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

const baseName = (p: string) => p.split(/[\\/]/).pop() || p;

function renderPics(): void {
  $("ePics").innerHTML = pics.map((p) =>
    '<span class="pic"><button type="button" class="pic-img" data-pic="' + esc(p.id) + '" title="' + esc(p.name) + '">' +
    '<img alt="' + esc(p.name) + '" src="data:' + esc(p.mime) + ";base64," + p.data + '"></button>' +
    '<button type="button" class="pic-x" data-pic-del="' + esc(p.id) + '" aria-label="Xóa hình">✕</button></span>').join("") +
    newPics.map((path, i) =>
      '<span class="pic pic-new" title="' + esc(path) + '">' + esc(baseName(path)) + '<span class="small muted"> · chưa lưu</span>' +
      '<button type="button" class="pic-x" data-pic-drop="' + i + '" aria-label="Bỏ hình">✕</button></span>').join("") ||
    '<span class="small muted">Chưa có hình. Bấm “+ Thêm hình” để chọn ảnh hóa đơn, chứng từ.</span>';
}

async function addPics(): Promise<void> {
  const picked = await open({ multiple: true, filters: [{ name: "Hình", extensions: ["jpg", "jpeg", "png", "webp", "gif", "bmp"] }] });
  if (!picked) return;
  newPics.push(...(Array.isArray(picked) ? picked : [picked]));
  renderPics();
}

async function onPicsClick(e: Event): Promise<void> {
  const el = e.target as HTMLElement;
  const drop = el.closest<HTMLElement>("[data-pic-drop]");
  if (drop) { newPics.splice(Number(drop.dataset.picDrop), 1); renderPics(); return; }
  const del = el.closest<HTMLElement>("[data-pic-del]");
  if (del) {
    const p = pics.find((x) => x.id === del.dataset.picDel);
    if (!p || !(await confirmDialog("Xóa hình", "<p style='margin:0'>Xóa hình <b>" + esc(p.name) + "</b> khỏi giao dịch này?</p>", "Xóa hình"))) return;
    try {
      await api.deleteImage(p.id);
      pics = pics.filter((x) => x !== p);
      renderPics();
      toast("Đã xóa hình");
    } catch (err) {
      toast(errText(err));
    }
    return;
  }
  const show = el.closest<HTMLElement>("[data-pic]");
  const p = show && pics.find((x) => x.id === show.dataset.pic);
  if (p) showPic(p);
}

export function showPic(p: TxImage): void {
  $<HTMLImageElement>("picBig").src = "data:" + p.mime + ";base64," + p.data;
  $("picCap").textContent = p.name + " · bấm để đóng";
  $("picScrim").hidden = false;
}

export function wireEntry(): void {
  $("ePicAdd").addEventListener("click", () => void addPics());
  $("ePics").addEventListener("click", (e) => void onPicsClick(e));
  $("picScrim").addEventListener("click", () => ($("picScrim").hidden = true));
  $("eHist").addEventListener("click", () => { if (editing) void showTxHistory(editing.id); });
  $("entryClose").addEventListener("click", closeEntry);
  $("eCancel").addEventListener("click", closeEntry);
  $("entryScrim").addEventListener("click", (e) => {
    if (e.target === $("entryScrim")) closeEntry();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !$("picScrim").hidden) { $("picScrim").hidden = true; return; }
    if (e.key === "Escape" && !$("entryScrim").hidden && $("confirmScrim").hidden) closeEntry();
    if (e.key === "Enter" && e.ctrlKey && !$("entryScrim").hidden) void saveEntry();
  });
  $("eSave").addEventListener("click", () => void saveEntry());
  $("eDelete").addEventListener("click", () => void deleteEntry());
  $("eType").querySelectorAll("button").forEach((b) =>
    b.addEventListener("click", () => setEntryType(b.dataset.t as TxType | "muon")));
  $("eLoanDir").addEventListener("change", updateLoanWho);
  $("eFund").addEventListener("change", updateChoVisibility);
  $("eCat").addEventListener("change", () => {
    updateCatNew();
    if (val("eCat") === NEW_CAT) $("eCatNew").focus();
  });
  $("eQty").addEventListener("input", updateTotal);
  $("eAmount").addEventListener("input", updateTotal);
}
