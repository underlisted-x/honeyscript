#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};

// Embed the real v2.5.0 Windows engine + Visual Honey Desktop IDE + VS Code extension + showcase templates!
static HONEY_EXE_BYTES: &[u8] =
    include_bytes!("../../honeyscript_web/downloads/honey-windows-x64.exe");
static VISUAL_HONEY_EXE_BYTES: &[u8] =
    include_bytes!("../../honeyscript_web/downloads/VisualHoney-2.5.0-windows-x64.exe");
static VSIX_BYTES: &[u8] =
    include_bytes!("../../honeyscript_web/downloads/honeyscript-2.5.0.vsix");
static TPL_INVOICE_SHEET: &[u8] =
    include_bytes!("../../honeyscript_web/showcases/projects/01-invoice-studio/invoice-sheet.htmp");
static TPL_INVOICE_EMAIL: &[u8] =
    include_bytes!("../../honeyscript_web/showcases/projects/01-invoice-studio/invoice-email.htmp");
static TPL_INVOICE_STUDIO: &[u8] =
    include_bytes!("../../honeyscript_web/showcases/projects/01-invoice-studio/invoice-studio.htmp");
static TPL_AI_RAG: &[u8] =
    include_bytes!("../../honeyscript_web/showcases/projects/08-honeyscript-ai-rag/rag-agent.hny");
static TPL_GPU_SIM: &[u8] =
    include_bytes!("../../honeyscript_web/showcases/projects/09-honeyscript-gpu-physics/neon-shader-sim.hny");

const VERSION: &str = "2.5.0";

const STARTER_WEB_HTMP: &str = r#"<!DOCTYPE html+>
<html lang="en">
<head>
  <title>HTML+ v2.5 — Web &amp; DB Starter</title>
