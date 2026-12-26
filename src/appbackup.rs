// SPDX-License-Identifier: AGPL-3.0-or-later
//! Application backup of kom, Windows side (the format and the checks are in the library: `kbak`, `settings`).
//!
//! The backup file is not a configuration file: it is a `.kbak` v1 file (encrypted, AES-256-GCM + scrypt, see
//! `src/kbak.rs`) holding every kom setting (`data/settings.json`: `HKCU\Software\kom` + *Start with Windows*).
//! - Export: tray menu *Application backup › Export settings (.kbak)...*: passphrase (twice), then file name.
//! - Restore: *Restore a backup...*: file, checks of the clear header (kom, version <= installed), passphrase,
//!   decryption + checksums, preview, automatic backup of the current state in
//!   `%LOCALAPPDATA%\kom\before-restore` (same passphrase, 10 kept), then the settings are written.
//! - Scheduled backup: off / at each kom start / daily (every 24 h while kom runs, checked every hour), to a
//!   folder (local, mapped drive or UNC path of a NAS / Windows server), N most recent kept (default 14).
//!   Its passphrase is stored encrypted for the Windows account (DPAPI, `BackupPassphrase`, never exported).
//!   Each written file is read back and checked. A failure is shown once (then again only after a success).
//! - Command line: `--export-settings <file>`, `--import-settings <file>` (passphrase: KOM_PASSPHRASE or the
//!   first line of the standard input), `--backup-now` (scheduled backup settings).

use super::*;
use kom::kbak;
use kom::settings::{self, Settings, APP, KEEP_CHOICES, KEEP_DEFAULT, SCHEDULE_DAILY, SCHEDULE_OFF, SCHEDULE_STARTUP};
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, ODS_FOCUS, ODS_SELECTED};

pub const ID_BACKUP_TIMER: usize = 2;
const IDM_BK_EXPORT: usize = 130;
const IDM_BK_RESTORE: usize = 131;
const IDM_BK_NOW: usize = 132;
const IDM_BK_DIR: usize = 133;
const IDM_BK_PASS: usize = 134;
const IDM_BK_OPEN: usize = 135;
const IDM_BK_SCHED: usize = 140;   // 140 off, 141 at startup, 142 daily
const IDM_BK_KEEP: usize = 150;    // 150.. = KEEP_CHOICES
const BEFORE_RESTORE_KEEP: u32 = 10;
const MAX_FILE: u64 = 32 << 20;
const MIN_PASS: usize = 8;

/// one backup operation at a time (dialogs or scheduled run)
static BUSY: AtomicBool = AtomicBool::new(false);

fn tr(fr: bool, f: &'static str, e: &'static str) -> &'static str { if fr { f } else { e } }

fn title(fr: bool) -> &'static str { tr(fr, "kom — sauvegarde de l'application", "kom — application backup") }

fn info(fr: bool, msg: &str, flags: u32) -> i32 { msgbox(msg, title(fr), flags | MB_TOPMOST | MB_SETFOREGROUND) }

// ---------- registry ----------

fn set_dword(name: &str, v: u32) {
    if let Some(k) = kom_key() {
        unsafe { RegSetValueExW(k, w(name).as_ptr(), 0, REG_DWORD, &v as *const u32 as *const u8, 4); RegCloseKey(k); }
    }
}

fn set_sz(name: &str, v: &str) {
    if let Some(k) = kom_key() { reg_set_sz(k, name, v); unsafe { RegCloseKey(k) }; }
}

fn set_bin(name: &str, v: &[u8]) {
    if let Some(k) = kom_key() {
        unsafe { RegSetValueExW(k, w(name).as_ptr(), 0, REG_BINARY, v.as_ptr(), v.len() as u32); RegCloseKey(k); }
    }
}

fn del(name: &str) {
    if let Some(k) = kom_key() { unsafe { RegDeleteValueW(k, w(name).as_ptr()); RegCloseKey(k); } }
}

fn get_bin(name: &str) -> Option<Vec<u8>> {
    let (key, val) = (w("Software\\kom"), w(name));
    let mut sz = 0u32;
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_BINARY, null_mut(), null_mut(), &mut sz) != ERROR_SUCCESS
            || sz == 0 || sz > 64 * 1024 { return None; }
        let mut b = vec![0u8; sz as usize];
        (RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_BINARY, null_mut(), b.as_mut_ptr() as *mut c_void, &mut sz)
            == ERROR_SUCCESS).then(|| { b.truncate(sz as usize); b })
    }
}

/// every kom setting, as the backup carries it
pub fn settings_read() -> Settings {
    Settings {
        speed: reg_get_dword("Speed"), putty_path: reg_get_sz("PuttyPath"), check_at_startup: reg_get_dword("CheckAtStartup"),
        theme: reg_get_dword("Theme"), update_repo: reg_get_sz("UpdateRepo"), start_with_windows: autostart_get(),
        backup_dir: reg_get_sz("BackupDir"), backup_keep: reg_get_dword("BackupKeep"), backup_schedule: reg_get_dword("BackupSchedule"),
    }.sanitized()
}

