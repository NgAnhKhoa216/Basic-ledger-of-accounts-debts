// Đăng nhập, tài khoản (in "Số dư đầu và danh mục") and "Lịch sử sửa chữa".
// The login turns on once the first account is added; Rust refuses data commands until someone logs in.
import { api, type AuthState, type HistoryRow, type Role } from "./api";
import { confirmDialog } from "./data";
import { app } from "./state";
import { $, dmy, errText, esc, FUNDS, money, toast } from "./util";

export let auth: AuthState = { loginOn: false, user: "", role: "admin", users: [] };

export const ROLES: Record<Role, string> = { admin: "Admin", nhanvien: "Nhân viên", xem: "Chỉ xem" };
const ROLE_HELP = "Admin: làm mọi việc, quản lý tài khoản. Nhân viên: ghi, sửa giao dịch, giải chi, làm hồ sơ; không xóa giao dịch, không đổi cài đặt, mục, dữ liệu. Chỉ xem: xem và xuất file.";
export const isAdmin = () => auth.role === "admin";

/** Header and start-screen lines that name who is logged in. */
function showWho(): void {
  const on = auth.loginOn && !!auth.user;
  $("btnLogout").hidden = !on;
  $("btnLogout").textContent = "👤 " + auth.user;
  $("btnLogout").title = "Đăng xuất " + auth.user;
  $("whoLine").hidden = !on;
  $("whoName").textContent = "Đang đăng nhập: " + auth.user;
  // CSS hides what the role may not do; Rust refuses it anyway.
  document.body.dataset.role = auth.role;
}

/** Resolves once nobody needs to log in, or the right password was typed. */
export async function ensureLogin(): Promise<void> {
  auth = await api.authState();
  showWho();
  if (!auth.loginOn || auth.user) return;
  $("shell").hidden = true;
  $("chooser").hidden = true;
  $("loginScreen").hidden = false;
  $("loginName").innerHTML = auth.users.map((u) => "<option>" + esc(u.name) + "</option>").join("");
  $<HTMLInputElement>("loginPw").value = "";
  $("loginErr").textContent = "";
  setTimeout(() => $("loginPw").focus(), 50);
  await new Promise<void>((resolve) => {
    const go = async () => {
      try {
        auth = await api.login($<HTMLSelectElement>("loginName").value, $<HTMLInputElement>("loginPw").value);
      } catch (e) {
        $("loginErr").textContent = errText(e);
        $<HTMLInputElement>("loginPw").select();
        return;
      }
      $("btnLogin").removeEventListener("click", click);
      $("loginPw").removeEventListener("keydown", key);
      $("loginScreen").hidden = true;
      showWho();
      resolve();
    };
    const click = () => void go();
    const key = (e: KeyboardEvent) => { if (e.key === "Enter") void go(); };
    $("btnLogin").addEventListener("click", click);
    $("loginPw").addEventListener("keydown", key);
  });
}

export async function logout(): Promise<void> {
  auth = await api.logout();
}

// ---------- tài khoản ----------

export function renderAccounts(): void {
  const admin = isAdmin();
  const list = admin ? auth.users : auth.users.filter((u) => u.name === auth.user);
  $("accCard").innerHTML = '<div class="label">Tài khoản đăng nhập</div>' +
    '<p class="small muted" style="margin:6px 0 10px">' + (auth.loginOn
      ? "Mở app phải đăng nhập. Lịch sử sửa chữa ghi tên người làm." + (admin ? " " + ROLE_HELP : "")
      : "Chưa có tài khoản nên app mở không cần đăng nhập. Thêm tài khoản đầu tiên để bật đăng nhập, tài khoản này là admin.") + "</p>" +
    list.map((u) =>
      '<div class="acc-row"><div class="acc-name">' + esc(u.name) + (u.name === auth.user ? ' <span class="tag">đang dùng</span>' : "") + "</div>" +
      (admin
        ? '<select class="acc-role" data-acc-role="' + esc(u.name) + '" aria-label="Quyền của ' + esc(u.name) + '">' +
          (Object.keys(ROLES) as Role[]).map((r) => "<option value='" + r + "'" + (r === u.role ? " selected" : "") + ">" + ROLES[r] + "</option>").join("") + "</select>"
        : '<span class="tag">' + ROLES[u.role] + "</span>") +
      '<div class="acc-btns"><button class="btn ghost small" type="button" data-acc-pw="' + esc(u.name) + '">Đổi mật khẩu</button>' +
      (admin ? '<button class="btn ghost small" type="button" data-acc-del="' + esc(u.name) + '">Xóa</button>' : "") + "</div></div>").join("") +
    (admin ? '<div class="row" style="margin-top:10px"><button class="btn" type="button" data-acc-add="1">+ Thêm tài khoản</button></div>' : "");
}