</head>
<body>
  <db id="store" src=":memory:" />
  <var clicks="0" msg="Ready." ok="false" />
  <main class="card">
    <p class="tag">WORKLOAD 01 · HTML+ WEB DEVELOPMENT</p>
    <h1>Welcome to HTML+ v2.5</h1>
    <p id="hud">Clicks: $clicks — $msg</p>
    <button id="go">Click Me (+1)</button>
  </main>

  <style>
    body { margin: 0; padding: 32px; background: #020504; color: #f4f7f5; font-family: Segoe UI, sans-serif; }
    .card { max-width: 460px; margin: 0 auto; padding: 24px; background: #08100c; border: 1px solid #34e89e; }
    .tag { font-family: Consolas, monospace; font-size: 11px; letter-spacing: 0.14em; color: #34e89e; }
    button { padding: 10px 18px; border: 1px solid #34e89e; background: rgba(52,232,158,0.18); color: #fff; font-weight: 600; cursor: pointer; }
  </style>

  <rules>
    body:load { $ok: db-create($store, "events", "note"); }
    #go:click {
      $clicks: calc($clicks + 1);
      $msg: concat("Zero-JS click #", $clicks, " committed!");
    }
  </rules>

  <test name="increments clicks cleanly">
    trigger: #go:click;
    assert: $clicks == 1;
  </test>
</body>
</html>
"#;

// =============================================================================
// MINIMAL ZERO-DEPENDENCY WIN32 FFI
// =============================================================================
type HWND = *mut core::ffi::c_void;
type HINSTANCE = *mut core::ffi::c_void;
type HMENU = *mut core::ffi::c_void;
type HICON = *mut core::ffi::c_void;
type HCURSOR = *mut core::ffi::c_void;
type HBRUSH = *mut core::ffi::c_void;
type HFONT = *mut core::ffi::c_void;
type HDC = *mut core::ffi::c_void;
type HGDIOBJ = *mut core::ffi::c_void;
type HKEY = *mut core::ffi::c_void;
type LPVOID = *mut core::ffi::c_void;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type BOOL = i32;
type UINT = u32;
type DWORD = u32;
type COLORREF = u32;

#[repr(C)]
struct WNDCLASSEXW {
    cb_size: UINT,
    style: UINT,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: HINSTANCE,
    h_icon: HICON,
    h_cursor: HCURSOR,
    hbr_background: HBRUSH,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: HICON,
}

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: UINT,
    w_param: WPARAM,
    l_param: LPARAM,
    time: DWORD,
    pt: POINT,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    f_erase: BOOL,
    rc_paint: RECT,
    f_restore: BOOL,
    f_inc_update: BOOL,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct DRAWITEMSTRUCT {
    ctl_type: UINT,
    ctl_id: UINT,
    item_id: UINT,
    item_action: UINT,
    item_state: UINT,
    hwnd_item: HWND,
    h_dc: HDC,
    rc_item: RECT,
    item_data: usize,
}

#[repr(C)]
struct INITCOMMONCONTROLSEX {
    dw_size: DWORD,
    dw_icc: DWORD,
}

const WS_OVERLAPPED: DWORD = 0x00000000;
const WS_CAPTION: DWORD = 0x00C00000;
const WS_SYSMENU: DWORD = 0x00080000;
const WS_MINIMIZEBOX: DWORD = 0x00020000;
const WS_VISIBLE: DWORD = 0x10000000;
const WS_CHILD: DWORD = 0x40000000;
const WS_TABSTOP: DWORD = 0x00010000;

const BS_AUTOCHECKBOX: DWORD = 0x0003;
const BS_OWNERDRAW: DWORD = 0x000B;
const BM_GETCHECK: UINT = 0x00F0;
const BM_SETCHECK: UINT = 0x00F1;
const BST_CHECKED: WPARAM = 1;

const WM_CREATE: UINT = 0x0001;
const WM_DESTROY: UINT = 0x0002;
const WM_PAINT: UINT = 0x000F;
const WM_SETFONT: UINT = 0x0030;
const WM_COMMAND: UINT = 0x0111;
const WM_CTLCOLORSTATIC: UINT = 0x0138;
const WM_CTLCOLORBTN: UINT = 0x0135;
const WM_DRAWITEM: UINT = 0x002B;
const WM_SETTINGCHANGE: UINT = 0x001A;

const PBM_SETRANGE: UINT = 0x0401;
const PBM_SETPOS: UINT = 0x0402;
const PBM_SETBARCOLOR: UINT = 0x0409;
const PBM_SETBKCOLOR: UINT = 0x2001;

const DT_CENTER: UINT = 0x0001;
const DT_VCENTER: UINT = 0x0004;
const DT_SINGLELINE: UINT = 0x0020;

const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;
const IDC_ARROW: *const u16 = 32512 as *const u16;
const TRANSPARENT: i32 = 1;
const FW_NORMAL: i32 = 400;
const FW_SEMIBOLD: i32 = 600;
const FW_BOLD: i32 = 700;
const CLEARTYPE_QUALITY: DWORD = 5;
const SW_SHOWNORMAL: i32 = 1;
const CREATE_NO_WINDOW: u32 = 0x08000000;

const HKEY_CURRENT_USER: HKEY = 0x80000001usize as HKEY;
const KEY_READ: DWORD = 0x20019;
const KEY_WRITE: DWORD = 0x20006;
const REG_SZ: DWORD = 1;
const REG_EXPAND_SZ: DWORD = 2;
const HWND_BROADCAST: HWND = 0xFFFFusize as HWND;
const SMTO_ABORTIFHUNG: UINT = 0x0002;
const ODS_SELECTED: UINT = 0x0001;

const ID_WL_CORE: usize = 101;
const ID_WL_VISUAL_HONEY: usize = 106;
const ID_WL_EMAIL: usize = 102;
const ID_WL_AI: usize = 103;
const ID_WL_GPU: usize = 104;
const ID_WL_VSCODE: usize = 105;
const ID_BTN_INSTALL: usize = 201;
const ID_BTN_OPEN: usize = 202;
const ID_BTN_UNINSTALL: usize = 203;
const ID_BTN_CLOSE: usize = 204;
const ID_BTN_LAUNCH_IDE: usize = 205;

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> HINSTANCE;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    fn CreateWindowExW(
        dw_ex_style: DWORD,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: DWORD,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        hwnd_parent: HWND,
        h_menu: HMENU,
        h_instance: HINSTANCE,
        lp_param: LPVOID,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: UINT, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn GetMessageW(lp_msg: *mut MSG, hwnd: HWND, min: UINT, max: UINT) -> BOOL;
    fn TranslateMessage(lp_msg: *const MSG) -> BOOL;
    fn DispatchMessageW(lp_msg: *const MSG) -> LRESULT;
    fn PostQuitMessage(exit_code: i32);
    fn ShowWindow(hwnd: HWND, n_cmd_show: i32) -> BOOL;
    fn UpdateWindow(hwnd: HWND) -> BOOL;
    fn DestroyWindow(hwnd: HWND) -> BOOL;
    fn SendMessageW(hwnd: HWND, msg: UINT, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn SendMessageTimeoutW(
        hwnd: HWND,
        msg: UINT,
        w_param: WPARAM,
        l_param: LPARAM,
        fu_flags: UINT,
        u_timeout: UINT,
        lpdw_result: *mut usize,
    ) -> LRESULT;
    fn SetWindowTextW(hwnd: HWND, lp_string: *const u16) -> BOOL;
    fn EnableWindow(hwnd: HWND, b_enable: BOOL) -> BOOL;
    fn LoadCursorW(h_instance: HINSTANCE, lp_cursor_name: *const u16) -> HCURSOR;
    fn GetSystemMetrics(n_index: i32) -> i32;
    fn BeginPaint(hwnd: HWND, lp_paint: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hwnd: HWND, lp_paint: *const PAINTSTRUCT) -> BOOL;
    fn FillRect(hdc: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    fn FrameRect(hdc: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    fn DrawTextW(hdc: HDC, lpch_text: *const u16, cch_text: i32, lprc: *mut RECT, format: UINT) -> i32;
    fn InvalidateRect(hwnd: HWND, lp_rect: *const RECT, b_erase: BOOL) -> BOOL;
    fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, u_type: UINT) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    fn CreateFontW(
        c_height: i32,
        c_width: i32,
        c_escapement: i32,
        c_orientation: i32,
        c_weight: i32,
        b_italic: DWORD,
        b_underline: DWORD,
        b_strikeout: DWORD,
        i_charset: DWORD,
        i_out_precision: DWORD,
        i_clip_precision: DWORD,
        i_quality: DWORD,
        i_pitch_and_family: DWORD,
        psz_face_name: *const u16,
    ) -> HFONT;
    fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
    fn SetBkColor(hdc: HDC, color: COLORREF) -> COLORREF;
    fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    fn DeleteObject(ho: HGDIOBJ) -> BOOL;
}

#[link(name = "comctl32")]
extern "system" {
    fn InitCommonControlsEx(picce: *const INITCOMMONCONTROLSEX) -> BOOL;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(
        h_key: HKEY,
        lp_sub_key: *const u16,
        reserved: DWORD,
        lp_class: *mut u16,
        dw_options: DWORD,
        sam_desired: DWORD,
        lp_security_attributes: LPVOID,
        phk_result: *mut HKEY,
        lpdw_disposition: *mut DWORD,
    ) -> i32;
    fn RegOpenKeyExW(
        h_key: HKEY,
        lp_sub_key: *const u16,
        ul_options: DWORD,
        sam_desired: DWORD,
        phk_result: *mut HKEY,
    ) -> i32;
    fn RegQueryValueExW(
        h_key: HKEY,
        lp_value_name: *const u16,
        lp_reserved: *mut DWORD,
        lp_type: *mut DWORD,
        lp_data: *mut u8,
        lpcb_data: *mut DWORD,
    ) -> i32;
    fn RegSetValueExW(
        h_key: HKEY,
        lp_value_name: *const u16,
        reserved: DWORD,
        dw_type: DWORD,
        lp_data: *const u8,
        cb_data: DWORD,
    ) -> i32;
    fn RegDeleteTreeW(h_key: HKEY, lp_sub_key: *const u16) -> i32;
    fn RegCloseKey(h_key: HKEY) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: HWND,
        lp_operation: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show_cmd: i32,
    ) -> HINSTANCE;
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

// =============================================================================
// REGISTRY + WORKLOAD INSTALLATION ENGINE
// =============================================================================
fn reg_set_str(subkey: &str, name: &str, value: &str, expand: bool) -> Result<(), String> {
    unsafe {
        let mut hkey: HKEY = null_mut();
        let sk = to_wide(subkey);
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sk.as_ptr(),
            0,
            null_mut(),
            0,
            KEY_WRITE,
            null_mut(),
            &mut hkey,
            null_mut(),
        );
        if rc != 0 {
            return Err(format!("RegCreateKeyExW('{}') failed ({}).", subkey, rc));
        }
        let vn = to_wide(name);
        let val = to_wide(value);
        let rc2 = RegSetValueExW(
            hkey,
            if name.is_empty() { null() } else { vn.as_ptr() },
            0,
            if expand { REG_EXPAND_SZ } else { REG_SZ },
            val.as_ptr() as *const u8,
            (val.len() * 2) as DWORD,
        );
        RegCloseKey(hkey);
        if rc2 != 0 {
            return Err(format!("RegSetValueExW('{}') failed ({}).", name, rc2));
        }
    }
    Ok(())
}

fn reg_get_str(subkey: &str, name: &str) -> Option<String> {
    unsafe {
        let mut hkey: HKEY = null_mut();
        let sk = to_wide(subkey);
        if RegOpenKeyExW(HKEY_CURRENT_USER, sk.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let vn = to_wide(name);
        let mut ty: DWORD = 0;
        let mut bytes: DWORD = 0;
        if RegQueryValueExW(hkey, vn.as_ptr(), null_mut(), &mut ty, null_mut(), &mut bytes) != 0
            || bytes < 2
        {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize + 1) / 2];
        let rc = RegQueryValueExW(
            hkey,
            vn.as_ptr(),
            null_mut(),
            &mut ty,
            buf.as_mut_ptr() as *mut u8,
            &mut bytes,
        );
        RegCloseKey(hkey);
        if rc != 0 {
            return None;
        }
        while buf.last() == Some(&0) {
            buf.pop();
        }
        Some(String::from_utf16_lossy(&buf))
    }
}

fn broadcast_env_change() {
    unsafe {
        let env_w = to_wide("Environment");
        let mut res: usize = 0;
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            env_w.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            1500,
            &mut res,
        );
    }
}

fn default_install_root() -> PathBuf {
    if let Ok(local) = env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("HoneyScript")
    } else if let Ok(profile) = env::var("USERPROFILE") {
        PathBuf::from(profile).join(".honey")
    } else {
        PathBuf::from(r"C:\HoneyScript")
    }
}

fn workspaces_root(custom_root: Option<&Path>) -> PathBuf {
    if let Some(r) = custom_root {
        return r.join("Workspaces");
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        PathBuf::from(profile).join("HoneyScript-Workspaces")
    } else {
        default_install_root().join("Workspaces")
    }
}

#[derive(Clone, Copy)]
struct WorkloadSelection {
    visual_honey: bool,
    email_studio: bool,
    ai_ml: bool,
    gpu_games: bool,
    vscode_ext: bool,
}

impl Default for WorkloadSelection {
    fn default() -> Self {
        Self {
            visual_honey: true,
            email_studio: true,
            ai_ml: true,
            gpu_games: true,
            vscode_ext: true,
        }
    }
}

impl WorkloadSelection {
    fn summary_text(&self) -> String {
        let mut lines = vec![
            "Included Components:".to_string(),
            "  • HTML+ & HoneyScript CLI v2.5.0".to_string(),
            "  • Native Rust `honey lsp` server".to_string(),
            "  • ACID <db>, fmt, test & eval".to_string(),
            "  • 01-web-app/ starter workspace".to_string(),
        ];
        let mut kb: usize = (HONEY_EXE_BYTES.len() / 1024) + 12;
        if self.visual_honey {
            lines.push("  • Visual Honey Desktop IDE (.exe)".to_string());
            lines.push("  • Start Menu + .htmp/.hny open".to_string());
            kb += VISUAL_HONEY_EXE_BYTES.len() / 1024;
        }
        if self.email_studio {
            lines.push("  • 02-email-studio/ (Gmail + SRI)".to_string());
            kb += 18;
        }
        if self.ai_ml {
            lines.push("  • 03-ai-ml-systems/ (Tensors + RAG)".to_string());
            kb += 24;
        }
        if self.gpu_games {
            lines.push("  • 04-gpu-games/ (WGSL + Physics)".to_string());
            kb += 24;
        }
        if self.vscode_ext {
            lines.push("  • VS Code Extension + LSP (.vsix)".to_string());
            kb += VSIX_BYTES.len() / 1024;
        }
        let mb = (kb as f64) / 1024.0;
        lines.push(String::new());
        lines.push(format!("Total space required: {:.2} MB", mb));
        lines.push("Zero admin UAC · Zero Node.js".to_string());
        lines.join("\r\n")
    }
}

struct InstallOpts {
    root: PathBuf,
    workspaces: PathBuf,
    workloads: WorkloadSelection,
    update_registry: bool,
}

fn find_vscode_cli() -> Option<PathBuf> {
    if let Ok(local) = env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local)
            .join("Programs")
            .join("Microsoft VS Code")
            .join("bin")
            .join("code.cmd");
        if p.exists() {
            return Some(p);
        }
    }
    let prog = PathBuf::from(r"C:\Program Files\Microsoft VS Code\bin\code.cmd");
    if prog.exists() {
        return Some(prog);
    }
    None
}

