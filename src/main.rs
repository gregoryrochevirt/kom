// SPDX-License-Identifier: AGPL-3.0-or-later
//! kom — shows a notification when a COM port appears or disappears (Windows). Rust since 1.5.0
//! (ported from the former C version, same Win32 calls through windows-sys).
//!
//! Hidden top-level window: Windows broadcasts WM_DEVICECHANGE to it (plus RegisterDeviceNotification for all
//! interface classes). On each event the port list (Ports class, SetupAPI, PortName value) is read again after
//! 500 ms and compared with the previous one: an added port = notification at the top right of the screen +
//! name copied to the clipboard + "Open PuTTY" button (putty.exe -serial COMx -sercfg <speed>,8,n,1,N);
//! a removed port = notification. No polling.
//! putty.exe: HKCU\Software\kom\PuttyPath, otherwise PATH, otherwise Program Files\PuTTY, otherwise chosen in a
//! file dialog. Speed: HKCU\Software\kom\Speed (default 9600).
//! Tray icon: click = ports present; right-click menu = Ports present / PuTTY speed / Choose putty.exe /
//! Start with Windows / Check for updates / Notification theme (Auto / Light / Dark, HKCU\Software\kom\Theme) /
//! Network ports / About / Exit. The About and Network ports boxes
//! follow the Windows display language (French or English).
//! Updates from the GitHub releases of "owner/repo" (latest release, kom.exe + kom.exe.sha256, SHA-256 checked,
//! executable replaced in place then restarted). Repository: environment variable KOM_UPDATE_REPO, otherwise
//! HKCU\Software\kom\UpdateRepo, otherwise the value set at build time (build.sh; empty = updates disabled).
//! Network: only the update check (GitHub API + release download), at startup (can be turned off in the menu:
//! "Check for updates at startup", HKCU\Software\kom\CheckAtStartup = 0) and on demand. Nothing else is sent.
//! Application backup (menu "Application backup", src/appbackup.rs): every setting in an encrypted .kbak file
//! (export / restore, scheduled copy to a folder or a NAS share with retention).
//! Log: %LOCALAPPDATA%\kom\kom.log. Command line: --list, --version, --update, --export-settings <file>,
//! --import-settings <file>, --backup-now.
#![windows_subsystem = "windows"]
#![allow(clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;

use windows_sys::core::PCWSTR;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use kom::settings::{repo_ok, SPEEDS};

mod appbackup;

const APP_NAME: &str = "kom";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const UPDATE_REPO_DEFAULT: &str = match option_env!("KOM_UPDATE_REPO") { Some(r) => r, None => "" };
const AUTHORS: &str = "Gregory Roche and Claude Code";
const AUTHORS_FR: &str = "Gregory Roche et Claude Code";
const LICENSE: &str = "AGPL-3.0-or-later";
const LICENSE_URL: &str = "https://www.gnu.org/licenses/agpl-3.0.html";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const WM_TRAY: u32 = WM_APP + 1;
const WM_UPD_READY: u32 = WM_APP + 2;
const ID_TIMER: usize = 1;
const IDM_LIST: usize = 100;
const IDM_AUTO: usize = 101;
const IDM_QUIT: usize = 102;
const IDM_ABOUT: usize = 103;
const IDM_UPDATE: usize = 104;
const IDM_PUTTY_PATH: usize = 105;
const IDM_STARTUP_CHECK: usize = 106;
const IDM_PORTS: usize = 107;
const IDM_SPEED: usize = 110;
const IDM_THEME: usize = 120;   // 120 Auto, 121 Light, 122 Dark

// ---------- small helpers ----------

fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

fn from_w(b: &[u16]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..n])
}

fn msgbox(text: &str, title: &str, flags: u32) -> i32 {
    unsafe { MessageBoxW(null_mut(), w(text).as_ptr(), w(title).as_ptr(), flags) }
}

fn exe_path() -> String {
    let mut b = [0u16; MAX_PATH as usize];
    unsafe { GetModuleFileNameW(null_mut(), b.as_mut_ptr(), MAX_PATH) };
    from_w(&b)
}

use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;

#[derive(Clone)]
struct Port { port: String, name: String }

static PORTS: Mutex<Vec<Port>> = Mutex::new(Vec::new());
static MAIN_WND: AtomicIsize = AtomicIsize::new(0);
static UPD_BUSY: AtomicBool = AtomicBool::new(false);
static CLI: AtomicBool = AtomicBool::new(false);
static CLI_READY: AtomicBool = AtomicBool::new(false);
static MUTEX: AtomicIsize = AtomicIsize::new(0);

// ---------- enumeration ----------

fn port_num(p: &str) -> i64 { p.get(3..).and_then(|s| s.parse().ok()).unwrap_or(0) }

fn enum_ports() -> Vec<Port> {
    let mut out = Vec::new();
    unsafe {
        let h = SetupDiGetClassDevsW(&GUID_DEVCLASS_PORTS, null(), null_mut(), DIGCF_PRESENT);
        if h == INVALID_HANDLE_VALUE as isize { return out; }
        let mut d: SP_DEVINFO_DATA = zeroed();
        d.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
        let mut i = 0;
        while out.len() < 256 && SetupDiEnumDeviceInfo(h, i, &mut d) != 0 {
            i += 1;
            let k = SetupDiOpenDevRegKey(h, &d, DICS_FLAG_GLOBAL, 0, DIREG_DEV, KEY_READ);
            if k == INVALID_HANDLE_VALUE { continue; }
            let (mut st, mut pb) = (0u32, 0u32);   // disabled or failed port = unusable: skipped
            if CM_Get_DevNode_Status(&mut st, &mut pb, d.DevInst, 0) != CR_SUCCESS || st & DN_STARTED == 0 {
                RegCloseKey(k);
                continue;
            }
            let mut pn = [0u16; 32];
            let mut sz = (31 * 2) as u32;
            let mut ty = 0u32;
            let r = RegQueryValueExW(k, w("PortName").as_ptr(), null(), &mut ty, pn.as_mut_ptr() as *mut u8, &mut sz);
            RegCloseKey(k);
            let port = from_w(&pn);
            if r != ERROR_SUCCESS || ty != REG_SZ || !port.to_ascii_uppercase().starts_with("COM") { continue; }
            let mut nm = [0u16; 256];
            if SetupDiGetDeviceRegistryPropertyW(h, &d, SPDRP_FRIENDLYNAME, null_mut(), nm.as_mut_ptr() as *mut u8, 255 * 2, null_mut()) == 0 {
                SetupDiGetDeviceRegistryPropertyW(h, &d, SPDRP_DEVICEDESC, null_mut(), nm.as_mut_ptr() as *mut u8, 255 * 2, null_mut());
            }
            out.push(Port { port, name: from_w(&nm) });
        }
        SetupDiDestroyDeviceInfoList(h);
    }
    out.sort_by_key(|p| port_num(&p.port));
    out
}