/// writes the present values, deletes the absent ones (= exactly the saved state); the stored passphrase of
/// the scheduled backups and the last backup result are kept
fn settings_apply(s: &Settings) {
    let d = |n: &str, v: Option<u32>| match v { Some(x) => set_dword(n, x), None => del(n) };
    let t = |n: &str, v: &Option<String>| match v { Some(x) => set_sz(n, x), None => del(n) };
    d("Speed", s.speed);
    t("PuttyPath", &s.putty_path);
    d("CheckAtStartup", s.check_at_startup);
    d("Theme", s.theme);
    t("UpdateRepo", &s.update_repo);
    t("BackupDir", &s.backup_dir);
    d("BackupKeep", s.backup_keep);
    d("BackupSchedule", s.backup_schedule);
    autostart_set(s.start_with_windows);
}

fn keep_get() -> u32 { reg_get_dword("BackupKeep").filter(|v| (1..=999).contains(v)).unwrap_or(KEEP_DEFAULT) }
fn schedule_get() -> u32 { reg_get_dword("BackupSchedule").filter(|v| *v <= SCHEDULE_DAILY).unwrap_or(SCHEDULE_OFF) }
fn dir_get() -> Option<String> { reg_get_sz("BackupDir").map(|d| d.trim().to_string()).filter(|d| !d.is_empty()) }

// ---------- passphrase of the scheduled backups (DPAPI, current Windows account) ----------

fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    unsafe {
        let inp = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out: CRYPT_INTEGER_BLOB = zeroed();
        let ok = if protect {
            CryptProtectData(&inp, w("kom backup").as_ptr(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&inp, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        if ok == 0 || out.pbData.is_null() { return None; }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as HLOCAL);
        Some(v)
    }
}

fn sched_pass_get() -> Option<String> {
    get_bin("BackupPassphrase").and_then(|b| dpapi(&b, false)).and_then(|p| String::from_utf8(p).ok()).filter(|p| !p.is_empty())
}

fn sched_pass_set(p: &str) -> bool {
    match dpapi(p.as_bytes(), true) { Some(b) => { set_bin("BackupPassphrase", &b); true } None => false }
}

// ---------- files ----------

fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// current offset of the local time from UTC, in minutes
fn utc_offset_min() -> i32 {
    unsafe {
        let mut u: FILETIME = zeroed();
        GetSystemTimeAsFileTime(&mut u);
        let mut l: FILETIME = zeroed();
        if FileTimeToLocalFileTime(&u, &mut l) == 0 { return 0; }
        let v = |f: &FILETIME| ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64;
        ((v(&l) - v(&u)) as f64 / 600_000_000.0).round() as i32
    }
}

fn host() -> String { std::env::var("COMPUTERNAME").ok().filter(|h| !h.is_empty()).unwrap_or_else(|| "host".into()) }

fn local_dir() -> String {
    let mut p = [0u16; MAX_PATH as usize];
    unsafe { SHGetFolderPathW(null_mut(), (CSIDL_LOCAL_APPDATA | CSIDL_FLAG_CREATE) as i32, null_mut(), 0, p.as_mut_ptr()) };
    format!("{}\\kom", from_w(&p))
}

fn before_restore_dir() -> String { format!("{}\\before-restore", local_dir()) }

fn join(dir: &str, name: &str) -> String { format!("{}\\{name}", dir.trim_end_matches(['\\', '/'])) }

/// the backup file of the current settings, and its standard name
fn build(pass: &str, fr: bool) -> Result<(Vec<u8>, String), String> {
    let now = now_unix();
    let (created, stamp) = kbak::timestamps(now, utc_offset_min());
    let h = host();
    let (salt, nonce) = kbak::random().map_err(|e| e.text(fr))?;
    let json = settings_read().to_json();
    let f = kbak::write(APP, VERSION, &created, &h, now.max(0) as u64, &[("data/settings.json", &json)], pass, salt, nonce)
        .map_err(|e| e.text(fr))?;
    Ok((f, kbak::file_name(APP, &h, &stamp, VERSION)))
}

/// written next to the target then renamed: never a half-written backup under the final name
fn write_file(path: &str, data: &[u8]) -> Result<(), String> {
    let tmp = format!("{path}.tmp");
    let r = std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, path));
    if r.is_err() { let _ = std::fs::remove_file(&tmp); }
    r.map_err(|e| format!("{path} : {e}"))
}

/// decryption and checks of a backup file; returns its header and its settings
fn open_backup(bytes: &[u8], pass: &str) -> Result<(kbak::Header, Settings), kbak::Error> {
    let (h, items) = kbak::read(bytes, APP, VERSION, pass)?;
    let (_, data) = items.iter().find(|(p, _)| p == "data/settings.json")
        .ok_or_else(|| kbak::Error::Integrity("data/settings.json".into()))?;
    let s = Settings::from_json(data).map_err(|e| kbak::Error::Integrity(format!("settings.json: {e}")))?;
    Ok((h, s))
}