fn start_menu_shortcut_path() -> Option<PathBuf> {
    env::var("APPDATA").ok().map(|a| {
        PathBuf::from(a)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Visual Honey.lnk")
    })
}

fn create_start_menu_shortcut(target_exe: &Path, work_dir: &Path) {
    let Some(lnk_path) = start_menu_shortcut_path() else { return; };
    if let Some(parent) = lnk_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.Description = 'Visual Honey Desktop IDE for HTML+ & HoneyScript'; \
         $s.Save()",
        esc(&lnk_path),
        esc(target_exe),
        esc(work_dir)
    );
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

fn run_install<F: FnMut(u32, &str)>(opts: &InstallOpts, mut on_progress: F) -> Result<String, String> {
    let bin_dir = opts.root.join("bin");
    let exe_path = bin_dir.join("honey.exe");
    let vh_path = bin_dir.join("visual-honey.exe");
    let vsix_path = opts.root.join("honeyscript-2.5.0.vsix");
    let uninst_path = opts.root.join("Uninstall.exe");

    on_progress(10, "Creating HoneyScript runtime & workspace directories...");
    fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("Could not create '{}': {}", bin_dir.display(), e))?;
    fs::create_dir_all(&opts.workspaces)
        .map_err(|e| format!("Could not create '{}': {}", opts.workspaces.display(), e))?;

    on_progress(22, "Installing Core Engine: honey.exe v2.5.0 (+ honey lsp)...");
    fs::write(&exe_path, HONEY_EXE_BYTES)
        .map_err(|e| format!("Failed writing honey.exe: {}", e))?;
    if let Ok(cur) = env::current_exe() {
        if cur != uninst_path {
            let _ = fs::copy(&cur, &uninst_path);
        }
    }

    // Core Web Workload (Always installed)
    let w_web = opts.workspaces.join("01-web-app");
    let _ = fs::create_dir_all(&w_web);
    let _ = fs::write(w_web.join("hello.htmp"), STARTER_WEB_HTMP);

    let mut installed_workloads = vec!["Core+LSP"];

    if opts.workloads.visual_honey {
        on_progress(34, "Installing Visual Honey Desktop IDE (visual-honey.exe)...");
        fs::write(&vh_path, VISUAL_HONEY_EXE_BYTES)
            .map_err(|e| format!("Failed writing visual-honey.exe: {}", e))?;
        installed_workloads.push("VisualHoneyIDE");
    }

    if opts.workloads.email_studio {
        on_progress(46, "Installing Workload: HTML Email & Static Studio...");
        let w_email = opts.workspaces.join("02-email-studio");
        let _ = fs::create_dir_all(&w_email);
        let _ = fs::write(w_email.join("invoice-sheet.htmp"), TPL_INVOICE_SHEET);
        let _ = fs::write(w_email.join("invoice-email.htmp"), TPL_INVOICE_EMAIL);
        let _ = fs::write(w_email.join("invoice-studio.htmp"), TPL_INVOICE_STUDIO);
        installed_workloads.push("Email+Static");
    }

    if opts.workloads.ai_ml {
        on_progress(58, "Installing Workload: HoneyScript AI & ML Systems...");
        let w_ai = opts.workspaces.join("03-ai-ml-systems");
        let _ = fs::create_dir_all(&w_ai);
        let _ = fs::write(w_ai.join("rag-agent.hny"), TPL_AI_RAG);
        installed_workloads.push("AI/ML");
    }

    if opts.workloads.gpu_games {
        on_progress(68, "Installing Workload: 3D Games, GPU Shaders & Physics...");
        let w_gpu = opts.workspaces.join("04-gpu-games");
        let _ = fs::create_dir_all(&w_gpu);
        let _ = fs::write(w_gpu.join("neon-shader-sim.hny"), TPL_GPU_SIM);
        installed_workloads.push("GPU/3D");
    }

    if opts.update_registry {
        on_progress(78, "Updating User PATH, Start Menu, .htmp/.hny associations...");
        let bin_str = bin_dir.to_string_lossy().to_string();
        let current = reg_get_str("Environment", "Path").unwrap_or_default();
        let already = current
            .split(';')
            .any(|p| p.trim().eq_ignore_ascii_case(bin_str.trim()));
        if !already {
            let updated = if current.trim().is_empty() {
                bin_str
            } else {
                format!("{};{}", current.trim_end_matches(';'), bin_str)
            };
            reg_set_str("Environment", "Path", &updated, true)?;
            broadcast_env_change();
        }
        let _ = reg_set_str(r"Software\Classes\.htmp", "", "HoneyScript.HTMLPlus", false);
        let _ = reg_set_str(r"Software\Classes\.hny", "", "HoneyScript.Source", false);
        let _ = reg_set_str(r"Software\Classes\HoneyScript.HTMLPlus", "", "HTML+ Document (.htmp)", false);
        let _ = reg_set_str(r"Software\Classes\HoneyScript.Source", "", "HoneyScript Source (.hny)", false);

        if opts.workloads.visual_honey {
            let open_cmd = format!("\"{}\" \"%1\"", vh_path.display());
            let _ = reg_set_str(r"Software\Classes\HoneyScript.HTMLPlus\shell\open\command", "", &open_cmd, false);
            let _ = reg_set_str(r"Software\Classes\HoneyScript.HTMLPlus\shell\VisualHoney", "", "Open with Visual Honey", false);
            let _ = reg_set_str(r"Software\Classes\HoneyScript.HTMLPlus\shell\VisualHoney\command", "", &open_cmd, false);
            let _ = reg_set_str(r"Software\Classes\HoneyScript.Source\shell\open\command", "", &open_cmd, false);
            let _ = reg_set_str(r"Software\Classes\HoneyScript.Source\shell\VisualHoney", "", "Open with Visual Honey", false);
            let _ = reg_set_str(r"Software\Classes\HoneyScript.Source\shell\VisualHoney\command", "", &open_cmd, false);
            create_start_menu_shortcut(&vh_path, &opts.workspaces);
        }

        let uninst_key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\HoneyScript";
        let _ = reg_set_str(uninst_key, "DisplayName", "Visual Honey & HTML+ / HoneyScript v2.5.0", false);
        let _ = reg_set_str(uninst_key, "DisplayVersion", VERSION, false);
        let _ = reg_set_str(uninst_key, "Publisher", "Underlisted X", false);
        let _ = reg_set_str(uninst_key, "URLInfoAbout", "https://underlisted-x.com/honeyscript/", false);
        let _ = reg_set_str(uninst_key, "InstallLocation", &opts.root.to_string_lossy(), false);
        let _ = reg_set_str(
            uninst_key,
            "UninstallString",
            &format!("\"{}\" --uninstall", uninst_path.display()),
            false,
        );
    }

    if opts.workloads.vscode_ext {
        on_progress(88, "Installing Workload: VS Code Extension v2.5.0 (+ honey lsp)...");
        fs::write(&vsix_path, VSIX_BYTES)
            .map_err(|e| format!("Failed writing VS Code VSIX: {}", e))?;
        installed_workloads.push("VSCode");
        if opts.update_registry {
            if let Some(code_cmd) = find_vscode_cli() {
                let _ = Command::new(&code_cmd)
                    .args(["--install-extension", &vsix_path.to_string_lossy(), "--force"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output();
            }
        }
    }

    on_progress(96, "Verifying honey.exe --version...");
    let ver = Command::new(&exe_path)
        .arg("--version")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Verification failed: {}", e))?;
    if !ver.status.success() {
        return Err("Installed honey.exe failed --version check.".into());
    }
    let summary = format!(
        "Installed {} workloads ({})",
        installed_workloads.len(),
        installed_workloads.join(", ")
    );
    on_progress(100, &summary);
    Ok(summary)
}

fn run_uninstall(root: &Path) -> Result<(), String> {
    let bin_str = root.join("bin").to_string_lossy().to_string();
    if let Some(current) = reg_get_str("Environment", "Path") {
        let filtered: Vec<&str> = current
            .split(';')
            .filter(|p| !p.trim().is_empty() && !p.trim().eq_ignore_ascii_case(bin_str.trim()))
            .collect();
        let _ = reg_set_str("Environment", "Path", &filtered.join(";"), true);
        broadcast_env_change();
    }
    unsafe {
        for sub in [
            r"Software\Classes\.htmp",
            r"Software\Classes\.hny",
            r"Software\Classes\HoneyScript.HTMLPlus",
            r"Software\Classes\HoneyScript.Source",
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\HoneyScript",
        ] {
            let w = to_wide(sub);
            RegDeleteTreeW(HKEY_CURRENT_USER, w.as_ptr());
        }
    }
    if let Some(lnk) = start_menu_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }
    let _ = fs::remove_file(root.join("bin").join("honey.exe"));
    let _ = fs::remove_file(root.join("bin").join("visual-honey.exe"));
    let _ = fs::remove_file(root.join("honeyscript-2.5.0.vsix"));
    let _ = fs::remove_file(root.join("honeyscript-2.3.0.vsix"));
    let _ = fs::remove_dir(root.join("bin"));
    Ok(())
}