fn find<'a>(a: &'a [Port], port: &str) -> Option<&'a Port> { a.iter().find(|p| p.port.eq_ignore_ascii_case(port)) }

fn list_text(ports: &[Port]) -> String {
    if ports.is_empty() { return "No COM port present.".into(); }
    ports.iter().map(|p| format!("{}\t{}\n", p.port, p.name)).collect()
}

// ---------- popup, clipboard, autostart, log ----------

/// non-blocking popup: the message loop keeps receiving events
fn popup(msg: String) {
    std::thread::spawn(move || {
        msgbox(&msg, &format!("{APP_NAME} — serial port"), MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND);
    });
}

fn clipboard(hwnd: HWND, text: &str) {
    let t = w(text);
    unsafe {
        let g = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2);
        if g.is_null() { return; }
        std::ptr::copy_nonoverlapping(t.as_ptr(), GlobalLock(g) as *mut u16, t.len());
        GlobalUnlock(g);
        if OpenClipboard(hwnd) != 0 {
            EmptyClipboard();
            if SetClipboardData(CF_UNICODETEXT as u32, g as HANDLE).is_null() { GlobalFree(g); }
            CloseClipboard();
        } else {
            GlobalFree(g);
        }
    }
}

fn reg_open(path: &str, access: u32) -> Option<HKEY> {
    let mut k: HKEY = null_mut();
    (unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, w(path).as_ptr(), 0, access, &mut k) } == ERROR_SUCCESS).then_some(k)
}

fn autostart_get() -> bool {
    match reg_open(RUN_KEY, KEY_READ) {
        Some(k) => unsafe {
            let on = RegQueryValueExW(k, w(APP_NAME).as_ptr(), null(), null_mut(), null_mut(), null_mut()) == ERROR_SUCCESS;
            RegCloseKey(k);
            on
        },
        None => false,
    }
}

fn reg_set_sz(k: HKEY, name: &str, val: &str) {
    let v = w(val);
    unsafe { RegSetValueExW(k, w(name).as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32) };
}

fn autostart_set(on: bool) {
    if let Some(k) = reg_open(RUN_KEY, KEY_SET_VALUE) {
        if on { reg_set_sz(k, APP_NAME, &format!("\"{}\"", exe_path())); }
        else { unsafe { RegDeleteValueW(k, w(APP_NAME).as_ptr()) }; }
        unsafe { RegCloseKey(k) };
    }
}

/// log: %LOCALAPPDATA%\kom\kom.log (UTF-8, one line per event)
fn log_text(text: &str) {
    let mut p = [0u16; MAX_PATH as usize];
    if unsafe { SHGetFolderPathW(null_mut(), (CSIDL_LOCAL_APPDATA | CSIDL_FLAG_CREATE) as i32, null_mut(), 0, p.as_mut_ptr()) } < 0 { return; }
    let dir = format!("{}\\kom", from_w(&p));
    let _ = std::fs::create_dir_all(&dir);
    let mut t = unsafe { zeroed() };
    unsafe { GetLocalTime(&mut t) };
    let line = format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} {}\r\n", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond,
                       text.replace(['\r', '\n'], " "));
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(format!("{dir}\\kom.log")) {
        let _ = f.write_all(line.as_bytes());
    }
}

// ---------- settings ----------

fn reg_get_dword(name: &str) -> Option<u32> {
    let (mut v, mut sz) = (0u32, 4u32);
    (unsafe { RegGetValueW(HKEY_CURRENT_USER, w("Software\\kom").as_ptr(), w(name).as_ptr(), RRF_RT_REG_DWORD, null_mut(),
                           &mut v as *mut u32 as *mut c_void, &mut sz) } == ERROR_SUCCESS).then_some(v)
}

fn reg_get_sz(name: &str) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut sz = (b.len() * 2) as u32;
    (unsafe { RegGetValueW(HKEY_CURRENT_USER, w("Software\\kom").as_ptr(), w(name).as_ptr(), RRF_RT_REG_SZ, null_mut(),
                           b.as_mut_ptr() as *mut c_void, &mut sz) } == ERROR_SUCCESS).then(|| from_w(&b))
}

fn kom_key() -> Option<HKEY> {
    let mut k: HKEY = null_mut();
    (unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, w("Software\\kom").as_ptr(), 0, null(), 0, KEY_SET_VALUE, null(), &mut k, null_mut()) }
        == ERROR_SUCCESS).then_some(k)
}

fn speed_get() -> u32 { reg_get_dword("Speed").filter(|v| SPEEDS.contains(v)).unwrap_or(9600) }

/// Update check at startup (HKCU\Software\kom\CheckAtStartup, DWORD, default 1). 0 = kom contacts nothing by itself.
fn startup_check_get() -> bool { reg_get_dword("CheckAtStartup").unwrap_or(1) != 0 }

fn startup_check_set(on: bool) {
    let v: u32 = on as u32;
    if let Some(k) = kom_key() {
        unsafe { RegSetValueExW(k, w("CheckAtStartup").as_ptr(), 0, REG_DWORD, &v as *const u32 as *const u8, 4); RegCloseKey(k); }
    }
    log_text(&format!("update check at startup {}", if on { "on" } else { "off" }));
}

/// Notification theme (HKCU\Software\kom\Theme, DWORD): 0 = Auto (default, follows the Windows app theme,
/// HKCU\...\Themes\Personalize\AppsUseLightTheme, read again at each paint), 1 = Light, 2 = Dark.
fn theme_get() -> u32 { reg_get_dword("Theme").filter(|v| *v <= 2).unwrap_or(0) }

fn theme_set(v: u32) {
    if let Some(k) = kom_key() {
        unsafe { RegSetValueExW(k, w("Theme").as_ptr(), 0, REG_DWORD, &v as *const u32 as *const u8, 4); RegCloseKey(k); }
    }
}

fn theme_light() -> bool {
    match theme_get() {
        1 => true,
        2 => false,
        _ => {
            let (mut v, mut sz) = (0u32, 4u32);
            let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, w("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").as_ptr(),
                                           w("AppsUseLightTheme").as_ptr(), RRF_RT_REG_DWORD, null_mut(),
                                           &mut v as *mut u32 as *mut c_void, &mut sz) } == ERROR_SUCCESS;
            ok && v != 0
        }
    }
}

fn speed_set(v: u32) {
    if let Some(k) = kom_key() {
        unsafe { RegSetValueExW(k, w("Speed").as_ptr(), 0, REG_DWORD, &v as *const u32 as *const u8, 4); RegCloseKey(k); }
    }
}