/// backup to a folder + retention + the written file read back and checked; returns its path
fn backup_to_dir(dir: &str, pass: &str, keep: u32, fr: bool) -> Result<String, String> {
    let (f, name) = build(pass, fr)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{dir} : {e}"))?;
    let path = join(dir, &name);
    write_file(&path, &f)?;
    let back = std::fs::read(&path).map_err(|e| format!("{path} : {e}"))?;
    open_backup(&back, pass).map_err(|e| format!("{path} : {}", e.text(fr)))?;
    let names: Vec<String> = std::fs::read_dir(dir).map(|r| r.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
        .unwrap_or_default();
    for n in settings::retention(&names, APP, &kbak::host_slug(&host()), keep) {
        if std::fs::remove_file(join(dir, &n)).is_ok() { log_text(&format!("backup retention: removed {n}")); }
    }
    Ok(path)
}

fn restore(s: &Settings, pass: &str, fr: bool) -> Result<String, String> {
    let pre = backup_to_dir(&before_restore_dir(), pass, BEFORE_RESTORE_KEEP, fr)
        .map_err(|e| format!("{}\n{e}", tr(fr, "Sauvegarde de l'état actuel impossible : rien n'a été restauré.",
                                            "Backup of the current state failed: nothing was restored.")))?;
    settings_apply(s);
    log_text(&format!("settings restored (current state saved in {pre})"));
    Ok(pre)
}

/// writes then deletes a small file in the folder
fn test_dir(dir: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{dir} : {e}"))?;
    let p = join(dir, &format!(".kom-test-{}.tmp", std::process::id()));
    std::fs::write(&p, b"kom").and_then(|_| std::fs::remove_file(&p)).map_err(|e| format!("{dir} : {e}"))
}

// ---------- scheduled backup ----------

/// to the destination folder with the stored passphrase; records the result
fn run_to_destination(fr: bool) -> Result<String, String> {
    let r = (|| {
        let dir = dir_get().ok_or_else(|| tr(fr, "Aucun dossier de destination choisi.", "No destination folder chosen.").to_string())?;
        let pass = sched_pass_get().ok_or_else(|| tr(fr, "Aucune phrase de passe enregistrée pour les sauvegardes planifiées.",
                                                     "No passphrase saved for the scheduled backups.").to_string())?;
        backup_to_dir(&dir, &pass, keep_get(), fr)
    })();
    match &r {
        Ok(p) => {
            set_sz("BackupLastOk", &now_unix().to_string());
            set_sz("BackupLastResult", &format!("ok|{p}"));
            log_text(&format!("backup written: {p}"));
        }
        Err(e) => {
            set_sz("BackupLastResult", &format!("error|{}", e.replace(['\r', '\n'], " ")));
            log_text(&format!("backup failed: {e}"));
        }
    }
    r
}

/// at start and every hour: runs the scheduled backup when it is due (in a thread: a NAS may be slow)
pub fn scheduled_check(at_start: bool) {
    let last = reg_get_sz("BackupLastOk").and_then(|s| s.parse::<i64>().ok());
    if !settings::backup_due(schedule_get(), last, now_unix(), at_start) { return; }
    if BUSY.swap(true, Ordering::SeqCst) { return; }
    std::thread::spawn(|| {
        let fr = lang_fr();
        let failed_before = reg_get_sz("BackupLastResult").is_some_and(|r| r.starts_with("error|"));
        let r = run_to_destination(fr);
        BUSY.store(false, Ordering::SeqCst);
        if let Err(e) = r {
            if !failed_before {   // shown once; again only after a success
                info(fr, &format!("{}\n\n{e}", tr(fr, "La sauvegarde planifiée de kom a échoué.", "The scheduled kom backup failed.")),
                     MB_OK | MB_ICONWARNING);
            }
        }
    });
}

// ---------- dialogs ----------

/// topmost owner brought to the foreground, so that a dialog is never hidden behind other windows
struct Owner(HWND);
impl Owner {
    fn new() -> Owner {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w("STATIC").as_ptr(), w(APP_NAME).as_ptr(), WS_POPUP,
                                    0, 0, 0, 0, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            if !h.is_null() { ShowWindow(h, SW_SHOW); SetForegroundWindow(h); }
            Owner(h)
        }
    }
}
impl Drop for Owner { fn drop(&mut self) { if !self.0.is_null() { unsafe { DestroyWindow(self.0) }; } } }

fn file_dialog(save: bool, fr: bool, default_name: &str) -> Option<String> {
    let owner = Owner::new();
    let mut file = [0u16; 1024];
    for (i, c) in default_name.encode_utf16().take(1000).enumerate() { file[i] = c; }
    let filter: Vec<u16> = format!("{}\0*.kbak\0{}\0*.*\0\0", tr(fr, "Sauvegarde kom (*.kbak)", "kom backup (*.kbak)"),
                                   tr(fr, "Tous les fichiers (*.*)", "All files (*.*)")).encode_utf16().collect();
    let t = w(if save { tr(fr, "Enregistrer la sauvegarde des réglages de kom", "Save the kom settings backup") }
              else { tr(fr, "Choisir la sauvegarde de kom à restaurer", "Choose the kom backup to restore") });
    let ext = w("kbak");
    unsafe {
        let mut o: OPENFILENAMEW = zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = owner.0;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrFile = file.as_mut_ptr();
        o.nMaxFile = file.len() as u32;
        o.lpstrTitle = t.as_ptr();
        o.lpstrDefExt = ext.as_ptr();
        o.Flags = OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST };
        let ok = if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) } != 0;
        if !ok {
            let err = CommDlgExtendedError();
            if err != 0 { info(fr, &format!("{} (0x{err:X}).", tr(fr, "Ouverture du sélecteur de fichier impossible", "Could not open the file dialog")), MB_OK | MB_ICONERROR); }
            return None;
        }
    }
    Some(from_w(&file))
}