// =============================================================================
// VISUAL STUDIO-STYLE WORKLOAD INSTALLER GUI (NATIVE DARK-MODE WIN32)
// =============================================================================
struct UiState {
    br_bg: HBRUSH,
    br_card: HBRUSH,
    br_side: HBRUSH,
    br_accent: HBRUSH,
    br_accent_dark: HBRUSH,
    br_border: HBRUSH,
    br_btn_ghost: HBRUSH,
    font_title: HFONT,
    font_sub: HFONT,
    font_body: HFONT,
    font_small: HFONT,
    font_mono: HFONT,
    chk_core: HWND,
    chk_vh: HWND,
    chk_email: HWND,
    chk_ai: HWND,
    chk_gpu: HWND,
    chk_vscode: HWND,
    lbl_summary: HWND,
    prog: HWND,
    lbl_status: HWND,
    btn_install: HWND,
    btn_launch_ide: HWND,
    btn_open: HWND,
    installed_ok: bool,
    installed_vh: bool,
}

static mut UI: Option<UiState> = None;

fn make_font(size: i32, weight: i32, face: &str) -> HFONT {
    unsafe {
        let w = to_wide(face);
        CreateFontW(
            -size, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, CLEARTYPE_QUALITY, 0, w.as_ptr(),
        )
    }
}