// ---------- PuTTY ----------

fn is_file(p: &str) -> bool {
    let a = unsafe { GetFileAttributesW(w(p).as_ptr()) };
    a != INVALID_FILE_ATTRIBUTES && a & FILE_ATTRIBUTE_DIRECTORY == 0
}

/// putty.exe: saved path, PATH, Program Files
fn putty_find() -> Option<String> {
    if let Some(p) = reg_get_sz("PuttyPath").filter(|p| is_file(p)) { return Some(p); }
    let mut b = [0u16; MAX_PATH as usize];
    if unsafe { SearchPathW(null(), w("putty.exe").as_ptr(), null(), MAX_PATH, b.as_mut_ptr(), null_mut()) } != 0 {
        return Some(from_w(&b));
    }
    ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"].iter()
        .filter_map(|v| std::env::var(v).ok())
        .map(|base| format!("{base}\\PuTTY\\putty.exe"))
        .find(|p| is_file(p))
}

/// file dialog owned by a topmost window brought to the foreground (never hidden behind other windows);
/// the choice is saved in HKCU\Software\kom\PuttyPath
fn putty_choose(title: &str) -> Option<String> {
    unsafe {
        let owner = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w("STATIC").as_ptr(), w(APP_NAME).as_ptr(), WS_POPUP,
                                    0, 0, 0, 0, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        if !owner.is_null() { ShowWindow(owner, SW_SHOW); SetForegroundWindow(owner); }
        let mut file = [0u16; MAX_PATH as usize];
        for (i, c) in "putty.exe".encode_utf16().enumerate() { file[i] = c; }
        let filter: Vec<u16> = "PuTTY (putty.exe)\0putty.exe\0Programs (*.exe)\0*.exe\0\0".encode_utf16().collect();
        let t = w(title);
        let mut o: OPENFILENAMEW = zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = owner;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrFile = file.as_mut_ptr();
        o.nMaxFile = MAX_PATH;
        o.lpstrTitle = t.as_ptr();
        o.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
        let ok = GetOpenFileNameW(&mut o) != 0;
        let err = if ok { 0 } else { CommDlgExtendedError() };
        if !owner.is_null() { DestroyWindow(owner); }
        if !ok {
            if err != 0 {   // 0 = cancelled by the user
                msgbox(&format!("Could not open the file dialog (error 0x{err:X})."), APP_NAME,
                       MB_OK | MB_ICONERROR | MB_TOPMOST | MB_SETFOREGROUND);
            }
            return None;
        }
        let path = from_w(&file);
        if let Some(k) = kom_key() { reg_set_sz(k, "PuttyPath", &path); RegCloseKey(k); }
        Some(path)
    }
}

fn port_ok(p: &str) -> bool {
    p.len() >= 4 && p.len() <= 6 && p[..3].eq_ignore_ascii_case("COM") && p[3..].bytes().all(|c| c.is_ascii_digit())
}

fn start_process(exe: &str, cmd: &str) -> Result<(), u32> {
    unsafe {
        let mut si: STARTUPINFOW = zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = zeroed();
        let mut c = w(cmd);
        if CreateProcessW(w(exe).as_ptr(), c.as_mut_ptr(), null(), null(), 0, 0, null(), null(), &si, &mut pi) != 0 {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            Ok(())
        } else {
            Err(GetLastError())
        }
    }
}

fn putty_open(port: &str) {
    if !port_ok(port) { return; }
    // not found: ask for it directly (file dialog), no extra question
    let Some(mut exe) = putty_find().or_else(|| putty_choose("kom — putty.exe not found: where is it?")) else { return };
    let speed = speed_get();
    for attempt in 0..2 {
        match start_process(&exe, &format!("\"{exe}\" -serial {port} -sercfg {speed},8,n,1,N")) {
            Ok(()) => { log_text(&format!("putty {port} {speed},8,n,1,N {exe}")); return; }
            Err(e) => {
                let msg = format!("PuTTY could not be started (error {e}): {exe}");
                log_text(&msg);
                // the saved/found file does not start: let the user pick putty.exe again
                if attempt == 0 {
                    match putty_choose("kom — PuTTY could not be started: choose putty.exe") { Some(p) => { exe = p; continue; } None => return }
                }
                msgbox(&msg, APP_NAME, MB_OK | MB_ICONERROR | MB_TOPMOST | MB_SETFOREGROUND);
                return;
            }
        }
    }
}

// ---------- notification popup (top right of the screen) ----------

const TOAST_W: i32 = 360;
const TOAST_PAD: i32 = 16;
const TOAST_MARGIN: i32 = 12;
const TOAST_MAX: usize = 8;
const ID_TOAST_TIMER: usize = 1;
const IDC_TOAST_PUTTY: usize = 1;   // WM_COMMAND to a toast = Open PuTTY (keyboard / automation)

struct Toast { plugged: bool, port: String, close_rc: RECT, btn_rc: RECT, hover: bool }

// UI-thread only state (windows and fonts are used from the thread that created them)
static TOASTS: [AtomicIsize; TOAST_MAX] = [const { AtomicIsize::new(0) }; TOAST_MAX];
static FONTS: [AtomicIsize; 3] = [const { AtomicIsize::new(0) }; 3];

fn font(i: usize) -> HFONT { FONTS[i].load(Ordering::Relaxed) as HFONT }

fn toast_fonts() {
    if FONTS[0].load(Ordering::Relaxed) != 0 { return; }
    let mk = |h: i32, wt: u32| unsafe {
        CreateFontW(h, 0, 0, 0, wt as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, w("Segoe UI").as_ptr()) as isize
    };
    FONTS[0].store(mk(-17, FW_SEMIBOLD), Ordering::Relaxed);
    FONTS[1].store(mk(-14, FW_NORMAL), Ordering::Relaxed);
    FONTS[2].store(mk(-12, FW_NORMAL), Ordering::Relaxed);
}

/// stack the popups from the top right corner of the work area
fn toast_layout() {
    unsafe {
        let mut wa: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as *mut c_void, 0);
        let mut y = wa.top + TOAST_MARGIN;
        for t in &TOASTS {
            let h = t.load(Ordering::Relaxed) as HWND;
            if h.is_null() { continue; }
            let mut r: RECT = zeroed();
            GetWindowRect(h, &mut r);
            SetWindowPos(h, HWND_TOPMOST, wa.right - TOAST_W - TOAST_MARGIN, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            y += (r.bottom - r.top) + 8;
        }
    }
}

fn toast_putty(h: HWND, t: &Toast) {
    let port = t.port.clone();
    std::thread::spawn(move || unsafe {
        let co = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);   // file dialog needs an STA
        putty_open(&port);
        if co >= 0 { CoUninitialize(); }
    });
    unsafe { DestroyWindow(h) };
}