fn folder_dialog(fr: bool) -> Option<String> {
    let owner = Owner::new();
    let mut name = [0u16; MAX_PATH as usize];
    let t = w(tr(fr, "Dossier des sauvegardes planifiées de kom (local, lecteur réseau ou chemin \\\\serveur\\partage) :",
                 "Folder of the scheduled kom backups (local, network drive or \\\\server\\share path):"));
    unsafe {
        let mut b: BROWSEINFOW = zeroed();
        b.hwndOwner = owner.0;
        b.pszDisplayName = name.as_mut_ptr();
        b.lpszTitle = t.as_ptr();
        b.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX;
        let pidl = SHBrowseForFolderW(&b);
        if pidl.is_null() { return None; }
        let mut path = [0u16; MAX_PATH as usize];
        let ok = SHGetPathFromIDListW(pidl, path.as_mut_ptr()) != 0;
        CoTaskMemFree(pidl as *const c_void);
        ok.then(|| from_w(&path)).filter(|p| !p.is_empty())
    }
}

// passphrase window, light or dark like the notification, French or English

const IDC_PASS1: i32 = 11;
const IDC_PASS2: i32 = 12;

struct PassDlg {
    new: bool, fr: bool, light: bool, done: bool, pass: Option<String>,
    e1: HWND, e2: HWND, err: HWND, bg: HBRUSH, edit_bg: HBRUSH,
}

fn colors(light: bool) -> (u32, u32, u32, u32) {   // background, edit background, text, error text (contrast >= 4.5:1)
    if light { (rgb(250, 250, 250), rgb(255, 255, 255), rgb(24, 26, 28), rgb(176, 0, 32)) }
    else { (rgb(32, 36, 40), rgb(22, 25, 28), rgb(235, 238, 240), rgb(255, 138, 128)) }
}