unsafe fn create_ctl(
    parent: HWND,
    inst: HINSTANCE,
    cls: &str,
    text: &str,
    style: DWORD,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: usize,
    font: HFONT,
) -> HWND {
    let cw = to_wide(cls);
    let tw = to_wide(text);
    let hw = CreateWindowExW(
        0,
        cw.as_ptr(),
        tw.as_ptr(),
        style,
        x,
        y,
        w,
        h,
        parent,
        id as HMENU,
        inst,
        null_mut(),
    );
    if !font.is_null() {
        SendMessageW(hw, WM_SETFONT, font as WPARAM, 1);
    }
    hw
}

unsafe fn read_selection(ui: &UiState) -> WorkloadSelection {
    WorkloadSelection {
        visual_honey: SendMessageW(ui.chk_vh, BM_GETCHECK, 0, 0) as WPARAM == BST_CHECKED,
        email_studio: SendMessageW(ui.chk_email, BM_GETCHECK, 0, 0) as WPARAM == BST_CHECKED,
        ai_ml: SendMessageW(ui.chk_ai, BM_GETCHECK, 0, 0) as WPARAM == BST_CHECKED,
        gpu_games: SendMessageW(ui.chk_gpu, BM_GETCHECK, 0, 0) as WPARAM == BST_CHECKED,
        vscode_ext: SendMessageW(ui.chk_vscode, BM_GETCHECK, 0, 0) as WPARAM == BST_CHECKED,
    }
}