fn rgb(r: u8, g: u8, b: u8) -> u32 { r as u32 | (g as u32) << 8 | (b as u32) << 16 }

fn text_out(dc: HDC, x: i32, y: i32, s: &str) {
    let v: Vec<u16> = s.encode_utf16().collect();
    unsafe { TextOutW(dc, x, y, v.as_ptr(), v.len() as i32) };
}

fn draw_center(dc: HDC, s: &str, rc: &mut RECT) {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    unsafe { DrawTextW(dc, v.as_mut_ptr(), v.len() as i32, rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE) };
}

unsafe fn toast_paint(h: HWND, t: &mut Toast) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    // palette: dark (default) or light, contrast >= 4.5:1 for every text
    let light = theme_light();
    let (c_bg, c_edge, c_title, c_dim, c_close) = if light {
        (rgb(250, 250, 250), rgb(196, 200, 204), rgb(24, 26, 28), rgb(86, 92, 98), rgb(60, 64, 68))
    } else {
        (rgb(32, 36, 40), rgb(70, 76, 82), rgb(255, 255, 255), rgb(160, 166, 172), rgb(200, 204, 208))
    };
    let bg = CreateSolidBrush(c_bg); FillRect(dc, &rc, bg); DeleteObject(bg);
    let edge = CreateSolidBrush(c_edge); FrameRect(dc, &rc, edge); DeleteObject(edge);
    SetBkMode(dc, TRANSPARENT as i32);

    // status dot: green = plugged in, grey = unplugged
    let dot = CreateSolidBrush(match (t.plugged, light) {
        (true, false) => rgb(60, 200, 110), (true, true) => rgb(22, 140, 70),
        (false, false) => rgb(150, 150, 150), (false, true) => rgb(120, 120, 120) });
    let ob = SelectObject(dc, dot);
    let op = SelectObject(dc, GetStockObject(NULL_PEN));
    Ellipse(dc, TOAST_PAD, TOAST_PAD + 5, TOAST_PAD + 11, TOAST_PAD + 16);
    SelectObject(dc, ob); SelectObject(dc, op); DeleteObject(dot);

    let (x, mut y) = (TOAST_PAD + 20, TOAST_PAD);
    SelectObject(dc, font(0)); SetTextColor(dc, c_title);
    text_out(dc, x, y, &format!("{} {}", t.port, if t.plugged { "plugged in" } else { "unplugged" }));

    SelectObject(dc, font(2)); SetTextColor(dc, c_dim);
    text_out(dc, rc.right - TOAST_PAD - 46, y + 3, "kom");
    t.close_rc = RECT { left: rc.right - TOAST_PAD - 14, top: y, right: rc.right - TOAST_PAD + 2, bottom: y + 18 };
    SelectObject(dc, font(1)); SetTextColor(dc, c_close);
    draw_center(dc, "\u{2715}", &mut t.close_rc);

    if t.plugged {
        y += 30;
        SetTextColor(dc, c_dim);
        text_out(dc, x, y, "Copied to the clipboard");
        y += 32;
        t.btn_rc = RECT { left: x, top: y, right: rc.right - TOAST_PAD, bottom: y + 32 };
        let bb = CreateSolidBrush(if t.hover { rgb(30, 140, 230) } else { rgb(0, 120, 212) });
        FillRect(dc, &t.btn_rc, bb); DeleteObject(bb);
        SetTextColor(dc, rgb(255, 255, 255));
        draw_center(dc, &format!("Open PuTTY on {}  ({},8,n,1,N)", t.port, speed_get()), &mut t.btn_rc);
    }
    EndPaint(h, &ps);
}