fn get_text(h: HWND) -> String {
    let mut b = vec![0u16; 1024];
    let n = unsafe { GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

unsafe fn pass_ok(h: HWND, d: &mut PassDlg) {
    let p1 = get_text(d.e1);
    let msg = if d.new && p1.chars().count() < MIN_PASS {
        Some(tr(d.fr, "8 caractères minimum.", "At least 8 characters."))
    } else if d.new && p1 != get_text(d.e2) {
        Some(tr(d.fr, "Les deux saisies sont différentes.", "The two entries differ."))
    } else if p1.is_empty() {
        Some(tr(d.fr, "Saisir la phrase de passe.", "Enter the passphrase."))
    } else { None };
    match msg {
        Some(m) => { SetWindowTextW(d.err, w(m).as_ptr()); SetFocus(d.e1); }
        None => { d.pass = Some(p1); d.done = true; DestroyWindow(h); }
    }
}

unsafe extern "system" fn pass_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(d) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *mut PassDlg).as_mut() else { return DefWindowProcW(h, m, wp, lp) };
    let (bg, edit_bg, text, err) = colors(d.light);
    match m {
        WM_COMMAND => {
            match (wp & 0xffff) as i32 {
                IDOK => pass_ok(h, d),
                IDCANCEL => { d.done = true; DestroyWindow(h); }
                _ => {}
            }
            return 0;
        }
        WM_CLOSE => { d.done = true; DestroyWindow(h); return 0; }
        WM_ERASEBKGND => {
            let mut rc: RECT = zeroed();
            GetClientRect(h, &mut rc);
            FillRect(wp as HDC, &rc, d.bg);
            return 1;
        }
        WM_CTLCOLORSTATIC => {
            SetTextColor(wp as HDC, if lp as HWND == d.err { err } else { text });
            SetBkColor(wp as HDC, bg);
            return d.bg as LRESULT;
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(wp as HDC, text);
            SetBkColor(wp as HDC, edit_bg);
            return d.edit_bg as LRESULT;
        }
        WM_DRAWITEM => {
            let di = &*(lp as *const DRAWITEMSTRUCT);
            let ok = di.CtlID as i32 == IDOK;
            let pressed = di.itemState & ODS_SELECTED != 0;
            let fill = match (ok, d.light) {
                (true, _) => if pressed { rgb(0, 95, 170) } else { rgb(0, 120, 212) },
                (false, true) => if pressed { rgb(205, 209, 214) } else { rgb(225, 228, 232) },
                (false, false) => if pressed { rgb(80, 87, 94) } else { rgb(60, 66, 72) },
            };
            let b = CreateSolidBrush(fill);
            FillRect(di.hDC, &di.rcItem, b);
            DeleteObject(b);
            SetBkMode(di.hDC, TRANSPARENT as i32);
            SetTextColor(di.hDC, if ok { rgb(255, 255, 255) } else { text });
            let mut rc = di.rcItem;
            draw_center(di.hDC, &get_text(di.hwndItem), &mut rc);
            if di.itemState & ODS_FOCUS != 0 { let mut f = di.rcItem; InflateRect(&mut f, -3, -3); DrawFocusRect(di.hDC, &f); }
            return 1;
        }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}

/// modal passphrase window; `new` = typed twice, 8 characters minimum. None = cancelled
fn pass_dialog(fr: bool, caption: &str, intro: &str, new: bool) -> Option<String> {
    static REG: AtomicBool = AtomicBool::new(false);
    unsafe {
        let inst = GetModuleHandleW(null());
        let cls = w("kom_pass");
        if !REG.swap(true, Ordering::SeqCst) {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(pass_proc);
            wc.hInstance = inst;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.hIcon = LoadIconW(inst, 1 as PCWSTR);
            wc.lpszClassName = cls.as_ptr();
            RegisterClassW(&wc);
        }
        let light = theme_light();
        let (bg, edit_bg, _, _) = colors(light);
        let d = Box::into_raw(Box::new(PassDlg {
            new, fr, light, done: false, pass: None, e1: null_mut(), e2: null_mut(), err: null_mut(),
            bg: CreateSolidBrush(bg), edit_bg: CreateSolidBrush(edit_bg),
        }));
        let (cw, pad) = (460, 16);
        let intro_h = 72;
        let mut y = pad + intro_h + 8;
        let fields_h = if new { 2 * (20 + 28 + 8) } else { 20 + 28 + 8 };
        let ch = y + fields_h + 24 + 12 + 32 + pad;
        let (style, ex) = (WS_POPUP | WS_CAPTION | WS_SYSMENU, WS_EX_TOPMOST | WS_EX_DLGMODALFRAME);
        let mut rc = RECT { left: 0, top: 0, right: cw, bottom: ch };
        AdjustWindowRectEx(&mut rc, style, 0, ex);
        let mut wa: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as *mut c_void, 0);
        let (ww, wh) = (rc.right - rc.left, rc.bottom - rc.top);
        let h = CreateWindowExW(ex, cls.as_ptr(), w(caption).as_ptr(), style,
                                wa.left + (wa.right - wa.left - ww) / 2, wa.top + (wa.bottom - wa.top - wh) / 2, ww, wh,
                                null_mut(), null_mut(), inst, null());
        if h.is_null() {
            let d = Box::from_raw(d);
            DeleteObject(d.bg); DeleteObject(d.edit_bg);
            return None;
        }
        SetWindowLongPtrW(h, GWLP_USERDATA, d as isize);
        let dark: u32 = (!light) as u32;   // DWMWA_USE_IMMERSIVE_DARK_MODE: title bar follows the theme
        DwmSetWindowAttribute(h, 20, &dark as *const u32 as *const c_void, 4);
        let fnt = CreateFontW(-14, 0, 0, 0, FW_NORMAL as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, w("Segoe UI").as_ptr());
        let child = |class: &str, text: &str, style: u32, x: i32, y: i32, cw_: i32, ch_: i32, id: i32| -> HWND {
            let c = CreateWindowExW(if class == "EDIT" { WS_EX_CLIENTEDGE } else { 0 }, w(class).as_ptr(), w(text).as_ptr(),
                                    WS_CHILD | WS_VISIBLE | style, x, y, cw_, ch_, h, id as isize as HMENU, inst, null());
            SendMessageW(c, WM_SETFONT, fnt as WPARAM, 1);
            c
        };
        let fw = cw - 2 * pad;
        child("STATIC", intro, 0, pad, pad, fw, intro_h, -1);
        let edit = WS_TABSTOP | WS_BORDER | (ES_PASSWORD | ES_AUTOHSCROLL) as u32;
        child("STATIC", tr(fr, "Phrase de passe", "Passphrase"), 0, pad, y, fw, 20, -1);
        (*d).e1 = child("EDIT", "", edit, pad, y + 20, fw, 28, IDC_PASS1);
        y += 20 + 28 + 8;
        if new {
            child("STATIC", tr(fr, "Confirmer la phrase de passe", "Confirm the passphrase"), 0, pad, y, fw, 20, -1);
            (*d).e2 = child("EDIT", "", edit, pad, y + 20, fw, 28, IDC_PASS2);
            y += 20 + 28 + 8;
        }
        (*d).err = child("STATIC", "", 0, pad, y, fw, 24, -1);
        y += 24 + 12;
        let btn = WS_TABSTOP | BS_OWNERDRAW as u32;
        child("BUTTON", tr(fr, "Annuler", "Cancel"), btn, cw - pad - 110, y, 110, 32, IDCANCEL);
        child("BUTTON", "OK", btn, cw - pad - 110 - 8 - 110, y, 110, 32, IDOK);
        for e in [(*d).e1, (*d).e2] { if !e.is_null() { SendMessageW(e, EM_SETLIMITTEXT, 256, 0); } }
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetFocus((*d).e1);
        let mut m: MSG = zeroed();
        // `done` is set by pass_proc (same thread, through the window data pointer)
        while !std::ptr::read_volatile(&(*d).done) {
            if GetMessageW(&mut m, null_mut(), 0, 0) <= 0 { break; }
            if IsDialogMessageW(h, &m) == 0 { TranslateMessage(&m); DispatchMessageW(&m); }
        }
        if IsWindow(h) != 0 { DestroyWindow(h); }
        let d = Box::from_raw(d);
        DeleteObject(d.bg); DeleteObject(d.edit_bg); DeleteObject(fnt);
        d.pass
    }
}