unsafe fn refresh_summary(ui: &UiState) {
    let sel = read_selection(ui);
    let txt = to_wide(&sel.summary_text());
    SetWindowTextW(ui.lbl_summary, txt.as_ptr());
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: UINT, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let inst = GetModuleHandleW(null());
            let br_bg = CreateSolidBrush(rgb(4, 9, 7));
            let br_card = CreateSolidBrush(rgb(10, 20, 16));
            let br_side = CreateSolidBrush(rgb(7, 15, 11));
            let br_accent = CreateSolidBrush(rgb(52, 232, 158));
            let br_accent_dark = CreateSolidBrush(rgb(36, 184, 124));
            let br_border = CreateSolidBrush(rgb(30, 82, 58));
            let br_btn_ghost = CreateSolidBrush(rgb(14, 28, 22));

            let font_title = make_font(22, FW_BOLD, "Segoe UI");
            let font_sub = make_font(13, FW_SEMIBOLD, "Segoe UI");
            let font_body = make_font(14, FW_SEMIBOLD, "Segoe UI");
            let font_small = make_font(12, FW_NORMAL, "Segoe UI");
            let font_mono = make_font(11, FW_NORMAL, "Consolas");

            let _ = create_ctl(
                hwnd, inst, "STATIC",
                "UNDERLISTED X  ·  WORKLOAD INSTALLER  ·  v2.5.0",
                WS_CHILD | WS_VISIBLE, 24, 18, 700, 16, 0, font_mono,
            );
            let _ = create_ctl(
                hwnd, inst, "STATIC",
                "HTML+ & HoneyScript — Select Workloads",
                WS_CHILD | WS_VISIBLE, 24, 38, 700, 28, 0, font_title,
            );
            let _ = create_ctl(
                hwnd, inst, "STATIC",
                "Don't break the internet or workflows. Extend it.  Choose the workloads you want installed:",
                WS_CHILD | WS_VISIBLE, 24, 68, 700, 20, 0, font_small,
            );

            // CORE WORKLOAD BANNER (Left pane top)
            let chk_core = create_ctl(
                hwnd, inst, "BUTTON",
                "  [CORE] HTML+ & HoneyScript Engine v2.5.0 (honey.exe + honey lsp)",
                WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX, 34, 106, 434, 22, ID_WL_CORE, font_body,
            );
            let _ = create_ctl(
                hwnd, inst, "STATIC",
                "CLI compiler, native LSP server, User PATH, ACID <db>, honey fmt/test & 01-web-app/",
                WS_CHILD | WS_VISIBLE, 52, 128, 418, 20, 0, font_small,
            );

            // FEATURED WORKLOAD: VISUAL HONEY DESKTOP IDE (Full width left pane)
            let chk_vh = create_ctl(
                hwnd, inst, "BUTTON",
                "  Visual Honey Desktop IDE (Recommended · Dark & Light Mode)",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 34, 170, 434, 22, ID_WL_VISUAL_HONEY, font_body,
            );
            let _ = create_ctl(
                hwnd, inst, "STATIC",
                "visual-honey.exe, Start Menu shortcut, .htmp/.hny file open, Teacher IntelliSense & Publish .exe.",
                WS_CHILD | WS_VISIBLE, 52, 193, 418, 22, 0, font_small,
            );

            // WORKLOAD CARD 1: EMAIL & STATIC
            let chk_email = create_ctl(
                hwnd, inst, "BUTTON",
                "  HTML Email & Static Kit",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 34, 238, 204, 22, ID_WL_EMAIL, font_body,
            );
            let _ = create_ctl(
                hwnd, inst, "STATIC",
                "Gmail/Outlook <table> builder, hash-pinned SRI includes & 02-email-studio/.",
                WS_CHILD | WS_VISIBLE, 36, 264, 202, 52, 0, font_small,
            );

            // WORKLOAD CARD 2: AI & ML SYSTEMS
            let chk_ai = create_ctl(
                hwnd, inst, "BUTTON",
                "  AI & ML Systems (.hny)",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 260, 238, 208, 22, ID_WL_AI, font_body,
            );
            let _ = create_ctl(
                hwnd, inst, "STATIC",
                "<tensor> matmul/softmax, local Vector RAG <db>, <agent>/<eval> & 03-ai-ml-systems/.",
                WS_CHILD | WS_VISIBLE, 262, 264, 206, 52, 0, font_small,
            );

            // WORKLOAD CARD 3: 3D GAMES & GPU SHADERS
            let chk_gpu = create_ctl(
                hwnd, inst, "BUTTON",
                "  3D Games & GPU Shaders",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 34, 340, 204, 22, ID_WL_GPU, font_body,
            );
            let _ = create_ctl(
                hwnd, inst, "STATIC",
                "WGSL/GLSL <shader> validation, vec3-* math, 3D physics & 04-gpu-games/.",
                WS_CHILD | WS_VISIBLE, 36, 366, 202, 52, 0, font_small,
            );

            // WORKLOAD CARD 4: VS CODE IDE EXTENSION
            let chk_vscode = create_ctl(
                hwnd, inst, "BUTTON",
                "  VS Code Extension + LSP",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 260, 340, 208, 22, ID_WL_VSCODE, font_body,
            );
            let _ = create_ctl(
                hwnd, inst, "STATIC",
                "Auto-installs honeyscript-2.5.0.vsix wired to native Rust `honey lsp` & honey fmt.",
                WS_CHILD | WS_VISIBLE, 262, 366, 206, 52, 0, font_small,
            );

            for &c in &[chk_core, chk_vh, chk_email, chk_ai, chk_gpu, chk_vscode] {
                SendMessageW(c, BM_SETCHECK, BST_CHECKED, 0);
            }
            EnableWindow(chk_core, 0);

            // RIGHT SIDEBAR: INSTALLATION DETAILS
            let _ = create_ctl(
                hwnd, inst, "STATIC",
                "INSTALLATION DETAILS",
                WS_CHILD | WS_VISIBLE, 504, 110, 224, 18, 0, font_mono,
            );
            let lbl_summary = create_ctl(
                hwnd, inst, "STATIC",
                "",
                WS_CHILD | WS_VISIBLE, 504, 134, 226, 286, 0, font_mono,
            );

            // FOOTER PROGRESS + BUTTONS
            let prog = create_ctl(
                hwnd, inst, "msctls_progress32", "",
                WS_CHILD | WS_VISIBLE, 24, 444, 712, 16, 0, null_mut(),
            );
            SendMessageW(prog, PBM_SETRANGE, 0, (100isize << 16) | 0);
            SendMessageW(prog, PBM_SETBKCOLOR, 0, rgb(10, 22, 16) as LPARAM);
            SendMessageW(prog, PBM_SETBARCOLOR, 0, rgb(52, 232, 158) as LPARAM);

            let dest_hint = format!(
                "Ready · Install dir: {} · Workspaces: {}",
                default_install_root().display(),
                workspaces_root(None).display()
            );
            let lbl_status = create_ctl(
                hwnd, inst, "STATIC", &dest_hint,
                WS_CHILD | WS_VISIBLE, 24, 468, 712, 28, 0, font_mono,
            );

            let btn_install = create_ctl(
                hwnd, inst, "BUTTON", "Install Workloads",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW, 24, 506, 174, 40, ID_BTN_INSTALL, font_sub,
            );
            let btn_launch_ide = create_ctl(
                hwnd, inst, "BUTTON", "Launch Visual Honey",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW, 208, 506, 166, 40, ID_BTN_LAUNCH_IDE, font_sub,
            );
            EnableWindow(btn_launch_ide, 0);
            let btn_open = create_ctl(
                hwnd, inst, "BUTTON", "Workspaces",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW, 384, 506, 118, 40, ID_BTN_OPEN, font_sub,
            );
            EnableWindow(btn_open, 0);

            let _btn_uninstall = create_ctl(
                hwnd, inst, "BUTTON", "Uninstall",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW, 548, 506, 92, 40, ID_BTN_UNINSTALL, font_sub,
            );
            let _btn_close = create_ctl(
                hwnd, inst, "BUTTON", "Close",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW, 650, 506, 86, 40, ID_BTN_CLOSE, font_sub,
            );

            let state = UiState {
                br_bg, br_card, br_side, br_accent, br_accent_dark, br_border, br_btn_ghost,
                font_title, font_sub, font_body, font_small, font_mono,
                chk_core, chk_vh, chk_email, chk_ai, chk_gpu, chk_vscode,
                lbl_summary, prog, lbl_status, btn_install, btn_launch_ide, btn_open,
                installed_ok: false,
                installed_vh: false,
            };
            refresh_summary(&state);
            UI = Some(state);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = core::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Some(ref ui) = *core::ptr::addr_of!(UI) {
                let bg = RECT { left: 0, top: 0, right: 780, bottom: 620 };
                FillRect(hdc, &bg, ui.br_bg);
                let top_bar = RECT { left: 0, top: 0, right: 780, bottom: 4 };
                FillRect(hdc, &top_bar, ui.br_accent);

                // Core banner card
                let r_core = RECT { left: 24, top: 98, right: 478, bottom: 154 };
                FillRect(hdc, &r_core, ui.br_card);
                FrameRect(hdc, &r_core, ui.br_border);

                // Featured Visual Honey Desktop IDE card
                let r_vh = RECT { left: 24, top: 162, right: 478, bottom: 222 };
                FillRect(hdc, &r_vh, ui.br_card);
                FrameRect(hdc, &r_vh, ui.br_accent);

                // 4 Workload cards (2x2 grid)
                for r in [
                    RECT { left: 24, top: 230, right: 244, bottom: 324 },
                    RECT { left: 252, top: 230, right: 478, bottom: 324 },
                    RECT { left: 24, top: 332, right: 244, bottom: 426 },
                    RECT { left: 252, top: 332, right: 478, bottom: 426 },
                ] {
                    FillRect(hdc, &r, ui.br_card);
                    FrameRect(hdc, &r, ui.br_border);
                }

                // Right Installation Details sidebar
                let r_side = RECT { left: 492, top: 98, right: 736, bottom: 426 };
                FillRect(hdc, &r_side, ui.br_side);
                FrameRect(hdc, &r_side, ui.br_border);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = w_param as HDC;
            let ctl = l_param as HWND;
            if let Some(ref ui) = *core::ptr::addr_of!(UI) {
                SetBkMode(hdc, TRANSPARENT);
                if ctl == ui.lbl_status {
                    SetTextColor(hdc, rgb(104, 247, 184));
                    SetBkColor(hdc, rgb(4, 9, 7));
                    return ui.br_bg as LRESULT;
                }
                if ctl == ui.lbl_summary {
                    SetTextColor(hdc, rgb(176, 224, 200));
                    SetBkColor(hdc, rgb(7, 15, 11));
                    return ui.br_side as LRESULT;
                }
                if ctl == ui.chk_core
                    || ctl == ui.chk_vh
                    || ctl == ui.chk_email
                    || ctl == ui.chk_ai
                    || ctl == ui.chk_gpu
                    || ctl == ui.chk_vscode
                {
                    SetTextColor(hdc, rgb(242, 250, 246));
                    SetBkColor(hdc, rgb(10, 20, 16));
                    return ui.br_card as LRESULT;
                }
                SetTextColor(hdc, rgb(208, 228, 218));
                SetBkColor(hdc, rgb(4, 9, 7));
                return ui.br_bg as LRESULT;
            }
            DefWindowProcW(hwnd, msg, w_param, l_param)
        }
        WM_DRAWITEM => {
            let dis = &*(l_param as *const DRAWITEMSTRUCT);
            if let Some(ref ui) = *core::ptr::addr_of!(UI) {
                let id = dis.ctl_id as usize;
                let pressed = (dis.item_state & ODS_SELECTED) != 0;
                let primary = id == ID_BTN_INSTALL;
                let fill = if primary {
                    if pressed { ui.br_accent_dark } else { ui.br_accent }
                } else {
                    ui.br_btn_ghost
                };
                FillRect(dis.h_dc, &dis.rc_item, fill);
                FrameRect(
                    dis.h_dc,
                    &dis.rc_item,
                    if primary || (id == ID_BTN_LAUNCH_IDE && ui.installed_vh) {
                        ui.br_accent
                    } else {
                        ui.br_border
                    },
                );
                SetBkMode(dis.h_dc, TRANSPARENT);
                SetTextColor(
                    dis.h_dc,
                    if primary {
                        rgb(2, 5, 4)
                    } else if (id == ID_BTN_OPEN && !ui.installed_ok)
                        || (id == ID_BTN_LAUNCH_IDE && !ui.installed_vh)
                    {
                        rgb(95, 118, 106)
                    } else if id == ID_BTN_LAUNCH_IDE && ui.installed_vh {
                        rgb(104, 247, 184)
                    } else {
                        rgb(235, 245, 240)
                    },
                );
                let prev = SelectObject(dis.h_dc, ui.font_sub as HGDIOBJ);
                let label = match id {
                    ID_BTN_INSTALL => if ui.installed_ok { "Modify / Update" } else { "Install Workloads" },
                    ID_BTN_LAUNCH_IDE => "Launch Visual Honey",
                    ID_BTN_OPEN => "Workspaces",
                    ID_BTN_UNINSTALL => "Uninstall",
                    _ => "Close",
                };
                let lw = to_wide(label);
                let mut rc = dis.rc_item;
                DrawTextW(dis.h_dc, lw.as_ptr(), -1, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SelectObject(dis.h_dc, prev);
            }
            1
        }
        WM_COMMAND => {
            let id = w_param & 0xFFFF;
            if let Some(ref mut ui) = *core::ptr::addr_of_mut!(UI) {
                match id {
                    ID_WL_VISUAL_HONEY | ID_WL_EMAIL | ID_WL_AI | ID_WL_GPU | ID_WL_VSCODE => {
                        refresh_summary(ui);
                    }
                    ID_BTN_INSTALL => {
                        let sel = read_selection(ui);
                        let opts = InstallOpts {
                            root: default_install_root(),
                            workspaces: workspaces_root(None),
                            workloads: sel,
                            update_registry: true,
                        };
                        let prog = ui.prog;
                        let lbl = ui.lbl_status;
                        let res = run_install(&opts, |pct, txt| {
                            SendMessageW(prog, PBM_SETPOS, pct as WPARAM, 0);
                            let tw = to_wide(txt);
                            SetWindowTextW(lbl, tw.as_ptr());
                            UpdateWindow(hwnd);
                        });
                        match res {
                            Ok(summary) => {
                                ui.installed_ok = true;
                                ui.installed_vh = sel.visual_honey;
                                EnableWindow(ui.btn_open, 1);
                                EnableWindow(ui.btn_launch_ide, if sel.visual_honey { 1 } else { 0 });
                                let tw = to_wide(&format!("Done! {}", summary));
                                SetWindowTextW(ui.lbl_status, tw.as_ptr());
                                InvalidateRect(ui.btn_install, null(), 1);
                                InvalidateRect(ui.btn_launch_ide, null(), 1);
                                InvalidateRect(ui.btn_open, null(), 1);
                            }
                            Err(e) => {
                                let tw = to_wide(&format!("Error: {}", e));
                                SetWindowTextW(ui.lbl_status, tw.as_ptr());
                                let cap = to_wide("HoneyScript Setup Error");
                                MessageBoxW(hwnd, tw.as_ptr(), cap.as_ptr(), 0x10);
                            }
                        }
                    }
                    ID_BTN_LAUNCH_IDE => {
                        let vh_exe = default_install_root().join("bin").join("visual-honey.exe");
                        let op = to_wide("open");
                        let pw = to_wide(&vh_exe.to_string_lossy());
                        ShellExecuteW(hwnd, op.as_ptr(), pw.as_ptr(), null(), null(), SW_SHOWNORMAL);
                    }
                    ID_BTN_OPEN => {
                        let ws = workspaces_root(None);
                        let op = to_wide("open");
                        let pw = to_wide(&ws.to_string_lossy());
                        ShellExecuteW(hwnd, op.as_ptr(), pw.as_ptr(), null(), null(), SW_SHOWNORMAL);
                    }
                    ID_BTN_UNINSTALL => {
                        let _ = run_uninstall(&default_install_root());
                        ui.installed_ok = false;
                        ui.installed_vh = false;
                        EnableWindow(ui.btn_open, 0);
                        EnableWindow(ui.btn_launch_ide, 0);
                        SendMessageW(ui.prog, PBM_SETPOS, 0, 0);
                        let tw = to_wide("Uninstalled Visual Honey & HTML+ / HoneyScript cleanly.");
                        SetWindowTextW(ui.lbl_status, tw.as_ptr());
                        InvalidateRect(ui.btn_install, null(), 1);
                        InvalidateRect(ui.btn_launch_ide, null(), 1);
                        InvalidateRect(ui.btn_open, null(), 1);
                    }
                    ID_BTN_CLOSE => {
                        DestroyWindow(hwnd);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            if let Some(ui) = (*core::ptr::addr_of_mut!(UI)).take() {
                DeleteObject(ui.br_bg as HGDIOBJ);
                DeleteObject(ui.br_card as HGDIOBJ);
                DeleteObject(ui.br_side as HGDIOBJ);
                DeleteObject(ui.br_accent as HGDIOBJ);
                DeleteObject(ui.br_accent_dark as HGDIOBJ);
                DeleteObject(ui.br_border as HGDIOBJ);
                DeleteObject(ui.br_btn_ghost as HGDIOBJ);
                DeleteObject(ui.font_title as HGDIOBJ);
                DeleteObject(ui.font_sub as HGDIOBJ);
                DeleteObject(ui.font_body as HGDIOBJ);
                DeleteObject(ui.font_small as HGDIOBJ);
                DeleteObject(ui.font_mono as HGDIOBJ);
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w_param, l_param),
    }
}

fn parse_workloads_flag(raw: &str) -> WorkloadSelection {
    let lower = raw.to_ascii_lowercase();
    if lower == "all" {
        return WorkloadSelection::default();
    }
    let parts: Vec<&str> = lower.split(',').map(|s| s.trim()).collect();
    WorkloadSelection {
        visual_honey: parts
            .iter()
            .any(|&p| p == "desktop" || p == "studio" || p == "visual-honey" || p == "visualhoney" || p == "ide"),
        email_studio: parts.iter().any(|&p| p == "email" || p == "static"),
        ai_ml: parts.iter().any(|&p| p == "ai" || p == "ml"),
        gpu_games: parts.iter().any(|&p| p == "gpu" || p == "games" || p == "3d"),
        vscode_ext: parts.iter().any(|&p| p == "vscode"),
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.iter().any(|a| a == "--silent" || a == "-S") {
        let mut custom_dir: Option<PathBuf> = None;
        let mut no_reg = false;
        let mut workloads = WorkloadSelection::default();
        let mut i = 1;
        while i < args.len() {
            if args[i] == "--dir" && i + 1 < args.len() {
                custom_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            } else if args[i] == "--workloads" && i + 1 < args.len() {
                workloads = parse_workloads_flag(&args[i + 1]);
                i += 2;
            } else if args[i] == "--no-reg" {
                no_reg = true;
                i += 1;
            } else {
                i += 1;
            }
        }
        let root = custom_dir.clone().unwrap_or_else(default_install_root);
        let ws = workspaces_root(custom_dir.as_deref());
        let opts = InstallOpts {
            root,
            workspaces: ws,
            workloads,
            update_registry: !no_reg,
        };
        if let Err(e) = run_install(&opts, |_, _| {}) {
            eprintln!("Install error: {}", e);
            std::process::exit(1);
        }
        return;
    }

    if args.iter().any(|a| a == "--uninstall") {
        let _ = run_uninstall(&default_install_root());
        if !args.iter().any(|a| a == "--quiet") {
            unsafe {
                let msg = to_wide("HTML+ & HoneyScript v2.5.0 has been uninstalled.");
                let cap = to_wide("HoneyScript Uninstaller");
                MessageBoxW(null_mut(), msg.as_ptr(), cap.as_ptr(), 0x40);
            }
        }
        return;
    }

    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dw_size: core::mem::size_of::<INITCOMMONCONTROLSEX>() as DWORD,
            dw_icc: 0x00000020,
        };
        InitCommonControlsEx(&icc);

        let inst = GetModuleHandleW(null());
        let cls_name = to_wide("HoneyScriptWorkloadSetupV25");
        let wc = WNDCLASSEXW {
            cb_size: core::mem::size_of::<WNDCLASSEXW>() as UINT,
            style: 0x0003,
            lpfn_wnd_proc: Some(wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: inst,
            h_icon: null_mut(),
            h_cursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: cls_name.as_ptr(),
            h_icon_sm: null_mut(),
        };
        RegisterClassExW(&wc);

        let w = 776;
        let h = 604;
        let sx = GetSystemMetrics(SM_CXSCREEN);
        let sy = GetSystemMetrics(SM_CYSCREEN);
        let x = (sx - w) / 2;
        let y = (sy - h) / 2;

        let title = to_wide("HTML+ & HoneyScript v2.5.0 — Workload Installer");
        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            inst,
            null_mut(),
        );
        ShowWindow(hwnd, SW_SHOWNORMAL);
        UpdateWindow(hwnd);

        let mut msg: MSG = core::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