fn in_rect(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

unsafe extern "system" fn toast_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let tp = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Toast;
    let t = tp.as_mut();
    let (px, py) = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match m {
        WM_PAINT => if let Some(t) = t { toast_paint(h, t); return 0; },
        WM_TIMER => { if wp == ID_TOAST_TIMER { DestroyWindow(h); } return 0; }
        WM_MOUSEMOVE => {
            // the popup stays while the mouse is over it
            KillTimer(h, ID_TOAST_TIMER);
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
            let mut hand = false;
            if let Some(t) = t {
                let hv = t.plugged && in_rect(&t.btn_rc, px, py);
                if hv != t.hover { t.hover = hv; InvalidateRect(h, null(), 0); }
                hand = hv || in_rect(&t.close_rc, px, py);
            }
            SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
            return 0;
        }
        WM_MOUSELEAVE => {
            if let Some(t) = t { t.hover = false; InvalidateRect(h, null(), 0); SetTimer(h, ID_TOAST_TIMER, if t.plugged { 8000 } else { 4000 }, None); }
            return 0;
        }
        WM_LBUTTONUP => {
            if let Some(t) = t {
                if t.plugged && in_rect(&t.btn_rc, px, py) { toast_putty(h, t); }
                else if in_rect(&t.close_rc, px, py) { DestroyWindow(h); }
            }
            return 0;
        }
        WM_RBUTTONUP => { DestroyWindow(h); return 0; }
        WM_COMMAND => { if let Some(t) = t { if t.plugged && (wp & 0xffff) == IDC_TOAST_PUTTY { toast_putty(h, t); } } return 0; }
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_DESTROY => {
            for s in &TOASTS { let _ = s.compare_exchange(h as isize, 0, Ordering::Relaxed, Ordering::Relaxed); }
            if !tp.is_null() { drop(Box::from_raw(tp)); SetWindowLongPtrW(h, GWLP_USERDATA, 0); }
            toast_layout();
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}

/// show a notification popup at the top right (does not take the focus)
fn toast(plugged: bool, p: &Port) {
    static REG: AtomicBool = AtomicBool::new(false);
    unsafe {
        let inst = GetModuleHandleW(null());
        let cls = w("kom_toast");
        if !REG.swap(true, Ordering::Relaxed) {
            let mut wc: WNDCLASSW = zeroed();
            wc.style = CS_DROPSHADOW;
            wc.lpfnWndProc = Some(toast_proc);
            wc.hInstance = inst;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.lpszClassName = cls.as_ptr();
            RegisterClassW(&wc);
        }
        toast_fonts();
        let free_slot = || TOASTS.iter().position(|s| s.load(Ordering::Relaxed) == 0);
        let slot = match free_slot() {
            Some(s) => s,
            None => { DestroyWindow(TOASTS[0].load(Ordering::Relaxed) as HWND); free_slot().unwrap_or(0) }
        };
        let hgt = if plugged { 128 } else { 52 };
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, cls.as_ptr(), w(APP_NAME).as_ptr(), WS_POPUP,
                                0, 0, TOAST_W, hgt, null_mut(), null_mut(), inst, null());
        if h.is_null() { return; }
        let t = Box::new(Toast { plugged, port: p.port.clone(), close_rc: zeroed(), btn_rc: zeroed(), hover: false });
        SetWindowLongPtrW(h, GWLP_USERDATA, Box::into_raw(t) as isize);
        let corner: u32 = 2;   // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND (Windows 11; ignored before)
        DwmSetWindowAttribute(h, 33, &corner as *const u32 as *const c_void, 4);
        TOASTS[slot].store(h as isize, Ordering::Relaxed);
        toast_layout();
        ShowWindow(h, SW_SHOWNOACTIVATE);
        SetTimer(h, ID_TOAST_TIMER, if plugged { 20000 } else { 6000 }, None);
    }
}

// ---------- change detection ----------

fn set_tip(nid: &mut NOTIFYICONDATAW, tip: &str) {
    nid.szTip = [0; 128];
    for (i, c) in tip.encode_utf16().take(127).enumerate() { nid.szTip[i] = c; }
}

/// tray icon data (raw handles inside: only used from the UI thread, the Mutex is for safe static access)
struct Nid(NOTIFYICONDATAW);
unsafe impl Send for Nid {}
static NID: Mutex<Option<Nid>> = Mutex::new(None);

fn tray(op: NOTIFY_ICON_MESSAGE, flags: Option<NOTIFY_ICON_DATA_FLAGS>, tip: Option<&str>) {
    let mut g = NID.lock().unwrap();
    if let Some(Nid(nid)) = g.as_mut() {
        if let Some(f) = flags { nid.uFlags = f; }
        if let Some(t) = tip { set_tip(nid, t); }
        unsafe { Shell_NotifyIconW(op, nid) };
    }
}

fn refresh(hwnd: HWND) {
    let now = enum_ports();
    let prev = std::mem::replace(&mut *PORTS.lock().unwrap(), now.clone());
    let added: Vec<&Port> = now.iter().filter(|p| find(&prev, &p.port).is_none()).collect();
    let removed: Vec<&Port> = prev.iter().filter(|p| find(&now, &p.port).is_none()).collect();
    for p in &added { log_text(&format!("plugged {} {}", p.port, p.name)); }
    for p in &removed { log_text(&format!("unplugged {} {}", p.port, p.name)); }

    // icon tooltip = ports present
    let mut tip = format!("{APP_NAME} :");
    if now.is_empty() { tip.push_str(" no port"); }
    for p in &now { if tip.len() + 8 < 127 { tip.push(' '); tip.push_str(&p.port); } }
    tray(NIM_MODIFY, Some(NIF_TIP), Some(&tip));

    if let Some(first) = added.first() { clipboard(hwnd, &first.port); }
    for p in &added { toast(true, p); }
    for p in &removed { toast(false, p); }
}

// ---------- migration from the former name "kcom" (versions <= 1.3.0) ----------

fn migrate_from_kcom() {
    unsafe {
        if let Some(o) = reg_open("Software\\kcom", KEY_READ) {
            let mut n: HKEY = null_mut();
            if RegCreateKeyExW(HKEY_CURRENT_USER, w("Software\\kom").as_ptr(), 0, null(), 0, KEY_ALL_ACCESS, null(), &mut n, null_mut()) == ERROR_SUCCESS {
                RegCopyTreeW(o, null(), n);
                RegCloseKey(n);
            }
            RegCloseKey(o);
            RegDeleteTreeW(HKEY_CURRENT_USER, w("Software\\kcom").as_ptr());
        }
        if let Some(r) = reg_open(RUN_KEY, KEY_READ | KEY_SET_VALUE) {
            let mut ty = 0u32;
            if RegQueryValueExW(r, w("kcom").as_ptr(), null(), &mut ty, null_mut(), null_mut()) == ERROR_SUCCESS && ty == REG_SZ {
                reg_set_sz(r, "kom", &format!("\"{}\"", exe_path()));
                RegDeleteValueW(r, w("kcom").as_ptr());
            }
            RegCloseKey(r);
        }
    }
}

// ---------- about / updates ----------

/// GitHub repository "owner/repo"; empty string if none (or invalid)
fn update_repo() -> String {
    let r = std::env::var("KOM_UPDATE_REPO").ok().filter(|s| !s.is_empty())
        .or_else(|| reg_get_sz("UpdateRepo").filter(|s| !s.is_empty()))
        .unwrap_or_else(|| UPDATE_REPO_DEFAULT.to_string());
    if repo_ok(&r) { r } else { String::new() }
}

/// string value of a JSON key ("key": "value"), whitespace allowed
fn json_str(body: &str, key: &str) -> Option<String> {
    let i = body.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = body[i..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_string())
}

/// GET http(s) -> (HTTP status, body); status 0 on network error
fn http_get(url: &str) -> (u32, Vec<u8>) {
    unsafe {
        let wurl = w(url);
        let mut host = [0u16; 256];
        let mut path = [0u16; 2048];
        let mut u: URL_COMPONENTS = zeroed();
        u.dwStructSize = size_of::<URL_COMPONENTS>() as u32;
        u.lpszHostName = host.as_mut_ptr(); u.dwHostNameLength = 256;
        u.lpszUrlPath = path.as_mut_ptr(); u.dwUrlPathLength = 2048;
        if WinHttpCrackUrl(wurl.as_ptr(), 0, 0, &mut u) == 0 { return (0, Vec::new()); }
        let ua = w(&format!("kom/{VERSION}"));
        let s = WinHttpOpen(ua.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
        let c = if s.is_null() { null_mut() } else { WinHttpConnect(s, host.as_ptr(), u.nPort, 0) };
        let flags = if url.starts_with("https://") { WINHTTP_FLAG_SECURE } else { 0 };
        let r = if c.is_null() { null_mut() } else { WinHttpOpenRequest(c, w("GET").as_ptr(), path.as_ptr(), null(), null(), null(), flags) };
        let mut code = 0u32;
        let mut body = Vec::new();
        if !r.is_null() {
            WinHttpSetTimeouts(r, 5000, 5000, 15000, 60000);
            if WinHttpSendRequest(r, null(), 0, null(), 0, 0, 0) != 0 && WinHttpReceiveResponse(r, null_mut()) != 0 {
                let (mut sc, mut scl) = (0u32, 4u32);
                WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut sc as *mut u32 as *mut c_void, &mut scl, null_mut());
                let mut ok = true;
                loop {
                    let mut got = 0u32;
                    if WinHttpQueryDataAvailable(r, &mut got) == 0 || got == 0 { break; }
                    if body.len() + got as usize > 64 << 20 { ok = false; break; }   // 64 MB maximum
                    let n = body.len();
                    body.resize(n + got as usize, 0);
                    if WinHttpReadData(r, body[n..].as_mut_ptr() as *mut c_void, got, &mut got) == 0 { ok = false; break; }
                    body.truncate(n + got as usize);
                }
                if ok { code = sc; } else { body.clear(); }
            }
            WinHttpCloseHandle(r);
        }
        if !c.is_null() { WinHttpCloseHandle(c); }
        if !s.is_null() { WinHttpCloseHandle(s); }
        (code, body)
    }
}

/// "v1.2.3" or "1.2.3" -> 1002003; None if unreadable
fn ver_num(v: &str) -> Option<i64> {
    let v = v.strip_prefix(['v', 'V']).unwrap_or(v);
    let p: Vec<i64> = v.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match p[..] { [a, b, c] if a >= 0 && (0..=999).contains(&b) && (0..=999).contains(&c) => Some(a * 1_000_000 + b * 1000 + c), _ => None }
}

fn sha256_hex(data: &[u8]) -> Option<String> {
    unsafe {
        let mut alg: BCRYPT_ALG_HANDLE = null_mut();
        if BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, null(), 0) < 0 { return None; }
        let mut h: BCRYPT_HASH_HANDLE = null_mut();
        let mut d = [0u8; 32];
        let ok = BCryptCreateHash(alg, &mut h, null_mut(), 0, null(), 0, 0) >= 0
            && BCryptHashData(h, data.as_ptr(), data.len() as u32, 0) >= 0
            && BCryptFinishHash(h, d.as_mut_ptr(), 32, 0) >= 0;
        if !h.is_null() { BCryptDestroyHash(h); }
        BCryptCloseAlgorithmProvider(alg, 0);
        ok.then(|| d.iter().map(|b| format!("{b:02x}")).collect())
    }
}