// ---------- menu flows (each in its own thread, see `command`) ----------

fn export_flow(fr: bool) {
    let Some(pass) = pass_dialog(fr, tr(fr, "kom — exporter les réglages", "kom — export the settings"),
        tr(fr, "Tous les réglages de kom vont dans un fichier .kbak chiffré (ce n'est pas un fichier de configuration). \
                Choisir sa phrase de passe (8 caractères minimum) et la noter : sans elle, la sauvegarde est illisible.",
              "Every kom setting goes into an encrypted .kbak file (not a configuration file). \
                Choose its passphrase (at least 8 characters) and keep it: without it the backup cannot be read."), true)
    else { return };
    let r = build(&pass, fr).and_then(|(f, name)| {
        let Some(path) = file_dialog(true, fr, &name) else { return Ok(None) };
        write_file(&path, &f).map(|_| Some(path))
    });
    match r {
        Ok(Some(p)) => { log_text(&format!("settings exported: {p}")); info(fr, &format!("{}\n{p}", tr(fr, "Réglages exportés :", "Settings exported:")), MB_OK | MB_ICONINFORMATION); }
        Ok(None) => {}
        Err(e) => { info(fr, &format!("{}\n\n{e}", tr(fr, "Export impossible.", "Export failed.")), MB_OK | MB_ICONERROR); }
    }
}

fn restore_flow(fr: bool) {
    let Some(path) = file_dialog(false, fr, "") else { return };
    let bytes = match std::fs::metadata(&path).map(|m| m.len()) {
        Ok(n) if n > MAX_FILE => Err(format!("{path} : {n} bytes")),
        _ => std::fs::read(&path).map_err(|e| format!("{path} : {e}")),
    };
    let bytes = match bytes { Ok(b) => b, Err(e) => { info(fr, &e, MB_OK | MB_ICONERROR); return; } };
    // clear header first: another application or a newer version is refused before asking anything
    let h = match kbak::read_header(&bytes, APP, VERSION) {
        Ok((h, _, _)) => h,
        Err(e) => { info(fr, &format!("{}\n{path}\n\n{}", tr(fr, "Restauration refusée :", "Restore refused:"), e.text(fr)), MB_OK | MB_ICONERROR); return; }
    };
    let about = if fr { format!("Sauvegarde du {} — poste {} — kom {}.", h.created, h.host, h.version) }
                else { format!("Backup of {} — computer {} — kom {}.", h.created, h.host, h.version) };
    let (pass, s) = loop {
        let Some(pass) = pass_dialog(fr, tr(fr, "kom — restaurer une sauvegarde", "kom — restore a backup"),
                                     &format!("{about}\n{}", tr(fr, "Phrase de passe de cette sauvegarde :", "Passphrase of this backup:")), false)
        else { return };
        match open_backup(&bytes, &pass) {
            Ok((_, s)) => break (pass, s),
            Err(kbak::Error::PassOrAltered) => {
                if info(fr, &kbak::Error::PassOrAltered.text(fr), MB_RETRYCANCEL | MB_ICONWARNING) != IDRETRY { return; }
            }
            Err(e) => { info(fr, &format!("{}\n\n{}", tr(fr, "Restauration refusée :", "Restore refused:"), e.text(fr)), MB_OK | MB_ICONERROR); return; }
        }
    };
    let q = if fr {
        format!("{about}\nIntégrité vérifiée (déchiffrement, sha256 de l'archive et du contenu).\n\nRéglages de la sauvegarde :\n{}\n\
                 L'état actuel sera d'abord sauvegardé (même phrase de passe) dans :\n{}\n\nRestaurer ces réglages ?", s.describe(true), before_restore_dir())
    } else {
        format!("{about}\nIntegrity checked (decryption, sha256 of the archive and of its content).\n\nSettings in the backup:\n{}\n\
                 The current state will be saved first (same passphrase) in:\n{}\n\nRestore these settings?", s.describe(false), before_restore_dir())
    };
    if info(fr, &q, MB_YESNO | MB_ICONQUESTION) != IDYES { return; }
    match restore(&s, &pass, fr) {
        Ok(pre) => { info(fr, &format!("{}\n{pre}", tr(fr, "Réglages restaurés. État précédent sauvegardé dans :", "Settings restored. Previous state saved in:")), MB_OK | MB_ICONINFORMATION); }
        Err(e) => { info(fr, &e, MB_OK | MB_ICONERROR); }
    }
}