async function onRoleChange(sel: HTMLSelectElement): Promise<void> {
  try {
    auth = await api.saveUser(sel.dataset.accRole!, "", sel.value as Role);
    showWho();
    toast("Đã đổi quyền " + sel.dataset.accRole + " thành " + ROLES[sel.value as Role]);
  } catch (e) {
    toast(errText(e));
  }
  renderAccounts();
}

async function askAccount(name: string | null): Promise<void> {
  const ok = await confirmDialog(name ? "Đổi mật khẩu" : "Thêm tài khoản",
    (name ? "<p style='margin:0 0 10px'>Tài khoản <b>" + esc(name) + "</b></p>"
      : '<label class="field"><span>Tên đăng nhập</span><input type="text" id="accName" maxlength="40" placeholder="Ví dụ: Đức"></label>' +
        (auth.loginOn ? '<label class="field" style="margin-top:10px"><span>Quyền</span><select id="accRole">' +
          (Object.keys(ROLES) as Role[]).map((r) => "<option value='" + r + "'" + (r === "nhanvien" ? " selected" : "") + ">" + ROLES[r] + "</option>").join("") + "</select></label>" : "")) +
    '<label class="field" style="margin-top:10px"><span>Mật khẩu mới (ít nhất 4 ký tự)</span><input type="password" id="accPw" autocomplete="new-password"></label>' +
    (auth.loginOn ? "" : '<p class="small muted" style="margin:8px 0 0">Tài khoản đầu tiên là admin. Sau khi thêm, lần mở app sau phải đăng nhập.</p>'), name ? "Lưu" : "Thêm");
  if (!ok) return;
  const pw = $<HTMLInputElement>("accPw").value;
  if (pw.length < 4) { toast("Mật khẩu ít nhất 4 ký tự."); return; }
  try {
    const role = !name && auth.loginOn ? $<HTMLSelectElement>("accRole").value as Role : null;
    auth = await api.saveUser(name ?? $<HTMLInputElement>("accName").value, pw, role);
    showWho();
    toast(name ? "Đã đổi mật khẩu" : "Đã thêm tài khoản");
  } catch (e) {
    toast(errText(e));
  }
  renderAccounts();
}

async function onAccClick(e: Event): Promise<void> {
  const b = (e.target as HTMLElement).closest<HTMLElement>("[data-acc-add],[data-acc-pw],[data-acc-del]");
  if (!b) return;
  if (b.dataset.accAdd) return askAccount(null);
  if (b.dataset.accPw) return askAccount(b.dataset.accPw);
  const name = b.dataset.accDel!;
  const last = auth.users.length === 1;
  if (!(await confirmDialog("Xóa tài khoản", "<p style='margin:0'>Xóa tài khoản <b>" + esc(name) + "</b>?" +
    (last ? " Đây là tài khoản cuối: app sẽ mở không cần đăng nhập." : "") + " Lịch sử cũ vẫn giữ tên này.</p>", "Xóa"))) return;
  try {
    auth = await api.deleteUser(name);
    showWho();
  } catch (err) {
    toast(errText(err));
  }
  renderAccounts();
}

// ---------- lịch sử ----------

const ACTION: Record<string, string> = { them: "Thêm", sua: "Sửa", xoa: "Xóa", them_hinh: "Thêm hình", xoa_hinh: "Xóa hình" };
const FIELD: [string, string][] = [
  ["date", "Ngày"], ["type", "Loại"], ["fund", "Quỹ"], ["from_fund", "Từ quỹ"], ["to_fund", "Đến quỹ"], ["amount", "Số tiền"],
  ["qty", "Số lượng"], ["dvt", "Đơn vị"], ["dongia", "Đơn giá"], ["noidung", "Nội dung"], ["danhmuc", "Danh mục"],
  ["nguoigd", "Người GD"], ["ghichu", "Ghi chú"], ["hoso", "Hồ sơ"], ["cho", "Chờ giải chi"], ["da_ve", "Đã giải chi"],
];
type Row = Record<string, string | number | null>;
const parse = (s: string | null): Row | null => (s ? JSON.parse(s) : null);