/// command-line mode (--update): messages to stdout, automatic "yes"
fn ask(msg: &str, flags: u32) -> i32 {
    log_text(&format!("update {msg}"));
    if !CLI.load(Ordering::Relaxed) { return msgbox(msg, &format!("{APP_NAME} — update"), flags | MB_TOPMOST); }
    use std::io::Write;
    let _ = writeln!(std::io::stdout(), "{msg}");
    IDYES
}

/// queries GitHub; interactive = also report "up to date" and errors. true = new executable ready (.new)
fn update_run(interactive: bool) -> bool {
    let base = update_repo();
    if base.is_empty() {
        if interactive { ask("No update source configured.", MB_OK | MB_ICONINFORMATION); }
        return false;
    }
    let url = format!("https://api.github.com/repos/{base}/releases/latest");
    let (code, body) = http_get(&url);
    let mut tag = json_str(&String::from_utf8_lossy(&body), "tag_name").unwrap_or_default();
    if !tag.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-') { tag.clear(); }   // the tag goes into a URL
    let (remote, local) = (ver_num(&tag), ver_num(VERSION).unwrap_or(0));
    let Some(remote) = remote.filter(|_| code == 200) else {
        if interactive { ask(&format!("Could not read the latest version from GitHub.\n{url}\n(HTTP {code})"), MB_OK | MB_ICONWARNING); }
        else { log_text(&format!("update check failed (HTTP {code}) {url}")); }
        return false;
    };
    let ver = tag.strip_prefix(['v', 'V']).unwrap_or(&tag).to_string();
    if remote <= local {
        if interactive { ask(&format!("kom is up to date (version {VERSION})."), MB_OK | MB_ICONINFORMATION); }
        return false;
    }
    if ask(&format!("Version {ver} is available (installed: {VERSION}).\n\nDownload and install now?\nkom will restart by itself."),
           MB_YESNO | MB_ICONQUESTION) != IDYES { return false; }

    // executable + checksum attached to the release
    let (c1, sum) = http_get(&format!("https://github.com/{base}/releases/download/{tag}/kom.exe.sha256"));
    let (c2, exe) = http_get(&format!("https://github.com/{base}/releases/download/{tag}/kom.exe"));
    let ok = c1 == 200 && c2 == 200 && sum.len() >= 64 && exe.len() > 1024 && exe.starts_with(b"MZ")
        && sha256_hex(&exe).is_some_and(|h| h.eq_ignore_ascii_case(&String::from_utf8_lossy(&sum[..64])));
    if !ok {
        ask(&format!("Download of version {ver} rejected (HTTP {c1} / {c2}, SHA-256 checksum {}).",
                     if c1 == 200 && c2 == 200 { "mismatch" } else { "not verified" }), MB_OK | MB_ICONERROR);
        return false;
    }
    let np = format!("{}.new", exe_path());
    if let Err(e) = std::fs::write(&np, &exe) {
        let _ = std::fs::remove_file(&np);
        ask(&format!("Cannot write: {np}\n({e}; protected folder? put kom.exe in a user folder)"), MB_OK | MB_ICONERROR);
        return false;
    }
    true
}

fn update_check(interactive: bool) {
    if UPD_BUSY.swap(true, Ordering::SeqCst) { return; }
    std::thread::spawn(move || {
        if update_run(interactive) {
            // UPD_BUSY stays set: the application is about to restart
            unsafe { PostMessageW(MAIN_WND.load(Ordering::Relaxed) as HWND, WM_UPD_READY, 0, 0) };
        } else {
            UPD_BUSY.store(false, Ordering::SeqCst);
        }
    });
}

fn mv(from: &str, to: &str, replace: bool) -> bool {
    unsafe { MoveFileExW(w(from).as_ptr(), w(to).as_ptr(), if replace { MOVEFILE_REPLACE_EXISTING } else { 0 }) != 0 }
}

/// swap: kom.exe -> kom.exe.old, kom.exe.new -> kom.exe, restart with --updated
fn update_swap() -> bool {
    let cur = exe_path();
    let (old, nw) = (format!("{cur}.old"), format!("{cur}.new"));
    let _ = std::fs::remove_file(&old);
    if !mv(&cur, &old, true) { return false; }
    if !mv(&nw, &cur, true) { mv(&old, &cur, false); return false; }
    let mtx = MUTEX.load(Ordering::Relaxed) as HANDLE;
    unsafe { ReleaseMutex(mtx) };
    if start_process(&cur, &format!("\"{cur}\" --updated")).is_err() {
        mv(&cur, &nw, true);
        mv(&old, &cur, false);
        unsafe { WaitForSingleObject(mtx, 0) };
        return false;
    }
    true
}

/// French Windows display language? (About and Network ports boxes in French, otherwise English)
fn lang_fr() -> bool { (unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff) == 0x0c }