/// destination folder chosen and tested (a file written then deleted)
fn dir_flow(fr: bool) -> bool {
    let Some(dir) = folder_dialog(fr) else { return false };
    match test_dir(&dir) {
        Ok(()) => { set_sz("BackupDir", &dir); log_text(&format!("backup folder: {dir}")); true }
        Err(e) => {
            info(fr, &format!("{}\n\n{e}", tr(fr, "Écriture impossible dans ce dossier : il n'a pas été retenu.", "Cannot write to this folder: it was not kept.")), MB_OK | MB_ICONERROR);
            false
        }
    }
}

fn pass_flow(fr: bool) -> bool {
    let Some(p) = pass_dialog(fr, tr(fr, "kom — phrase de passe des sauvegardes planifiées", "kom — passphrase of the scheduled backups"),
        tr(fr, "Phrase de passe qui chiffre les sauvegardes planifiées (8 caractères minimum). kom la garde chiffrée pour ce compte \
                Windows (DPAPI) ; notez-la : elle sera demandée pour restaurer.",
              "Passphrase that encrypts the scheduled backups (at least 8 characters). kom keeps it encrypted for this Windows \
                account (DPAPI); keep it: it is asked for when restoring."), true)
    else { return false };
    if sched_pass_set(&p) { log_text("backup passphrase saved"); true }
    else { info(fr, tr(fr, "Enregistrement de la phrase de passe impossible (DPAPI).", "Could not save the passphrase (DPAPI)."), MB_OK | MB_ICONERROR); false }
}

fn now_flow(fr: bool) {
    match run_to_destination(fr) {
        Ok(p) => { info(fr, &format!("{}\n{p}", tr(fr, "Sauvegarde écrite et relue :", "Backup written and read back:")), MB_OK | MB_ICONINFORMATION); }
        Err(e) => { info(fr, &format!("{}\n\n{e}", tr(fr, "Sauvegarde impossible.", "Backup failed.")), MB_OK | MB_ICONERROR); }
    }
}

/// turning the schedule on asks for what is missing (folder, passphrase), then offers a first backup
fn schedule_flow(fr: bool, v: u32) {
    if v != SCHEDULE_OFF {
        if dir_get().is_none() && !dir_flow(fr) { return; }
        if sched_pass_get().is_none() && !pass_flow(fr) { return; }
    }
    set_dword("BackupSchedule", v);
    log_text(&format!("backup schedule {v}"));
    if v != SCHEDULE_OFF && info(fr, tr(fr, "Sauvegarde planifiée activée. Faire une première sauvegarde maintenant ?",
                                         "Scheduled backup turned on. Make a first backup now?"), MB_YESNO | MB_ICONQUESTION) == IDYES {
        now_flow(fr);
    }
}

fn spawn(f: impl FnOnce(bool) + Send + 'static) {
    let fr = lang_fr();
    if BUSY.swap(true, Ordering::SeqCst) {
        std::thread::spawn(move || { info(fr, tr(fr, "Une opération de sauvegarde est déjà en cours.", "A backup operation is already running."), MB_OK | MB_ICONINFORMATION); });
        return;
    }
    std::thread::spawn(move || unsafe {
        let co = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);   // shell dialogs need an STA
        f(fr);
        if co >= 0 { CoUninitialize(); }
        BUSY.store(false, Ordering::SeqCst);
    });
}

/// tray menu command; false = not a backup command
pub fn command(id: usize) -> bool {
    match id {
        IDM_BK_EXPORT => spawn(export_flow),
        IDM_BK_RESTORE => spawn(restore_flow),
        IDM_BK_NOW => spawn(now_flow),
        IDM_BK_DIR => spawn(|fr| { if dir_flow(fr) { info(fr, tr(fr, "Dossier testé (écriture possible) et retenu.", "Folder tested (writable) and kept."), MB_OK | MB_ICONINFORMATION); } }),
        IDM_BK_PASS => spawn(|fr| { pass_flow(fr); }),
        IDM_BK_OPEN => if let Some(d) = dir_get() {
            unsafe { ShellExecuteW(null_mut(), w("open").as_ptr(), w(&d).as_ptr(), null(), null(), SW_SHOWNORMAL) };
        },
        id if (IDM_BK_SCHED..=IDM_BK_SCHED + 2).contains(&id) => {
            let v = (id - IDM_BK_SCHED) as u32;
            if v == SCHEDULE_OFF { set_dword("BackupSchedule", v); log_text("backup schedule 0"); } else { spawn(move |fr| schedule_flow(fr, v)); }
        }
        id if (IDM_BK_KEEP..IDM_BK_KEEP + KEEP_CHOICES.len()).contains(&id) => set_dword("BackupKeep", KEEP_CHOICES[id - IDM_BK_KEEP]),
        _ => return false,
    }
    true
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("…{}", s.chars().rev().take(n - 1).collect::<Vec<_>>().into_iter().rev().collect::<String>()) }
}