function fmt(k: string, v: string | number | null | undefined): string {
  if (v == null || v === "") return "—";
  if (k === "amount" || k === "dongia") return money(Number(v));
  if (k === "date" || k === "da_ve") return dmy(String(v));
  if (k === "fund" || k === "from_fund" || k === "to_fund") return FUNDS[String(v)] || String(v);
  if (k === "hoso" || k === "cho") return v ? "Có" : "Không";
  if (k === "type") return ({ thu: "Thu", chi: "Chi", chuyen: "Chuyển quỹ" } as Record<string, string>)[String(v)] || String(v);
  return String(v);
}

function change(h: HistoryRow): string {
  const b = parse(h.before), a = parse(h.after);
  if (h.action === "them_hinh") return "Hình “" + esc(String(a?.name ?? "")) + "”";
  if (h.action === "xoa_hinh") return "Hình “" + esc(String(b?.name ?? "")) + "”";
  if (!a || !b) return esc(fmt("amount", (a || b)?.amount ?? null));
  return FIELD.filter(([k]) => String(b[k] ?? "") !== String(a[k] ?? ""))
    .map(([k, l]) => l + ": <s class='muted'>" + esc(fmt(k, b[k])) + "</s> → <b>" + esc(fmt(k, a[k])) + "</b>").join("<br>");
}

function histRows(list: HistoryRow[], withTx = true): string {
  // Picture rows carry no nội dung: borrow it from another row of the same transaction.
  const names: Record<string, Row> = {};
  for (const h of list) { const r = parse(h.after) || parse(h.before); if (r?.noidung != null) names[h.txId] ??= r; }
  return list.map((h) => {
    const r = names[h.txId];
    const when = new Date(h.at);
    return "<tr><td class='num small'>" + dmy(localIso(when)) + " " + when.toTimeString().slice(0, 5) + "</td><td>" + esc(h.user || "—") + "</td>" +
      "<td><span class='tag" + (h.action === "xoa" ? " chuyen" : "") + "'>" + (ACTION[h.action] || esc(h.action)) + "</span></td>" +
      (withTx ? "<td>" + esc(String(r?.noidung ?? "")) + (r?.date ? "<div class='small muted'>" + dmy(String(r.date)) + "</div>" : "") + "</td>" : "") +
      "<td class='small'>" + change(h) + "</td></tr>";
  }).join("");
}

const localIso = (d: Date) => d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");

/** Changes to rows of the open fund (a transfer counts for both funds). Picture rows follow their transaction. */
export async function renderHistory(): Promise<void> {
  const all = await api.history(null);
  const mine = new Set<string>();
  for (const h of all) {
    const r = parse(h.after) || parse(h.before);
    if (r && [r.fund, r.from_fund, r.to_fund].includes(app.mode)) mine.add(h.txId);
  }
  const list = all.filter((h) => mine.has(h.txId));
  $("histSummary").textContent = list.length
    ? list.length + " thao tác gần nhất trên " + FUNDS[app.mode!] + (auth.loginOn ? "" : " · chưa bật đăng nhập nên chưa có tên người làm")
    : "Chưa có thao tác nào được ghi lại.";
  $("histBody").innerHTML = histRows(list) ||
    '<tr><td colspan="5"><div class="empty"><strong>Chưa có lịch sử</strong>Từ bản này, mỗi lần thêm, sửa, xóa giao dịch đều được ghi lại.</div></td></tr>';
}

/** The history of one transaction, from its edit sheet. */
export async function showTxHistory(txId: string): Promise<void> {
  try {
    const list = await api.history(txId);
    await confirmDialog("Lịch sử sửa giao dịch", list.length
      ? '<div class="table-wrap" style="margin-top:0"><table><thead><tr><th>Lúc</th><th>Người</th><th>Thao tác</th><th>Thay đổi</th></tr></thead><tbody>' +
        histRows(list, false) + "</tbody></table></div>"
      : "<p style='margin:0'>Chưa có thay đổi nào được ghi lại cho giao dịch này.</p>", "Đóng", false);
  } catch (e) {
    toast(errText(e));
  }
}

export function wireAuth(onLogout: () => void): void {
  $("accCard").addEventListener("click", (e) => void onAccClick(e));
  $("accCard").addEventListener("change", (e) => { const t = e.target as HTMLElement; if (t.matches("[data-acc-role]")) void onRoleChange(t as HTMLSelectElement); });
  document.querySelectorAll<HTMLElement>("[data-logout]").forEach((b) => b.addEventListener("click", () => void (async () => {
    if (await confirmDialog("Đăng xuất", "<p style='margin:0'>Đăng xuất <b>" + esc(auth.user) + "</b>? Lần sau mở sổ phải nhập mật khẩu.</p>", "Đăng xuất")) onLogout();
  })()));
}