fn about_text(fr: bool, repo: &str) -> String {
    let src = if repo.is_empty() { String::new() } else { format!("https://github.com/{repo}") };
    if fr {
        format!("kom — version {VERSION}\n\n\
                 Affiche le port COM d'un câble série / USB-série branché\n\
                 et le copie dans le presse-papiers (PuTTY > Serial line).\n\n\
                 Auteurs : {AUTHORS_FR}\n\
                 Licence : {LICENSE} — {LICENSE_URL}\n\
                 {}\n\
                 « L'intelligence artificielle est formidable, ne lui faites pas confiance. »\n\
                 kom a été écrit avec l'aide d'une IA : malgré tous ses talents, elle se trompe parfois,\n\
                 exactement comme les humains. Vérifiez vos sauvegardes \u{1F60A}\n\n\
                 Rechercher une mise à jour ?",
                if src.is_empty() { String::new() } else { format!("Code source : {src}\n") })
    } else {
        format!("kom — version {VERSION}\n\n\
                 Shows the COM port of a plugged-in serial / USB-serial cable\n\
                 and copies it to the clipboard (PuTTY > Serial line).\n\n\
                 Authors: {AUTHORS}\n\
                 License: {LICENSE} — {LICENSE_URL}\n\
                 {}\n\
                 \u{201C}Artificial intelligence is amazing — don't trust it.\u{201D}\n\
                 kom was written with the help of an AI: for all its talents, it sometimes gets things wrong,\n\
                 exactly like humans do. Check your backups \u{1F60A}\n\n\
                 Check for updates?",
                if src.is_empty() { String::new() } else { format!("Source code: {src}\n") })
    }
}

fn show_about() {
    std::thread::spawn(|| {
        let fr = lang_fr();
        let msg = about_text(fr, &update_repo());
        let title = if fr { "À propos de kom" } else { "About kom" };
        if msgbox(&msg, title, MB_YESNO | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND) == IDYES { update_check(true); }
    });
}

/// Network ports used by kom (same table as docs/ports.md, generated from tools/docs/ports_data.py)
fn ports_text(fr: bool, repo: &str) -> String {
    // Même contenu que le tableau 3 colonnes de docs/ports.md (tools/docs/ports_data.py, vérifié par test_ports_ui.py).
    let page = if repo.is_empty() { String::new() } else { format!("https://github.com/{repo}/blob/main/docs/{}", if fr { "ports.md" } else { "ports.en.md" }) };
    if fr {
        format!("Ports réseau de kom {VERSION}\n\n\
                 Entrant : aucun. kom n'écoute sur aucun port (ni TCP ni UDP).\n\n\
                 Source → Destination | Port | Protocole\n\
                 \u{2022} kom.exe → api.github.com | 443 | TCP (optionnel)\n\
                 \u{2022} kom.exe → github.com | 443 | TCP (optionnel)\n\
                 \u{2022} kom.exe → release-assets.githubusercontent.com | 443 | TCP (optionnel)\n\
                 \u{2022} kom.exe → partage de sauvegarde (NAS, serveur Windows) | 445 | TCP (optionnel, SMB)\n\n\
                 PuTTY et le port COM restent sur le poste (pas de réseau).\n\n{}",
                if page.is_empty() { String::new() } else { format!("Ouvrir la page avec les schémas ?\n{page}") })
    } else {
        format!("kom {VERSION} network ports\n\n\
                 Inbound: none. kom listens on no port (neither TCP nor UDP).\n\n\
                 Source → Destination | Port | Protocol\n\
                 \u{2022} kom.exe → api.github.com | 443 | TCP (optional)\n\
                 \u{2022} kom.exe → github.com | 443 | TCP (optional)\n\
                 \u{2022} kom.exe → release-assets.githubusercontent.com | 443 | TCP (optional)\n\
                 \u{2022} kom.exe → backup share (NAS, Windows server) | 445 | TCP (optional, SMB)\n\n\
                 PuTTY and the COM port stay on the computer (no network).\n\n{}",
                if page.is_empty() { String::new() } else { format!("Open the page with the diagrams?\n{page}") })
    }
}

fn show_ports() {
    std::thread::spawn(|| {
        let fr = lang_fr();
        let repo = update_repo();
        let msg = ports_text(fr, &repo);
        let title = if fr { "kom — ports réseau" } else { "kom — network ports" };
        if repo.is_empty() {
            msgbox(&msg, title, MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND);
        } else if msgbox(&msg, title, MB_YESNO | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND) == IDYES {
            let url = format!("https://github.com/{repo}/blob/main/docs/{}", if fr { "ports.md" } else { "ports.en.md" });
            unsafe { ShellExecuteW(null_mut(), w("open").as_ptr(), w(&url).as_ptr(), null(), null(), SW_SHOWNORMAL) };
        }
    });
}

// ---------- window / icon ----------