/// "Application backup" submenu
pub fn menu(m: HMENU) {
    let fr = lang_fr();
    unsafe {
        let add = |menu: HMENU, flags: u32, id: usize, text: &str| { AppendMenuW(menu, flags, id, w(text).as_ptr()); };
        let chk = |on: bool| if on { MF_CHECKED } else { 0 };
        let b = CreatePopupMenu();
        add(b, MF_STRING, IDM_BK_EXPORT, tr(fr, "Exporter les réglages (.kbak)...", "Export settings (.kbak)..."));
        add(b, MF_STRING, IDM_BK_RESTORE, tr(fr, "Restaurer une sauvegarde...", "Restore a backup..."));
        AppendMenuW(b, MF_SEPARATOR, 0, null());
        let s = CreatePopupMenu();
        let cur = schedule_get();
        for (v, f, e) in [(SCHEDULE_OFF, "Désactivée", "Off"), (SCHEDULE_STARTUP, "À chaque démarrage de kom", "At each kom start"),
                          (SCHEDULE_DAILY, "Quotidienne", "Daily")] {
            add(s, MF_STRING | chk(cur == v), IDM_BK_SCHED + v as usize, tr(fr, f, e));
        }
        add(b, MF_POPUP, s as usize, tr(fr, "Sauvegarde planifiée", "Scheduled backup"));
        let dir = dir_get();
        let none = tr(fr, "(aucun)", "(none)");
        add(b, MF_STRING, IDM_BK_DIR, &format!("{}{}...", tr(fr, "Dossier de destination : ", "Destination folder: "),
                                               dir.as_deref().map(|d| short(d, 48)).unwrap_or_else(|| none.into())));
        add(b, MF_STRING | chk(get_bin("BackupPassphrase").is_some()), IDM_BK_PASS,
            tr(fr, "Phrase de passe des sauvegardes planifiées...", "Passphrase of the scheduled backups..."));
        let k = CreatePopupMenu();
        let keep = keep_get();
        for (i, n) in KEEP_CHOICES.iter().enumerate() { add(k, MF_STRING | chk(keep == *n), IDM_BK_KEEP + i, &n.to_string()); }
        add(b, MF_POPUP, k as usize, &format!("{}{keep}", tr(fr, "Copies gardées : ", "Copies kept: ")));
        let grey = if dir.is_some() { 0 } else { MF_GRAYED };
        add(b, MF_STRING | grey, IDM_BK_NOW, tr(fr, "Sauvegarder maintenant", "Back up now"));
        add(b, MF_STRING | grey, IDM_BK_OPEN, tr(fr, "Ouvrir le dossier de destination", "Open the destination folder"));
        AppendMenuW(b, MF_SEPARATOR, 0, null());
        let last = reg_get_sz("BackupLastOk").and_then(|s| s.parse::<i64>().ok())
            .map(|t| kbak::timestamps(t, utc_offset_min()).0[..16].replace('T', " "));
        let status = match reg_get_sz("BackupLastResult") {
            Some(r) if r.starts_with("error|") => format!("{}{}", tr(fr, "Dernier essai : échec — ", "Last attempt: failed — "), short(&r[6..], 50)),
            _ => format!("{}{}", tr(fr, "Dernière sauvegarde : ", "Last backup: "), last.unwrap_or_else(|| tr(fr, "jamais", "never").into())),
        };
        add(b, MF_STRING | MF_GRAYED, 0, &status);
        add(m, MF_POPUP, b as usize, tr(fr, "Sauvegarde de l'application", "Application backup"));
    }
}

// ---------- command line ----------

fn cli_pass() -> Option<String> {
    if let Ok(p) = std::env::var("KOM_PASSPHRASE") { if !p.is_empty() { return Some(p); } }
    let mut l = String::new();
    std::io::stdin().read_line(&mut l).ok()?;
    let p = l.trim_end_matches(['\r', '\n']).to_string();
    (!p.is_empty()).then_some(p)
}

/// --export-settings <file> / --import-settings <file> / --backup-now; returns the exit code
pub fn cli(cmd: &str, file: Option<&String>) -> i32 {
    let fail = |m: String| { out(&format!("{m}\n")); 1 };
    if cmd == "--backup-now" {
        return match run_to_destination(false) { Ok(p) => { out(&format!("backup written and read back: {p}\n")); 0 } Err(e) => fail(e) };
    }
    let Some(file) = file.filter(|f| !f.starts_with("--")) else { return fail(format!("usage: kom.exe {cmd} <file.kbak>")) };
    let Some(pass) = cli_pass() else { return fail("passphrase: KOM_PASSPHRASE or first line of the standard input".into()) };
    if cmd == "--export-settings" {
        if pass.chars().count() < MIN_PASS { return fail("passphrase: at least 8 characters".into()); }
        return match build(&pass, false).and_then(|(f, _)| write_file(file, &f)) {
            Ok(()) => { log_text(&format!("settings exported: {file}")); out(&format!("settings exported: {file}\n")); 0 }
            Err(e) => fail(e),
        };
    }
    let bytes = match std::fs::read(file) { Ok(b) => b, Err(e) => return fail(format!("{file}: {e}")) };
    match open_backup(&bytes, &pass) {
        Ok((h, s)) => match restore(&s, &pass, false) {
            Ok(pre) => {
                out(&format!("backup of {} ({}, kom {}) restored:\n{}previous state saved in {pre}\n", h.created, h.host, h.version, s.describe(false)));
                0
            }
            Err(e) => fail(e),
        },
        Err(e) => fail(format!("restore refused: {}", e.text(false))),
    }
}