fn show_menu(hwnd: HWND) {
    unsafe {
        let m = CreatePopupMenu();
        let add = |menu: HMENU, flags: u32, id: usize, text: &str| { AppendMenuW(menu, flags, id, w(text).as_ptr()); };
        add(m, MF_STRING, IDM_LIST, "Ports present");
        let sp = CreatePopupMenu();
        let cur = speed_get();
        for (i, s) in SPEEDS.iter().enumerate() {
            add(sp, MF_STRING | if *s == cur { MF_CHECKED } else { 0 }, IDM_SPEED + i, &format!("{s},8,n,1,N"));
        }
        add(m, MF_POPUP, sp as usize, "PuTTY speed");
        add(m, MF_STRING, IDM_PUTTY_PATH, "Choose putty.exe...");
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        add(m, MF_STRING | if autostart_get() { MF_CHECKED } else { 0 }, IDM_AUTO, "Start with Windows");
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        add(m, MF_STRING, IDM_UPDATE, "Check for updates");
        add(m, MF_STRING | if startup_check_get() { MF_CHECKED } else { 0 }, IDM_STARTUP_CHECK, "Check for updates at startup");
        let th = CreatePopupMenu();
        let fr = lang_fr();
        let names = if fr { ["Auto (Windows)", "Clair", "Sombre"] } else { ["Auto (Windows)", "Light", "Dark"] };
        let cur_t = theme_get();
        for (i, n) in names.iter().enumerate() {
            add(th, MF_STRING | if cur_t == i as u32 { MF_CHECKED } else { 0 }, IDM_THEME + i, n);
        }
        add(m, MF_POPUP, th as usize, if fr { "Thème de la notification" } else { "Notification theme" });
        appbackup::menu(m);
        add(m, MF_STRING, IDM_PORTS, if lang_fr() { "Ports réseau" } else { "Network ports" });
        add(m, MF_STRING, IDM_ABOUT, if lang_fr() { "À propos de kom" } else { "About kom" });
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        add(m, MF_STRING, IDM_QUIT, "Exit");
        let mut pt: POINT = zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(m, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(m);
    }
}

fn show_list() { popup(list_text(&PORTS.lock().unwrap())); }

static TASKBAR_CREATED: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => { TASKBAR_CREATED.store(RegisterWindowMessageW(w("TaskbarCreated").as_ptr()) as isize, Ordering::Relaxed); return 0; }
        WM_DEVICECHANGE => {
            // enumeration may run before the driver has started: read again after 500 ms
            if matches!(wp as u32, DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE | DBT_DEVNODES_CHANGED) { SetTimer(hwnd, ID_TIMER, 500, None); }
            return 1;
        }
        WM_TIMER => {
            if wp == appbackup::ID_BACKUP_TIMER { appbackup::scheduled_check(false); } else { KillTimer(hwnd, ID_TIMER); refresh(hwnd); }
            return 0;
        }
        WM_TRAY => {
            let ev = (lp & 0xffff) as u32;
            if ev == WM_LBUTTONUP { show_list(); } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU { show_menu(hwnd); }
            return 0;
        }
        WM_COMMAND => {
            match wp & 0xffff {
                IDM_LIST => show_list(),
                IDM_AUTO => autostart_set(!autostart_get()),
                IDM_STARTUP_CHECK => startup_check_set(!startup_check_get()),
                id if (IDM_THEME..IDM_THEME + 3).contains(&id) => theme_set((id - IDM_THEME) as u32),
                IDM_UPDATE => update_check(true),
                IDM_ABOUT => show_about(),
                IDM_PORTS => show_ports(),
                IDM_QUIT => { DestroyWindow(hwnd); }
                IDM_PUTTY_PATH => { putty_choose("kom — where is putty.exe?"); }
                id if (IDM_SPEED..IDM_SPEED + SPEEDS.len()).contains(&id) => speed_set(SPEEDS[id - IDM_SPEED]),
                id => { appbackup::command(id); }
            }
            return 0;
        }
        WM_UPD_READY => {
            tray(NIM_DELETE, None, None);
            if update_swap() { DestroyWindow(hwnd); return 0; }
            tray(NIM_ADD, None, None);
            UPD_BUSY.store(false, Ordering::SeqCst);
            popup("Update: could not replace kom.exe, current version kept.".into());
            return 0;
        }
        WM_DESTROY => { tray(NIM_DELETE, None, None); PostQuitMessage(0); return 0; }
        _ => {}
    }
    let tc = TASKBAR_CREATED.load(Ordering::Relaxed) as u32;
    if tc != 0 && msg == tc {   // explorer restarted
        tray(NIM_ADD, Some(NIF_MESSAGE | NIF_ICON | NIF_TIP), None);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn out(s: &str) {
    use std::io::Write;
    let _ = std::io::stdout().write_all(s.as_bytes());
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = argv.iter().position(|a| matches!(a.as_str(), "--export-settings" | "--import-settings" | "--backup-now")) {
        std::process::exit(appbackup::cli(&argv[i], argv.get(i + 1)));
    }
    let args: String = argv.join(" ");
    if args.contains("--list") { out(&list_text(&enum_ports())); return; }
    if args.contains("--version") { out(&format!("kom {VERSION}\n")); return; }
    if args.contains("--update") && !args.contains("--updated") {
        // windowless update (scripts): replaces the executable, no restart
        CLI.store(true, Ordering::Relaxed);
        UPD_BUSY.store(true, Ordering::SeqCst);
        CLI_READY.store(update_run(true), Ordering::Relaxed);
        if !CLI_READY.load(Ordering::Relaxed) { std::process::exit(1); }
        let cur = exe_path();
        let (old, nw) = (format!("{cur}.old"), format!("{cur}.new"));
        let _ = std::fs::remove_file(&old);
        if !mv(&cur, &old, true) { ask("Replacement failed (renaming the executable).", MB_OK); std::process::exit(2); }
        if !mv(&nw, &cur, true) { mv(&old, &cur, false); ask("Replacement failed (new executable).", MB_OK); std::process::exit(2); }
        ask("Update installed (the old executable will be removed at next start).", MB_OK);
        return;
    }
    let updated = args.contains("--updated");

    unsafe {
        // restart after an update: the old instance releases the mutex right after
        let mtx = CreateMutexW(null(), 0, w("Local\\kom-single-instance").as_ptr());
        MUTEX.store(mtx as isize, Ordering::Relaxed);
        let wres = if mtx.is_null() { WAIT_FAILED } else { WaitForSingleObject(mtx, if updated { 15000 } else { 0 }) };
        if wres != WAIT_OBJECT_0 && wres != WAIT_ABANDONED {
            msgbox("kom is already running (icon in the notification area).", APP_NAME, MB_OK | MB_ICONINFORMATION);
            return;
        }

        migrate_from_kcom();
        CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);   // UI thread: STA (file dialog)
        let inst = GetModuleHandleW(null());
        let cls = w("kom_wnd");
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = inst;
        wc.lpszClassName = cls.as_ptr();
        RegisterClassW(&wc);
        // top-level window never shown (not HWND_MESSAGE: it would not receive broadcasts)
        let hwnd = CreateWindowExW(0, cls.as_ptr(), w(APP_NAME).as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
        if hwnd.is_null() { std::process::exit(1); }
        MAIN_WND.store(hwnd as isize, Ordering::Relaxed);
        let _ = std::fs::remove_file(format!("{}.old", exe_path()));   // old executable left by an update

        // besides DBT_DEVTYP_PORT broadcasts: notifications for all device interface classes
        let mut f: DEV_BROADCAST_DEVICEINTERFACE_W = zeroed();
        f.dbcc_size = size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
        f.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
        let hn = RegisterDeviceNotificationW(hwnd as HANDLE, &f as *const _ as *const c_void,
                                             DEVICE_NOTIFY_WINDOW_HANDLE | DEVICE_NOTIFY_ALL_INTERFACE_CLASSES);

        let mut nid: NOTIFYICONDATAW = zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = LoadIconW(inst, 1 as PCWSTR);
        if nid.hIcon.is_null() { nid.hIcon = LoadIconW(null_mut(), IDI_INFORMATION); }
        set_tip(&mut nid, APP_NAME);
        *NID.lock().unwrap() = Some(Nid(nid));
        tray(NIM_ADD, None, None);

        *PORTS.lock().unwrap() = enum_ports();   // initial state: no popup
        refresh(hwnd);
        if updated { popup(format!("kom updated: version {VERSION}.")); } else if startup_check_get() { update_check(false); }
        appbackup::scheduled_check(true);
        SetTimer(hwnd, appbackup::ID_BACKUP_TIMER, 3_600_000, None);   // daily backup: due time checked every hour

        let mut m: MSG = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
        if !hn.is_null() { UnregisterDeviceNotification(hn); }
        ReleaseMutex(mtx);
    }
}
