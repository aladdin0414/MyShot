#![windows_subsystem = "windows"]

use arboard::{Clipboard, ImageData};
use chrono::Local;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};
use std::borrow::Cow;
use std::env;
use std::fs::{self, File};
use std::io::BufWriter;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::{
    ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CLEARTYPE_QUALITY, CreateBitmap,
    CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateRectRgn,
    CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    Ellipse, EndPaint, FF_DONTCARE, FW_BOLD, FW_NORMAL, FillRect, GetDC, GetDIBits, GetStockObject,
    GetTextExtentPoint32W, HBITMAP, HBRUSH, HDC, HFONT, HPEN, InvalidateRect, LineTo, MoveToEx,
    NULL_BRUSH, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, Polygon, Polyline, Rectangle, ReleaseDC,
    RoundRect, SRCCOPY, ScreenToClient, SelectClipRgn, SelectObject, SetBkColor, SetBkMode,
    SetDIBits, SetTextColor, TRANSPARENT, TextOutW, UpdateWindow,
};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, RegisterHotKey, ReleaseCapture, SetCapture, SetFocus, UnregisterHotKey,
    VK_CONTROL, VK_ESCAPE, VK_F1, VK_RETURN,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_HREDRAW, CS_VREDRAW, CallNextHookEx, CreateIconIndirect, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW,
    FindWindowW, GWLP_USERDATA, GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, HICON, ICONINFO, IDC_ARROW, IDC_CROSS, IDC_HAND,
    IDC_IBEAM, IMAGE_ICON, KBDLLHOOKSTRUCT, LR_DEFAULTSIZE, LoadCursorW, LoadImageW, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
    SM_CXSMICON, SM_CXVIRTUALSCREEN, SM_CYSMICON, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_SHOW, SendMessageW, SetCursor, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowsHookExW, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON,
    TrackPopupMenu, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP, WM_COMMAND,
    WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NULL, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SETFONT, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW, WS_BORDER, WS_CHILD,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const ES_AUTOHSCROLL: u32 = 0x0080;

const HOTKEY_ID: i32 = 1;
const TRAY_ICON_ID: u32 = 1001;
const WM_TRAYICON: u32 = WM_APP + 1;
const WM_APP_CAPTURE: u32 = WM_APP + 2;

const MENU_CAPTURE: usize = 2001;
const MENU_OPEN_DIR: usize = 2002;
const MENU_AUTOSTART: usize = 2003;
const MENU_EXIT: usize = 2004;

const RUN_REG_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const AUTOSTART_VALUE_NAME: &str = "MyShot";

// GDI COLORREF (0x00BBGGRR)
const COLOR_RED: u32 = 0x0030_3BFF; // #FF3B30
const COLOR_YELLOW: u32 = 0x0000_CCFF; // #FFCC00
const COLOR_GREEN: u32 = 0x0059_C734; // #34C759
const COLOR_BLUE: u32 = 0x00FF_840A; // #0A84FF
const PALETTE: [u32; 4] = [COLOR_RED, COLOR_YELLOW, COLOR_GREEN, COLOR_BLUE];

static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static F1_DOWN: AtomicBool = AtomicBool::new(false);
static IS_SELECTING: AtomicBool = AtomicBool::new(false);
static REGISTER_OVERLAY_CLASS_ONCE: Once = Once::new();

struct Strings {
    menu_capture: &'static str,
    menu_open_dir: &'static str,
    menu_autostart: &'static str,
    menu_exit: &'static str,
    started_title: &'static str,
    saved_title: &'static str,
    saved_msg_prefix: &'static str,
    partial_fail_title: &'static str,
    clip_fail_prefix: &'static str,
    save_fail_prefix: &'static str,
    capture_fail_title: &'static str,
    capture_err_title: &'static str,
    autostart_title: &'static str,
    autostart_on: &'static str,
    autostart_off: &'static str,
    setting_fail_title: &'static str,
}

const ZH_STRINGS: Strings = Strings {
    menu_capture: "区域截屏 (F1)",
    menu_open_dir: "打开保存目录",
    menu_autostart: "开机自启动",
    menu_exit: "退出",
    started_title: "MyShot 已启动",
    saved_title: "截屏完成",
    saved_msg_prefix: "已复制到剪贴板并保存为",
    partial_fail_title: "部分失败",
    clip_fail_prefix: "已保存本地，但剪贴板失败",
    save_fail_prefix: "已复制剪贴板，但保存失败",
    capture_fail_title: "截屏失败",
    capture_err_title: "截屏出错",
    autostart_title: "开机自启动设置",
    autostart_on: "已开启开机自启动",
    autostart_off: "已关闭开机自启动",
    setting_fail_title: "设置失败",
};

const EN_STRINGS: Strings = Strings {
    menu_capture: "Capture Region (F1)",
    menu_open_dir: "Open Save Folder",
    menu_autostart: "Start with Windows",
    menu_exit: "Exit",
    started_title: "MyShot Started",
    saved_title: "Screenshot Saved",
    saved_msg_prefix: "Copied to clipboard & saved as",
    partial_fail_title: "Partial Failure",
    clip_fail_prefix: "Saved to disk, clipboard failed",
    save_fail_prefix: "Copied to clipboard, save failed",
    capture_fail_title: "Capture Failed",
    capture_err_title: "Capture Error",
    autostart_title: "Auto-Start",
    autostart_on: "Start with Windows enabled",
    autostart_off: "Start with Windows disabled",
    setting_fail_title: "Setting Failed",
};

#[inline]
fn tr() -> &'static Strings {
    // Primary language ID 0x04 = LANG_CHINESE (Simplified & Traditional)
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    if (lang_id & 0x03FF) == 0x04 {
        &ZH_STRINGS
    } else {
        &EN_STRINGS
    }
}

#[inline]
fn trim_working_set() {
    unsafe {
        SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0);
    }
}

unsafe extern "system" fn low_level_keyboard_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code >= 0 {
        let kb = unsafe { &*(l_param as *const KBDLLHOOKSTRUCT) };
        if kb.vkCode == VK_F1 as u32 {
            let msg = w_param as u32;
            if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                if !F1_DOWN.swap(true, Ordering::SeqCst) && !IS_SELECTING.load(Ordering::SeqCst) {
                    let hwnd = TRAY_HWND.load(Ordering::SeqCst) as HWND;
                    if !hwnd.is_null() {
                        unsafe {
                            PostMessageW(hwnd, WM_APP_CAPTURE, 0, 0);
                        }
                    }
                }
                return 1;
            } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
                F1_DOWN.store(false, Ordering::SeqCst);
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(ptr::null_mut(), n_code, w_param, l_param) }
}

/// 生成 32x32 蓝底白色取景框托盘图标
fn create_tray_icon() -> HICON {
    const SIZE: i32 = 32;
    let mut bgra = [0u8; (SIZE * SIZE * 4) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = ((y * SIZE + x) * 4) as usize;
            let in_corner = (x < 4 && y < 4 && (4 - x) * (4 - x) + (4 - y) * (4 - y) > 16)
                || (x >= SIZE - 4
                    && y < 4
                    && (x - (SIZE - 5)) * (x - (SIZE - 5)) + (4 - y) * (4 - y) > 16)
                || (x < 4
                    && y >= SIZE - 4
                    && (4 - x) * (4 - x) + (y - (SIZE - 5)) * (y - (SIZE - 5)) > 16)
                || (x >= SIZE - 4
                    && y >= SIZE - 4
                    && (x - (SIZE - 5)) * (x - (SIZE - 5)) + (y - (SIZE - 5)) * (y - (SIZE - 5))
                        > 16);

            if in_corner {
                continue;
            }

            let is_top_left =
                (x >= 6 && x <= 12 && y >= 6 && y <= 8) || (x >= 6 && x <= 8 && y >= 6 && y <= 12);
            let is_top_right = (x >= 19 && x <= 25 && y >= 6 && y <= 8)
                || (x >= 23 && x <= 25 && y >= 6 && y <= 12);
            let is_bottom_left = (x >= 6 && x <= 12 && y >= 23 && y <= 25)
                || (x >= 6 && x <= 8 && y >= 19 && y <= 25);
            let is_bottom_right = (x >= 19 && x <= 25 && y >= 23 && y <= 25)
                || (x >= 23 && x <= 25 && y >= 19 && y <= 25);
            let dx = x - 16;
            let dy = y - 16;
            let is_center = dx * dx + dy * dy <= 10;

            if is_top_left || is_top_right || is_bottom_left || is_bottom_right || is_center {
                bgra[idx] = 255;
                bgra[idx + 1] = 255;
                bgra[idx + 2] = 255;
                bgra[idx + 3] = 255;
            } else {
                bgra[idx] = 0xE5;
                bgra[idx + 1] = 0x88;
                bgra[idx + 2] = 0x1E;
                bgra[idx + 3] = 255;
            }
        }
    }

    unsafe {
        let color_bmp = CreateBitmap(SIZE, SIZE, 1, 32, bgra.as_ptr() as *const _);
        let mask_bmp = CreateBitmap(SIZE, SIZE, 1, 1, ptr::null());
        let icon_info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let hicon = CreateIconIndirect(&icon_info);
        DeleteObject(color_bmp);
        DeleteObject(mask_bmp);
        hicon
    }
}

fn copy_wide_to_buf(text: &str, buf: &mut [u16]) {
    buf.fill(0);
    let max_len = buf.len().saturating_sub(1);
    for (dst, src) in buf.iter_mut().take(max_len).zip(text.encode_utf16()) {
        *dst = src;
    }
}

fn add_tray_icon(hwnd: HWND, hicon: HICON) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = hicon;
        copy_wide_to_buf("MyShot (F1)", &mut nid.szTip);
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn show_tray_balloon(hwnd: HWND, title: &str, message: &str) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO;
        copy_wide_to_buf(title, &mut nid.szInfoTitle);
        copy_wide_to_buf(message, &mut nid.szInfo);
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ICON_ID;
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn is_autostart_enabled() -> bool {
    let subkey = to_wide(RUN_REG_SUBKEY);
    let value_name = to_wide(AUTOSTART_VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let status = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        );
        RegCloseKey(hkey);
        status == ERROR_SUCCESS
    }
}

fn set_autostart(enabled: bool, custom_dir: Option<&Path>) -> Result<(), String> {
    let subkey = to_wide(RUN_REG_SUBKEY);
    let value_name = to_wide(AUTOSTART_VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = ptr::null_mut();
        let open_status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if open_status != ERROR_SUCCESS {
            return Err(format!("打开注册表失败 (错误码 {open_status})"));
        }

        let res = if enabled {
            let exe = env::current_exe().map_err(|e| format!("获取程序路径失败: {e}"))?;
            let cmd = if let Some(dir) = custom_dir {
                format!("\"{}\" \"{}\"", exe.display(), dir.display())
            } else {
                format!("\"{}\"", exe.display())
            };
            let cmd_w = to_wide(&cmd);
            let byte_len = (cmd_w.len() * size_of::<u16>()) as u32;
            let status = RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                cmd_w.as_ptr() as *const u8,
                byte_len,
            );
            if status == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("写入开机自启项失败 (错误码 {status})"))
            }
        } else {
            let status = RegDeleteValueW(hkey, value_name.as_ptr());
            if status == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("移除开机自启项失败 (错误码 {status})"))
            }
        };

        RegCloseKey(hkey);
        res
    }
}

fn show_tray_menu(hwnd: HWND) {
    let s = tr();
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }

        let item_capture = to_wide(s.menu_capture);
        let item_open = to_wide(s.menu_open_dir);
        let item_autostart = to_wide(s.menu_autostart);
        let item_exit = to_wide(s.menu_exit);

        let autostart_flags = MF_STRING
            | if is_autostart_enabled() {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };

        AppendMenuW(menu, MF_STRING, MENU_CAPTURE, item_capture.as_ptr());
        AppendMenuW(menu, MF_STRING, MENU_OPEN_DIR, item_open.as_ptr());
        AppendMenuW(menu, autostart_flags, MENU_AUTOSTART, item_autostart.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        AppendMenuW(menu, MF_STRING, MENU_EXIT, item_exit.as_ptr());

        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);

        SetForegroundWindow(hwnd);
        TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

fn open_folder_in_explorer(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    let verb = to_wide("open");
    let path_w = to_wide(&dir.to_string_lossy());
    unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            path_w.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOW,
        );
    }
}

struct CapturedImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

fn make_bmi(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [unsafe { std::mem::zeroed() }],
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[inline]
fn loword_i32(v: isize) -> i32 {
    (v as u16 as i16) as i32
}

#[inline]
fn hiword_i32(v: isize) -> i32 {
    (((v >> 16) as u16) as i16) as i32
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DrawTool {
    Pen,
    Rect,
    Ellipse,
    Arrow,
    Text,
}

#[derive(Clone)]
enum Annotation {
    Pen {
        color: u32,
        points: Vec<POINT>,
    },
    Rect {
        color: u32,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
    },
    Ellipse {
        color: u32,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
    },
    Arrow {
        color: u32,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
    },
    Text {
        color: u32,
        x: i32,
        y: i32,
        text: String,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Selecting,
    Annotating,
}

#[derive(Clone, Copy)]
enum ToolbarAction {
    Tool(DrawTool),
    Color(u32),
    Undo,
    Confirm,
    Cancel,
}

struct ToolbarButton {
    rect: RECT,
    action: ToolbarAction,
}

#[inline]
fn pt_in_rect(x: i32, y: i32, r: &RECT) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

#[inline]
fn dp(px: i32, scale: f32) -> i32 {
    (px as f32 * scale).round().max(1.0) as i32
}

fn draw_annotation(hdc: HDC, ann: &Annotation, ox: i32, oy: i32, scale: f32, text_font: HFONT) {
    let stroke_w = dp(3, scale);
    unsafe {
        match ann {
            Annotation::Pen { color, points } => {
                if points.len() < 2 {
                    return;
                }
                let pen = CreatePen(PS_SOLID, stroke_w, *color);
                let old_pen = SelectObject(hdc, pen);
                if ox == 0 && oy == 0 {
                    Polyline(hdc, points.as_ptr(), points.len() as i32);
                } else {
                    let shifted: Vec<POINT> = points
                        .iter()
                        .map(|p| POINT {
                            x: p.x - ox,
                            y: p.y - oy,
                        })
                        .collect();
                    Polyline(hdc, shifted.as_ptr(), shifted.len() as i32);
                }
                SelectObject(hdc, old_pen);
                DeleteObject(pen);
            }
            Annotation::Rect {
                color,
                x1,
                y1,
                x2,
                y2,
            } => {
                let l = (*x1).min(*x2) - ox;
                let t = (*y1).min(*y2) - oy;
                let r = (*x1).max(*x2) - ox;
                let b = (*y1).max(*y2) - oy;
                let pen = CreatePen(PS_SOLID, stroke_w, *color);
                let old_pen = SelectObject(hdc, pen);
                let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
                Rectangle(hdc, l, t, r, b);
                SelectObject(hdc, old_brush);
                SelectObject(hdc, old_pen);
                DeleteObject(pen);
            }
            Annotation::Ellipse {
                color,
                x1,
                y1,
                x2,
                y2,
            } => {
                let l = (*x1).min(*x2) - ox;
                let t = (*y1).min(*y2) - oy;
                let r = (*x1).max(*x2) - ox;
                let b = (*y1).max(*y2) - oy;
                let pen = CreatePen(PS_SOLID, stroke_w, *color);
                let old_pen = SelectObject(hdc, pen);
                let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
                Ellipse(hdc, l, t, r, b);
                SelectObject(hdc, old_brush);
                SelectObject(hdc, old_pen);
                DeleteObject(pen);
            }
            Annotation::Arrow {
                color,
                x1,
                y1,
                x2,
                y2,
            } => {
                let sx = *x1 - ox;
                let sy = *y1 - oy;
                let ex = *x2 - ox;
                let ey = *y2 - oy;
                let dx = (ex - sx) as f64;
                let dy = (ey - sy) as f64;
                let len = (dx * dx + dy * dy).sqrt();
                if len < 2.0 {
                    return;
                }

                let pen = CreatePen(PS_SOLID, stroke_w, *color);
                let old_pen = SelectObject(hdc, pen);
                MoveToEx(hdc, sx, sy, ptr::null_mut());
                LineTo(hdc, ex, ey);
                SelectObject(hdc, old_pen);
                DeleteObject(pen);

                let head_len = (15.0 * scale as f64).min(len * 0.45 + 6.0 * scale as f64);
                let angle = dy.atan2(dx);
                let wing = 0.48_f64;
                let p1 = POINT { x: ex, y: ey };
                let p2 = POINT {
                    x: (ex as f64 - head_len * (angle - wing).cos()).round() as i32,
                    y: (ey as f64 - head_len * (angle - wing).sin()).round() as i32,
                };
                let p3 = POINT {
                    x: (ex as f64 - head_len * (angle + wing).cos()).round() as i32,
                    y: (ey as f64 - head_len * (angle + wing).sin()).round() as i32,
                };
                let pts = [p1, p2, p3];
                let brush = CreateSolidBrush(*color);
                let tri_pen = CreatePen(PS_SOLID, 1, *color);
                let old_p = SelectObject(hdc, tri_pen);
                let old_b = SelectObject(hdc, brush);
                Polygon(hdc, pts.as_ptr(), 3);
                SelectObject(hdc, old_b);
                SelectObject(hdc, old_p);
                DeleteObject(brush);
                DeleteObject(tri_pen);
            }
            Annotation::Text { color, x, y, text } => {
                if text.is_empty() {
                    return;
                }
                let text_w: Vec<u16> = text.encode_utf16().collect();
                let old_font = if !text_font.is_null() {
                    SelectObject(hdc, text_font)
                } else {
                    ptr::null_mut()
                };
                SetBkMode(hdc, TRANSPARENT as i32);
                let tx = *x - ox;
                let ty = *y - oy;
                // 轻微暗色阴影，确保任意亮/暗背景上都清晰可读
                let sh = dp(1, scale);
                SetTextColor(hdc, 0x0018_1818);
                TextOutW(hdc, tx + sh, ty + sh, text_w.as_ptr(), text_w.len() as i32);
                SetTextColor(hdc, *color);
                TextOutW(hdc, tx, ty, text_w.as_ptr(), text_w.len() as i32);
                if !old_font.is_null() {
                    SelectObject(hdc, old_font);
                }
            }
        }
    }
}

#[inline]
fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 1e-6 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - bx + r;
    let qy = py.abs() - by + r;
    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    out + inside - r
}

#[derive(Clone, Copy)]
enum IconKind {
    Rect,
    Ellipse,
    Pen,
    Arrow,
    Text,
    Undo,
    Cancel,
    Confirm,
}

/// 用 SDF 亚像素抗锯齿预渲染圆角按钮 + 矢量图标位图
fn render_aa_icon_btn_bmp(
    ref_dc: HDC,
    size: i32,
    btn_bgr: u32,
    icon_bgr: u32,
    kind: IconKind,
    scale: f32,
) -> (HDC, HBITMAP) {
    let sz = size.max(12);
    let s = sz as f32;

    let bar_r = 32.0_f32;
    let bar_g = 34.0_f32;
    let bar_b = 38.0_f32;

    let bt_r = (btn_bgr & 0xFF) as f32;
    let bt_g = ((btn_bgr >> 8) & 0xFF) as f32;
    let bt_b = ((btn_bgr >> 16) & 0xFF) as f32;

    let ic_r = (icon_bgr & 0xFF) as f32;
    let ic_g = ((icon_bgr >> 8) & 0xFF) as f32;
    let ic_b = ((icon_bgr >> 16) & 0xFF) as f32;

    let cx = (s - 1.0) * 0.5;
    let cy = (s - 1.0) * 0.5;
    let half_btn = s * 0.5 - 0.5;
    let corner_r = (6.0 * scale).min(half_btn * 0.45);
    let stroke = (2.0 * scale).max(1.5);
    let half_st = stroke * 0.5;

    let mut bgra = vec![0u8; (sz * sz * 4) as usize];

    for y in 0..sz {
        for x in 0..sz {
            let px = x as f32;
            let py = y as f32;

            // 1. 抗锯齿圆角按钮底色
            let d_btn = sd_rounded_box(px - cx, py - cy, half_btn, half_btn, corner_r);
            let cov_btn = (0.5 - d_btn).clamp(0.0, 1.0);
            let mut r = bar_r * (1.0 - cov_btn) + bt_r * cov_btn;
            let mut g = bar_g * (1.0 - cov_btn) + bt_g * cov_btn;
            let mut b = bar_b * (1.0 - cov_btn) + bt_b * cov_btn;

            // 2. 矢量图标距离场（像素坐标）
            let d_icon = match kind {
                IconKind::Rect => {
                    let d = sd_rounded_box(
                        px - cx,
                        py - cy,
                        s * 0.27,
                        s * 0.20,
                        (2.0 * scale).max(1.5),
                    );
                    d.abs() - half_st
                }
                IconKind::Ellipse => {
                    let rx = s * 0.28;
                    let ry = s * 0.21;
                    let nx = (px - cx) / rx;
                    let ny = (py - cy) / ry;
                    let len = (nx * nx + ny * ny).sqrt();
                    let grad = ((nx / rx).powi(2) + (ny / ry).powi(2)).sqrt().max(1e-4);
                    let d = (len - 1.0).abs() / grad;
                    d - half_st
                }
                IconKind::Pen => {
                    // 斜向画笔主体 + 笔尖 + 底部书写线
                    let d_body =
                        sd_segment(px, py, s * 0.34, s * 0.66, s * 0.72, s * 0.28) - half_st * 1.35;
                    let d_tip =
                        sd_segment(px, py, s * 0.24, s * 0.76, s * 0.34, s * 0.66) - half_st * 0.8;
                    let d_line =
                        sd_segment(px, py, s * 0.48, s * 0.76, s * 0.76, s * 0.76) - half_st * 0.85;
                    d_body.min(d_tip).min(d_line)
                }
                IconKind::Arrow => {
                    let tip_x = s * 0.72;
                    let tip_y = s * 0.28;
                    let d_shaft = sd_segment(px, py, s * 0.28, s * 0.72, tip_x, tip_y) - half_st;
                    let d_w1 = sd_segment(px, py, tip_x, tip_y, s * 0.47, tip_y) - half_st;
                    let d_w2 = sd_segment(px, py, tip_x, tip_y, tip_x, s * 0.53) - half_st;
                    d_shaft.min(d_w1).min(d_w2)
                }
                IconKind::Text => {
                    // 经典无衬线大 T 图标
                    let d_bar = sd_segment(px, py, s * 0.27, s * 0.30, s * 0.73, s * 0.30)
                        - half_st * 1.1;
                    let d_stem = sd_segment(px, py, s * 0.50, s * 0.30, s * 0.50, s * 0.74)
                        - half_st * 1.1;
                    d_bar.min(d_stem)
                }
                IconKind::Undo => {
                    // 经典回退弯曲箭头 ↶
                    let ax = s * 0.28;
                    let ay = s * 0.40;
                    let arc_cx = s * 0.56;
                    let arc_cy = s * 0.55;
                    let arc_r = s * 0.15;

                    let d_top = sd_segment(px, py, ax, ay, arc_cx, ay) - half_st;
                    let d_bot = sd_segment(px, py, s * 0.42, s * 0.70, arc_cx, s * 0.70) - half_st;
                    let d_arc = if px >= arc_cx {
                        let dist = ((px - arc_cx).powi(2) + (py - arc_cy).powi(2)).sqrt();
                        (dist - arc_r).abs() - half_st
                    } else {
                        1e6
                    };
                    let d_w1 = sd_segment(px, py, ax, ay, s * 0.41, s * 0.27) - half_st;
                    let d_w2 = sd_segment(px, py, ax, ay, s * 0.41, s * 0.53) - half_st;
                    d_top.min(d_bot).min(d_arc).min(d_w1).min(d_w2)
                }
                IconKind::Cancel => {
                    let d1 = sd_segment(px, py, s * 0.31, s * 0.31, s * 0.69, s * 0.69) - half_st;
                    let d2 = sd_segment(px, py, s * 0.69, s * 0.31, s * 0.31, s * 0.69) - half_st;
                    d1.min(d2)
                }
                IconKind::Confirm => {
                    let d1 = sd_segment(px, py, s * 0.25, s * 0.53, s * 0.43, s * 0.71)
                        - half_st * 1.15;
                    let d2 = sd_segment(px, py, s * 0.43, s * 0.71, s * 0.76, s * 0.32)
                        - half_st * 1.15;
                    d1.min(d2)
                }
            };

            let cov_ic = (0.5 - d_icon).clamp(0.0, 1.0) * cov_btn;
            r = r * (1.0 - cov_ic) + ic_r * cov_ic;
            g = g * (1.0 - cov_ic) + ic_g * cov_ic;
            b = b * (1.0 - cov_ic) + ic_b * cov_ic;

            let idx = ((y * sz + x) * 4) as usize;
            bgra[idx] = b.round().clamp(0.0, 255.0) as u8;
            bgra[idx + 1] = g.round().clamp(0.0, 255.0) as u8;
            bgra[idx + 2] = r.round().clamp(0.0, 255.0) as u8;
            bgra[idx + 3] = 255;
        }
    }

    unsafe {
        let dc = CreateCompatibleDC(ref_dc);
        let bmp = CreateCompatibleBitmap(ref_dc, sz, sz);
        SelectObject(dc, bmp);
        let bmi = make_bmi(sz, sz);
        SetDIBits(
            dc,
            bmp,
            0,
            sz as u32,
            bgra.as_ptr() as *const _,
            &bmi,
            DIB_RGB_COLORS,
        );
        (dc, bmp)
    }
}

/// 生成平滑抗锯齿（SDF）的圆形色块位图，消除 GDI Ellipse 锯齿颗粒感
fn render_aa_swatch_bmp(
    ref_dc: HDC,
    size: i32,
    color_bgr: u32,
    selected: bool,
    scale: f32,
) -> (HDC, HBITMAP) {
    let sz = size.max(8);
    let bg_r = 32.0_f32;
    let bg_g = 34.0_f32;
    let bg_b = 38.0_f32;

    let fg_r = (color_bgr & 0xFF) as f32;
    let fg_g = ((color_bgr >> 8) & 0xFF) as f32;
    let fg_b = ((color_bgr >> 16) & 0xFF) as f32;

    let cx = (sz as f32 - 1.0) * 0.5;
    let cy = (sz as f32 - 1.0) * 0.5;
    let r_outer = sz as f32 * 0.5 - 0.8;
    let ring_w = (2.0 * scale).max(1.5);

    let mut bgra = vec![0u8; (sz * sz * 4) as usize];

    for y in 0..sz {
        for x in 0..sz {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let d = (dx * dx + dy * dy).sqrt();

            let (mut r, mut g, mut b) = (bg_r, bg_g, bg_b);

            if selected {
                let cov_ring = (r_outer + 0.5 - d).clamp(0.0, 1.0);
                r = r * (1.0 - cov_ring) + 255.0 * cov_ring;
                g = g * (1.0 - cov_ring) + 255.0 * cov_ring;
                b = b * (1.0 - cov_ring) + 255.0 * cov_ring;

                let r_inner = (r_outer - ring_w).max(1.0);
                let cov_fill = (r_inner + 0.5 - d).clamp(0.0, 1.0);
                r = r * (1.0 - cov_fill) + fg_r * cov_fill;
                g = g * (1.0 - cov_fill) + fg_g * cov_fill;
                b = b * (1.0 - cov_fill) + fg_b * cov_fill;
            } else {
                let r_rim = (r_outer - 0.5 * scale).max(2.0);
                let cov_rim = (r_rim + 0.5 - d).clamp(0.0, 1.0);
                r = r * (1.0 - cov_rim) + 100.0 * cov_rim;
                g = g * (1.0 - cov_rim) + 100.0 * cov_rim;
                b = b * (1.0 - cov_rim) + 105.0 * cov_rim;

                let r_fill = (r_rim - (1.0 * scale).max(1.0)).max(1.0);
                let cov_fill = (r_fill + 0.5 - d).clamp(0.0, 1.0);
                r = r * (1.0 - cov_fill) + fg_r * cov_fill;
                g = g * (1.0 - cov_fill) + fg_g * cov_fill;
                b = b * (1.0 - cov_fill) + fg_b * cov_fill;
            }

            let idx = ((y * sz + x) * 4) as usize;
            bgra[idx] = b.round().clamp(0.0, 255.0) as u8;
            bgra[idx + 1] = g.round().clamp(0.0, 255.0) as u8;
            bgra[idx + 2] = r.round().clamp(0.0, 255.0) as u8;
            bgra[idx + 3] = 255;
        }
    }

    unsafe {
        let dc = CreateCompatibleDC(ref_dc);
        let bmp = CreateCompatibleBitmap(ref_dc, sz, sz);
        SelectObject(dc, bmp);
        let bmi = make_bmi(sz, sz);
        SetDIBits(
            dc,
            bmp,
            0,
            sz as u32,
            bgra.as_ptr() as *const _,
            &bmi,
            DIB_RGB_COLORS,
        );
        (dc, bmp)
    }
}

/// 缓存常用 GDI 绘图对象与抗锯齿图标位图，避免每次重绘反复创建/销毁
struct GdiTheme {
    ui_font: HFONT,
    text_font: HFONT,
    sel_border_pen: HPEN,
    bar_bg_brush: HBRUSH,
    bar_border_pen: HPEN,
    divider_pen: HPEN,
    tip_bg_brush: HBRUSH,
    btn_size: i32,
    swatch_size: i32,
    tool_idle: [(HDC, HBITMAP); 5],
    tool_active: [(HDC, HBITMAP); 5],
    swatch_idle: [(HDC, HBITMAP); 4],
    swatch_sel: [(HDC, HBITMAP); 4],
    undo_disabled: (HDC, HBITMAP),
    undo_enabled: (HDC, HBITMAP),
    cancel_btn: (HDC, HBITMAP),
    confirm_btn: (HDC, HBITMAP),
}

impl GdiTheme {
    unsafe fn new(ref_dc: HDC, scale: f32) -> Self {
        let font_name = to_wide("Microsoft YaHei UI");
        let font_height = -dp(15, scale);
        let ui_font = unsafe {
            CreateFontW(
                font_height,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                0,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_DONTCARE) as u32,
                font_name.as_ptr(),
            )
        };
        let text_font = unsafe {
            CreateFontW(
                -dp(20, scale),
                0,
                0,
                0,
                FW_BOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                0,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_DONTCARE) as u32,
                font_name.as_ptr(),
            )
        };
        let btn_size = dp(30, scale);
        let swatch_size = dp(20, scale);

        const BTN_IDLE: u32 = 0x003B_3632;
        const BTN_ACTIVE: u32 = 0x00E0_7A1E;
        const BTN_CONFIRM: u32 = 0x0059_B028;
        const ICON_WHITE: u32 = 0x00FF_FFFF;
        const ICON_DIM: u32 = 0x0078_7470;
        const ICON_CANCEL: u32 = 0x0096_96FF;

        unsafe {
            Self {
                ui_font,
                text_font,
                sel_border_pen: CreatePen(PS_SOLID, dp(2, scale), 0x00FF_901E),
                bar_bg_brush: CreateSolidBrush(0x0026_2220),
                bar_border_pen: CreatePen(PS_SOLID, dp(1, scale), 0x0052_4C48),
                divider_pen: CreatePen(PS_SOLID, dp(1, scale), 0x0048_4340),
                tip_bg_brush: CreateSolidBrush(0x0022_2222),
                btn_size,
                swatch_size,
                tool_idle: [
                    render_aa_icon_btn_bmp(ref_dc, btn_size, BTN_IDLE, ICON_WHITE, IconKind::Rect, scale),
                    render_aa_icon_btn_bmp(ref_dc, btn_size, BTN_IDLE, ICON_WHITE, IconKind::Ellipse, scale),
                    render_aa_icon_btn_bmp(ref_dc, btn_size, BTN_IDLE, ICON_WHITE, IconKind::Pen, scale),
                    render_aa_icon_btn_bmp(ref_dc, btn_size, BTN_IDLE, ICON_WHITE, IconKind::Arrow, scale),
                    render_aa_icon_btn_bmp(ref_dc, btn_size, BTN_IDLE, ICON_WHITE, IconKind::Text, scale),
                ],
                tool_active: [
                    render_aa_icon_btn_bmp(ref_dc, btn_size, BTN_ACTIVE, ICON_WHITE, IconKind::Rect, scale),
                    render_aa_icon_btn_bmp(ref_dc, btn_size, BTN_ACTIVE, ICON_WHITE, IconKind::Ellipse, scale),
                    render_aa_icon_btn_bmp(ref_dc, btn_size, BTN_ACTIVE, ICON_WHITE, IconKind::Pen, scale),
                    render_aa_icon_btn_bmp(ref_dc, btn_size, BTN_ACTIVE, ICON_WHITE, IconKind::Arrow, scale),
                    render_aa_icon_btn_bmp(ref_dc, btn_size, BTN_ACTIVE, ICON_WHITE, IconKind::Text, scale),
                ],
                swatch_idle: [
                    render_aa_swatch_bmp(ref_dc, swatch_size, PALETTE[0], false, scale),
                    render_aa_swatch_bmp(ref_dc, swatch_size, PALETTE[1], false, scale),
                    render_aa_swatch_bmp(ref_dc, swatch_size, PALETTE[2], false, scale),
                    render_aa_swatch_bmp(ref_dc, swatch_size, PALETTE[3], false, scale),
                ],
                swatch_sel: [
                    render_aa_swatch_bmp(ref_dc, swatch_size, PALETTE[0], true, scale),
                    render_aa_swatch_bmp(ref_dc, swatch_size, PALETTE[1], true, scale),
                    render_aa_swatch_bmp(ref_dc, swatch_size, PALETTE[2], true, scale),
                    render_aa_swatch_bmp(ref_dc, swatch_size, PALETTE[3], true, scale),
                ],
                undo_disabled: render_aa_icon_btn_bmp(
                    ref_dc,
                    btn_size,
                    BTN_IDLE,
                    ICON_DIM,
                    IconKind::Undo,
                    scale,
                ),
                undo_enabled: render_aa_icon_btn_bmp(
                    ref_dc,
                    btn_size,
                    BTN_IDLE,
                    ICON_WHITE,
                    IconKind::Undo,
                    scale,
                ),
                cancel_btn: render_aa_icon_btn_bmp(
                    ref_dc,
                    btn_size,
                    BTN_IDLE,
                    ICON_CANCEL,
                    IconKind::Cancel,
                    scale,
                ),
                confirm_btn: render_aa_icon_btn_bmp(
                    ref_dc,
                    btn_size,
                    BTN_CONFIRM,
                    ICON_WHITE,
                    IconKind::Confirm,
                    scale,
                ),
            }
        }
    }
}

impl Drop for GdiTheme {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.ui_font);
            DeleteObject(self.text_font);
            DeleteObject(self.sel_border_pen);
            DeleteObject(self.bar_bg_brush);
            DeleteObject(self.bar_border_pen);
            DeleteObject(self.divider_pen);
            DeleteObject(self.tip_bg_brush);
            let pairs = self
                .tool_idle
                .into_iter()
                .chain(self.tool_active)
                .chain(self.swatch_idle)
                .chain(self.swatch_sel)
                .chain([
                    self.undo_disabled,
                    self.undo_enabled,
                    self.cancel_btn,
                    self.confirm_btn,
                ]);
            for (dc, bmp) in pairs {
                DeleteDC(dc);
                DeleteObject(bmp);
            }
        }
    }
}

struct OverlayState {
    width: i32,
    height: i32,
    dpi_scale: f32,
    orig_dc: HDC,
    orig_bmp: HBITMAP,
    dim_dc: HDC,
    dim_bmp: HBITMAP,
    back_dc: HDC,
    back_bmp: HBITMAP,
    theme: GdiTheme,

    phase: Phase,
    dragging: bool,
    start_x: i32,
    start_y: i32,
    curr_x: i32,
    curr_y: i32,
    sel_rect: Option<(i32, i32, i32, i32)>,

    tool: DrawTool,
    color: u32,
    annotations: Vec<Annotation>,
    active_annotation: Option<Annotation>,
    text_edit: HWND,
    text_pos: (i32, i32),

    final_image: Option<CapturedImage>,
    running: bool,
}

impl OverlayState {
    fn commit_text_edit(&mut self, parent_hwnd: HWND) {
        if self.text_edit.is_null() {
            return;
        }
        unsafe {
            let len = GetWindowTextLengthW(self.text_edit);
            if len > 0 {
                let mut buf = vec![0u16; (len + 1) as usize];
                let got = GetWindowTextW(self.text_edit, buf.as_mut_ptr(), buf.len() as i32);
                if got > 0 {
                    let text = String::from_utf16_lossy(&buf[..got as usize]);
                    if !text.trim().is_empty() {
                        self.annotations.push(Annotation::Text {
                            color: self.color,
                            x: self.text_pos.0,
                            y: self.text_pos.1,
                            text,
                        });
                    }
                }
            }
            DestroyWindow(self.text_edit);
            self.text_edit = ptr::null_mut();
            SetFocus(parent_hwnd);
            InvalidateRect(parent_hwnd, ptr::null(), 0);
        }
    }

    fn cancel_text_edit(&mut self, parent_hwnd: HWND) {
        if self.text_edit.is_null() {
            return;
        }
        unsafe {
            DestroyWindow(self.text_edit);
            self.text_edit = ptr::null_mut();
            SetFocus(parent_hwnd);
            InvalidateRect(parent_hwnd, ptr::null(), 0);
        }
    }

    fn open_text_edit(&mut self, parent_hwnd: HWND, x: i32, y: i32) {
        self.commit_text_edit(parent_hwnd);
        let Some((l, t, r, b)) = self.sel_rect else {
            return;
        };
        let s = self.dpi_scale;
        let box_h = dp(30, s);
        let max_w = (r - l - dp(8, s)).max(dp(60, s));
        let box_w = dp(220, s).min(max_w);
        let ex = x.clamp(l + dp(2, s), (r - box_w - dp(2, s)).max(l + dp(2, s)));
        let ey = y.clamp(t + dp(2, s), (b - box_h - dp(2, s)).max(t + dp(2, s)));

        let edit_class = to_wide("EDIT");
        let empty = to_wide("");
        let hinstance = unsafe { GetModuleHandleW(ptr::null()) };
        let edit_hwnd = unsafe {
            CreateWindowExW(
                0,
                edit_class.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL,
                ex,
                ey,
                box_w,
                box_h,
                parent_hwnd,
                ptr::null_mut(),
                hinstance,
                ptr::null(),
            )
        };
        if !edit_hwnd.is_null() {
            unsafe {
                SendMessageW(edit_hwnd, WM_SETFONT, self.theme.text_font as usize, 1);
                SetFocus(edit_hwnd);
            }
            self.text_edit = edit_hwnd;
            self.text_pos = (ex + dp(2, s), ey + dp(2, s));
        }
    }
    fn current_selection(&self) -> Option<(i32, i32, i32, i32)> {
        match self.phase {
            Phase::Selecting => {
                if !self.dragging {
                    return None;
                }
                let l = self.start_x.min(self.curr_x).clamp(0, self.width);
                let t = self.start_y.min(self.curr_y).clamp(0, self.height);
                let r = self.start_x.max(self.curr_x).clamp(0, self.width);
                let b = self.start_y.max(self.curr_y).clamp(0, self.height);
                if r > l && b > t {
                    Some((l, t, r, b))
                } else {
                    None
                }
            }
            Phase::Annotating => self.sel_rect,
        }
    }

    fn toolbar_layout(&self) -> Option<(RECT, Vec<ToolbarButton>)> {
        if self.phase != Phase::Annotating {
            return None;
        }
        let (l, t, _r, b) = self.sel_rect?;
        let s = self.dpi_scale;

        let btn_sz = self.theme.btn_size;
        let color_sz = self.theme.swatch_size;
        let pad_y = dp(5, s);
        let bar_h = btn_sz + pad_y * 2;
        let pad_x = dp(8, s);
        let gap = dp(6, s);
        let sep = dp(14, s);
        let margin = dp(8, s);
        let edge = dp(4, s);

        let total_w = pad_x * 2
            + btn_sz * 5
            + gap * 4
            + sep
            + color_sz * 4
            + gap * 3
            + sep
            + btn_sz * 3
            + gap * 2;

        let bar_x = l.clamp(edge, (self.width - total_w - edge).max(edge));
        let bar_y = if b + margin + bar_h <= self.height - edge {
            b + margin
        } else if t - margin - bar_h >= edge {
            t - margin - bar_h
        } else {
            (b - bar_h - margin).max(edge)
        };

        let bar_rect = RECT {
            left: bar_x,
            top: bar_y,
            right: bar_x + total_w,
            bottom: bar_y + bar_h,
        };

        let mut buttons = Vec::with_capacity(12);
        let mut x = bar_x + pad_x;
        let btn_top = bar_y + pad_y;
        let btn_bottom = btn_top + btn_sz;

        for tool in [
            DrawTool::Rect,
            DrawTool::Ellipse,
            DrawTool::Pen,
            DrawTool::Arrow,
            DrawTool::Text,
        ] {
            buttons.push(ToolbarButton {
                rect: RECT {
                    left: x,
                    top: btn_top,
                    right: x + btn_sz,
                    bottom: btn_bottom,
                },
                action: ToolbarAction::Tool(tool),
            });
            x += btn_sz + gap;
        }

        x += sep - gap;
        let color_top = bar_y + (bar_h - color_sz) / 2;
        let color_bottom = color_top + color_sz;
        for col in PALETTE {
            buttons.push(ToolbarButton {
                rect: RECT {
                    left: x,
                    top: color_top,
                    right: x + color_sz,
                    bottom: color_bottom,
                },
                action: ToolbarAction::Color(col),
            });
            x += color_sz + gap;
        }

        x += sep - gap;
        for action in [
            ToolbarAction::Undo,
            ToolbarAction::Cancel,
            ToolbarAction::Confirm,
        ] {
            buttons.push(ToolbarButton {
                rect: RECT {
                    left: x,
                    top: btn_top,
                    right: x + btn_sz,
                    bottom: btn_bottom,
                },
                action,
            });
            x += btn_sz + gap;
        }

        Some((bar_rect, buttons))
    }

    fn render_final_image(&self) -> Option<CapturedImage> {
        let (l, t, r, b) = self.sel_rect?;
        let w = r - l;
        let h = b - t;
        if w <= 0 || h <= 0 {
            return None;
        }

        unsafe {
            let screen_dc = GetDC(ptr::null_mut());
            if screen_dc.is_null() {
                return None;
            }
            let out_dc = CreateCompatibleDC(screen_dc);
            let out_bmp = CreateCompatibleBitmap(screen_dc, w, h);
            let old_obj = SelectObject(out_dc, out_bmp);

            BitBlt(out_dc, 0, 0, w, h, self.orig_dc, l, t, SRCCOPY);
            for ann in &self.annotations {
                draw_annotation(out_dc, ann, l, t, self.dpi_scale, self.theme.text_font);
            }

            let mut bmi = make_bmi(w, h);
            let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
            let scanlines = GetDIBits(
                out_dc,
                out_bmp,
                0,
                h as u32,
                bgra.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            );

            SelectObject(out_dc, old_obj);
            DeleteObject(out_bmp);
            DeleteDC(out_dc);
            ReleaseDC(ptr::null_mut(), screen_dc);

            if scanlines == 0 {
                return None;
            }

            for px in bgra.chunks_exact_mut(4) {
                px.swap(0, 2);
                px[3] = 255;
            }

            Some(CapturedImage {
                width: w as u32,
                height: h as u32,
                rgba: bgra,
            })
        }
    }
}

impl Drop for OverlayState {
    fn drop(&mut self) {
        unsafe {
            if !self.orig_dc.is_null() {
                DeleteDC(self.orig_dc);
            }
            if !self.orig_bmp.is_null() {
                DeleteObject(self.orig_bmp);
            }
            if !self.dim_dc.is_null() {
                DeleteDC(self.dim_dc);
            }
            if !self.dim_bmp.is_null() {
                DeleteObject(self.dim_bmp);
            }
            if !self.back_dc.is_null() {
                DeleteDC(self.back_dc);
            }
            if !self.back_bmp.is_null() {
                DeleteObject(self.back_bmp);
            }
        }
    }
}

fn draw_toolbar(hdc: HDC, state: &OverlayState) {
    let Some((bar_rect, buttons)) = state.toolbar_layout() else {
        return;
    };
    let theme = &state.theme;
    let r_bar = dp(8, state.dpi_scale);

    unsafe {
        let old_b = SelectObject(hdc, theme.bar_bg_brush);
        let old_p = SelectObject(hdc, theme.bar_border_pen);
        RoundRect(
            hdc,
            bar_rect.left,
            bar_rect.top,
            bar_rect.right,
            bar_rect.bottom,
            r_bar,
            r_bar,
        );
        SelectObject(hdc, old_b);
        SelectObject(hdc, old_p);

        // 分组分隔竖线（工具 | 颜色 | 操作）
        if buttons.len() >= 10 {
            let div_pad = dp(9, state.dpi_scale);
            let old_p = SelectObject(hdc, theme.divider_pen);
            let x1 = (buttons[4].rect.right + buttons[5].rect.left) / 2;
            MoveToEx(hdc, x1, bar_rect.top + div_pad, ptr::null_mut());
            LineTo(hdc, x1, bar_rect.bottom - div_pad);
            let x2 = (buttons[8].rect.right + buttons[9].rect.left) / 2;
            MoveToEx(hdc, x2, bar_rect.top + div_pad, ptr::null_mut());
            LineTo(hdc, x2, bar_rect.bottom - div_pad);
            SelectObject(hdc, old_p);
        }

        for btn in &buttons {
            let (src_dc, sz) = match btn.action {
                ToolbarAction::Tool(t) => {
                    let idx = match t {
                        DrawTool::Rect => 0,
                        DrawTool::Ellipse => 1,
                        DrawTool::Pen => 2,
                        DrawTool::Arrow => 3,
                        DrawTool::Text => 4,
                    };
                    let pair = if state.tool == t {
                        theme.tool_active[idx]
                    } else {
                        theme.tool_idle[idx]
                    };
                    (pair.0, theme.btn_size)
                }
                ToolbarAction::Color(col) => {
                    let idx = PALETTE.iter().position(|&c| c == col).unwrap_or(0);
                    let pair = if state.color == col {
                        theme.swatch_sel[idx]
                    } else {
                        theme.swatch_idle[idx]
                    };
                    (pair.0, theme.swatch_size)
                }
                ToolbarAction::Undo => {
                    let pair = if state.annotations.is_empty() {
                        theme.undo_disabled
                    } else {
                        theme.undo_enabled
                    };
                    (pair.0, theme.btn_size)
                }
                ToolbarAction::Cancel => (theme.cancel_btn.0, theme.btn_size),
                ToolbarAction::Confirm => (theme.confirm_btn.0, theme.btn_size),
            };
            BitBlt(
                hdc,
                btn.rect.left,
                btn.rect.top,
                sz,
                sz,
                src_dc,
                0,
                0,
                SRCCOPY,
            );
        }
    }
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState };

    if !state_ptr.is_null() {
        let state = unsafe { &mut *state_ptr };
        match msg {
            WM_ERASEBKGND => return 1,
            WM_CTLCOLOREDIT => unsafe {
                let edit_hdc = w_param as HDC;
                SetTextColor(edit_hdc, state.color);
                SetBkColor(edit_hdc, 0x0026_2220);
                return state.theme.bar_bg_brush as LRESULT;
            },
            WM_SETCURSOR => unsafe {
                let cursor_id = match state.phase {
                    Phase::Selecting => IDC_CROSS,
                    Phase::Annotating => {
                        let mut pt: POINT = std::mem::zeroed();
                        GetCursorPos(&mut pt);
                        ScreenToClient(hwnd, &mut pt);
                        let over_btn = state
                            .toolbar_layout()
                            .map(|(_bar, buttons)| {
                                buttons.iter().any(|b| pt_in_rect(pt.x, pt.y, &b.rect))
                            })
                            .unwrap_or(false);
                        if over_btn {
                            IDC_HAND
                        } else if state.tool == DrawTool::Text
                            && state.sel_rect.map_or(false, |(l, t, r, b)| {
                                pt_in_rect(
                                    pt.x,
                                    pt.y,
                                    &RECT {
                                        left: l,
                                        top: t,
                                        right: r,
                                        bottom: b,
                                    },
                                )
                            })
                        {
                            IDC_IBEAM
                        } else {
                            IDC_ARROW
                        }
                    }
                };
                SetCursor(LoadCursorW(ptr::null_mut(), cursor_id));
                return 1;
            },
            WM_LBUTTONDOWN => {
                let x = loword_i32(l_param);
                let y = hiword_i32(l_param);

                match state.phase {
                    Phase::Selecting => {
                        state.dragging = true;
                        state.start_x = x;
                        state.start_y = y;
                        state.curr_x = x;
                        state.curr_y = y;
                        unsafe {
                            SetCapture(hwnd);
                            InvalidateRect(hwnd, ptr::null(), 0);
                        }
                    }
                    Phase::Annotating => {
                        if let Some((_bar, buttons)) = state.toolbar_layout() {
                            for btn in buttons {
                                if pt_in_rect(x, y, &btn.rect) {
                                    match btn.action {
                                        ToolbarAction::Tool(t) => {
                                            state.commit_text_edit(hwnd);
                                            state.tool = t;
                                            unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
                                        }
                                        ToolbarAction::Color(c) => {
                                            state.color = c;
                                            if !state.text_edit.is_null() {
                                                unsafe {
                                                    InvalidateRect(state.text_edit, ptr::null(), 1);
                                                    SetFocus(state.text_edit);
                                                }
                                            }
                                            unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
                                        }
                                        ToolbarAction::Undo => {
                                            state.cancel_text_edit(hwnd);
                                            state.annotations.pop();
                                            unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
                                        }
                                        ToolbarAction::Confirm => {
                                            state.commit_text_edit(hwnd);
                                            state.final_image = state.render_final_image();
                                            unsafe { DestroyWindow(hwnd) };
                                        }
                                        ToolbarAction::Cancel => {
                                            state.cancel_text_edit(hwnd);
                                            state.final_image = None;
                                            unsafe { DestroyWindow(hwnd) };
                                        }
                                    }
                                    return 0;
                                }
                            }
                        }

                        if !state.text_edit.is_null() {
                            state.commit_text_edit(hwnd);
                        }

                        if let Some((l, t, r, b)) = state.sel_rect {
                            let sel_r = RECT {
                                left: l,
                                top: t,
                                right: r,
                                bottom: b,
                            };
                            if pt_in_rect(x, y, &sel_r) {
                                if state.tool == DrawTool::Text {
                                    state.open_text_edit(hwnd, x, y);
                                    return 0;
                                }
                                state.dragging = true;
                                state.active_annotation = Some(match state.tool {
                                    DrawTool::Pen => Annotation::Pen {
                                        color: state.color,
                                        points: vec![POINT { x, y }],
                                    },
                                    DrawTool::Rect => Annotation::Rect {
                                        color: state.color,
                                        x1: x,
                                        y1: y,
                                        x2: x,
                                        y2: y,
                                    },
                                    DrawTool::Ellipse => Annotation::Ellipse {
                                        color: state.color,
                                        x1: x,
                                        y1: y,
                                        x2: x,
                                        y2: y,
                                    },
                                    DrawTool::Arrow => Annotation::Arrow {
                                        color: state.color,
                                        x1: x,
                                        y1: y,
                                        x2: x,
                                        y2: y,
                                    },
                                    DrawTool::Text => unreachable!(),
                                });
                                unsafe {
                                    SetCapture(hwnd);
                                    InvalidateRect(hwnd, ptr::null(), 0);
                                }
                            }
                        }
                    }
                }
                return 0;
            }
            WM_MOUSEMOVE => {
                if state.dragging {
                    let x = loword_i32(l_param);
                    let y = hiword_i32(l_param);
                    match state.phase {
                        Phase::Selecting => {
                            state.curr_x = x;
                            state.curr_y = y;
                        }
                        Phase::Annotating => {
                            if let Some(ann) = state.active_annotation.as_mut() {
                                match ann {
                                    Annotation::Pen { points, .. } => {
                                        if points
                                            .last()
                                            .map_or(true, |p| p.x != x || p.y != y)
                                        {
                                            points.push(POINT { x, y });
                                        }
                                    }
                                    Annotation::Rect { x2, y2, .. }
                                    | Annotation::Ellipse { x2, y2, .. }
                                    | Annotation::Arrow { x2, y2, .. } => {
                                        *x2 = x;
                                        *y2 = y;
                                    }
                                    Annotation::Text { .. } => {}
                                }
                            }
                        }
                    }
                    unsafe {
                        InvalidateRect(hwnd, ptr::null(), 0);
                    }
                }
                return 0;
            }
            WM_LBUTTONUP => {
                if state.dragging {
                    let x = loword_i32(l_param);
                    let y = hiword_i32(l_param);
                    state.dragging = false;
                    unsafe {
                        ReleaseCapture();
                    }

                    match state.phase {
                        Phase::Selecting => {
                            state.curr_x = x;
                            state.curr_y = y;
                            let l = state.start_x.min(state.curr_x).clamp(0, state.width);
                            let t = state.start_y.min(state.curr_y).clamp(0, state.height);
                            let r = state.start_x.max(state.curr_x).clamp(0, state.width);
                            let b = state.start_y.max(state.curr_y).clamp(0, state.height);
                            if r - l >= 8 && b - t >= 8 {
                                state.sel_rect = Some((l, t, r, b));
                                state.phase = Phase::Annotating;
                                unsafe {
                                    SetCursor(LoadCursorW(ptr::null_mut(), IDC_ARROW));
                                }
                            }
                            unsafe {
                                InvalidateRect(hwnd, ptr::null(), 0);
                            }
                        }
                        Phase::Annotating => {
                            if let Some(ann) = state.active_annotation.take() {
                                let valid = match &ann {
                                    Annotation::Pen { points, .. } => points.len() >= 2,
                                    Annotation::Rect { x1, y1, x2, y2, .. }
                                    | Annotation::Ellipse { x1, y1, x2, y2, .. }
                                    | Annotation::Arrow { x1, y1, x2, y2, .. } => {
                                        (x2 - x1).abs() >= 3 || (y2 - y1).abs() >= 3
                                    }
                                    Annotation::Text { text, .. } => !text.is_empty(),
                                };
                                if valid {
                                    state.annotations.push(ann);
                                }
                            }
                            unsafe {
                                InvalidateRect(hwnd, ptr::null(), 0);
                            }
                        }
                    }
                }
                return 0;
            }
            WM_RBUTTONDOWN => {
                state.final_image = None;
                unsafe {
                    ReleaseCapture();
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            WM_KEYDOWN => {
                let vk = w_param as u16;
                if vk == VK_ESCAPE {
                    state.final_image = None;
                    unsafe {
                        ReleaseCapture();
                        DestroyWindow(hwnd);
                    }
                    return 0;
                } else if vk == VK_RETURN && state.phase == Phase::Annotating {
                    state.final_image = state.render_final_image();
                    unsafe {
                        ReleaseCapture();
                        DestroyWindow(hwnd);
                    }
                    return 0;
                } else if vk == b'Z' as u16 && state.phase == Phase::Annotating {
                    let ctrl_down =
                        unsafe { (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0 };
                    if ctrl_down {
                        state.annotations.pop();
                        unsafe {
                            InvalidateRect(hwnd, ptr::null(), 0);
                        }
                        return 0;
                    }
                }
            }
            WM_PAINT => unsafe {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);

                BitBlt(
                    state.back_dc,
                    0,
                    0,
                    state.width,
                    state.height,
                    state.dim_dc,
                    0,
                    0,
                    SRCCOPY,
                );

                if let Some((l, t, r, b)) = state.current_selection() {
                    let w = r - l;
                    let h = b - t;
                    BitBlt(state.back_dc, l, t, w, h, state.orig_dc, l, t, SRCCOPY);

                    let clip_rgn = CreateRectRgn(l, t, r, b);
                    SelectClipRgn(state.back_dc, clip_rgn);
                    for ann in &state.annotations {
                        draw_annotation(
                            state.back_dc,
                            ann,
                            0,
                            0,
                            state.dpi_scale,
                            state.theme.text_font,
                        );
                    }
                    if let Some(ann) = &state.active_annotation {
                        draw_annotation(
                            state.back_dc,
                            ann,
                            0,
                            0,
                            state.dpi_scale,
                            state.theme.text_font,
                        );
                    }
                    SelectClipRgn(state.back_dc, ptr::null_mut());
                    DeleteObject(clip_rgn);

                    let old_pen = SelectObject(state.back_dc, state.theme.sel_border_pen);
                    let old_brush = SelectObject(state.back_dc, GetStockObject(NULL_BRUSH));
                    Rectangle(state.back_dc, l, t, r, b);
                    SelectObject(state.back_dc, old_brush);
                    SelectObject(state.back_dc, old_pen);

                    let tip = format!(" {w} × {h} ");
                    let tip_w: Vec<u16> = tip.encode_utf16().collect();
                    let mut text_sz: SIZE = std::mem::zeroed();
                    GetTextExtentPoint32W(
                        state.back_dc,
                        tip_w.as_ptr(),
                        tip_w.len() as i32,
                        &mut text_sz,
                    );
                    let pad_x = dp(6, state.dpi_scale);
                    let pad_y = dp(4, state.dpi_scale);
                    let tip_w_px =
                        (text_sz.cx + pad_x * 2).min(state.width - dp(8, state.dpi_scale));
                    let tip_h_px = text_sz.cy + pad_y * 2;
                    let gap_y = dp(6, state.dpi_scale);
                    let edge = dp(4, state.dpi_scale);
                    let tip_y = if t >= tip_h_px + gap_y {
                        t - tip_h_px - gap_y
                    } else {
                        t + gap_y
                    };
                    let tip_x = l.min((state.width - tip_w_px - edge).max(edge)).max(edge);
                    let label_rect = RECT {
                        left: tip_x,
                        top: tip_y,
                        right: tip_x + tip_w_px,
                        bottom: tip_y + tip_h_px,
                    };
                    FillRect(state.back_dc, &label_rect, state.theme.tip_bg_brush);

                    SetBkMode(state.back_dc, TRANSPARENT as i32);
                    SetTextColor(state.back_dc, 0x00FF_FFFF);
                    TextOutW(
                        state.back_dc,
                        tip_x + pad_x,
                        tip_y + pad_y,
                        tip_w.as_ptr(),
                        tip_w.len() as i32,
                    );

                    draw_toolbar(state.back_dc, state);
                }

                BitBlt(
                    hdc,
                    0,
                    0,
                    state.width,
                    state.height,
                    state.back_dc,
                    0,
                    0,
                    SRCCOPY,
                );

                EndPaint(hwnd, &ps);
                return 0;
            },
            WM_DESTROY => {
                state.running = false;
                return 0;
            }
            _ => {}
        }
    }

    unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
}

/// 直接在 GDI 位图上完成整屏捕获与暗化，避免常驻多余的全屏 Vec<u8> 内存副本
fn select_and_annotate_overlay() -> Result<Option<CapturedImage>, String> {
    let class_name = to_wide("MyShotOverlayClass");
    let hinstance = unsafe { GetModuleHandleW(ptr::null()) };

    REGISTER_OVERLAY_CLASS_ONCE.call_once(|| unsafe {
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(overlay_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: ptr::null_mut(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_CROSS),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
    });

    let (origin_x, origin_y, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if width <= 0 || height <= 0 {
        return Err("无法获取屏幕尺寸".to_string());
    }

    let mut state = unsafe {
        let screen_dc = GetDC(ptr::null_mut());
        if screen_dc.is_null() {
            return Err("GetDC 失败".to_string());
        }

        let orig_dc = CreateCompatibleDC(screen_dc);
        let orig_bmp = CreateCompatibleBitmap(screen_dc, width, height);
        SelectObject(orig_dc, orig_bmp);
        let blt_ok = BitBlt(
            orig_dc, 0, 0, width, height, screen_dc, origin_x, origin_y, SRCCOPY,
        );

        let dim_dc = CreateCompatibleDC(screen_dc);
        let dim_bmp = CreateCompatibleBitmap(screen_dc, width, height);
        SelectObject(dim_dc, dim_bmp);

        let back_dc = CreateCompatibleDC(screen_dc);
        let back_bmp = CreateCompatibleBitmap(screen_dc, width, height);
        SelectObject(back_dc, back_bmp);

        ReleaseDC(ptr::null_mut(), screen_dc);

        if blt_ok == 0 {
            DeleteDC(orig_dc);
            DeleteObject(orig_bmp);
            DeleteDC(dim_dc);
            DeleteObject(dim_bmp);
            DeleteDC(back_dc);
            DeleteObject(back_bmp);
            return Err("BitBlt 截屏失败".to_string());
        }

        // 仅申请一份临时缓冲原地暗化后立即释放，选区期间不占用额外内存
        {
            let mut bmi = make_bmi(width, height);
            let mut tmp = vec![0u8; (width as usize) * (height as usize) * 4];
            if GetDIBits(
                orig_dc,
                orig_bmp,
                0,
                height as u32,
                tmp.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            ) != 0
            {
                for px in tmp.chunks_exact_mut(4) {
                    px[0] = ((px[0] as u16 * 45) / 100) as u8;
                    px[1] = ((px[1] as u16 * 45) / 100) as u8;
                    px[2] = ((px[2] as u16 * 45) / 100) as u8;
                }
                SetDIBits(
                    dim_dc,
                    dim_bmp,
                    0,
                    height as u32,
                    tmp.as_ptr() as *const _,
                    &bmi,
                    DIB_RGB_COLORS,
                );
            }
        }

        let sys_dpi = GetDpiForSystem();
        let dpi_scale = if sys_dpi >= 96 {
            sys_dpi as f32 / 96.0
        } else {
            1.0
        };

        let theme = GdiTheme::new(back_dc, dpi_scale);
        if !theme.ui_font.is_null() {
            SelectObject(back_dc, theme.ui_font);
        }

        OverlayState {
            width,
            height,
            dpi_scale,
            orig_dc,
            orig_bmp,
            dim_dc,
            dim_bmp,
            back_dc,
            back_bmp,
            theme,
            phase: Phase::Selecting,
            dragging: false,
            start_x: 0,
            start_y: 0,
            curr_x: 0,
            curr_y: 0,
            sel_rect: None,
            tool: DrawTool::Rect,
            color: COLOR_RED,
            annotations: Vec::new(),
            active_annotation: None,
            text_edit: ptr::null_mut(),
            text_pos: (0, 0),
            final_image: None,
            running: true,
        }
    };

    let title = to_wide("MyShot");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            origin_x,
            origin_y,
            width,
            height,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        )
    };

    if hwnd.is_null() {
        return Err("创建选区遮罩窗口失败".to_string());
    }

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut state as *mut OverlayState as isize);
        ShowWindow(hwnd, SW_SHOW);
        InvalidateRect(hwnd, ptr::null(), 0);
        UpdateWindow(hwnd);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while state.running && GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            if !state.text_edit.is_null()
                && msg.hwnd == state.text_edit
                && msg.message == WM_KEYDOWN
            {
                let vk = msg.wParam as u16;
                if vk == VK_RETURN {
                    state.commit_text_edit(hwnd);
                    continue;
                } else if vk == VK_ESCAPE {
                    state.cancel_text_edit(hwnd);
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    Ok(state.final_image.take())
}

fn copy_to_clipboard(img: &CapturedImage) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("打开剪贴板失败: {e}"))?;
    let image_data = ImageData {
        width: img.width as usize,
        height: img.height as usize,
        bytes: Cow::Borrowed(&img.rgba),
    };
    clipboard
        .set_image(image_data)
        .map_err(|e| format!("写入剪贴板失败: {e}"))
}

fn save_to_dir(img: &CapturedImage, dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("创建目录 {} 失败: {e}", dir.display()))?;

    let filename = format!("MyShot_{}.png", Local::now().format("%Y%m%d_%H%M%S_%3f"));
    let path = dir.join(filename);

    let file = File::create(&path).map_err(|e| format!("创建文件 {} 失败: {e}", path.display()))?;
    let writer = BufWriter::new(file);
    let encoder = PngEncoder::new_with_quality(writer, CompressionType::Fast, FilterType::Sub);
    encoder
        .write_image(&img.rgba, img.width, img.height, ExtendedColorType::Rgba8)
        .map_err(|e| format!("编码保存 PNG 失败: {e}"))?;

    Ok(path)
}

fn default_save_dir() -> PathBuf {
    if let Ok(profile) = env::var("USERPROFILE") {
        PathBuf::from(profile).join("Pictures").join("Screenshots")
    } else {
        PathBuf::from("screenshots")
    }
}

fn handle_screenshot(tray_hwnd: HWND, save_dir: &Path) {
    if IS_SELECTING.swap(true, Ordering::SeqCst) {
        return;
    }

    let result = (|| -> Result<(), String> {
        let Some(final_img) = select_and_annotate_overlay()? else {
            return Ok(());
        };

        let clip_res = copy_to_clipboard(&final_img);
        let save_res = save_to_dir(&final_img, save_dir);

        let s = tr();
        match (clip_res, save_res) {
            (Ok(()), Ok(path)) => {
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("MyShot.png");
                show_tray_balloon(
                    tray_hwnd,
                    s.saved_title,
                    &format!(
                        "{}×{} {} {}",
                        final_img.width, final_img.height, s.saved_msg_prefix, file_name
                    ),
                );
            }
            (Err(e), Ok(_)) => {
                show_tray_balloon(
                    tray_hwnd,
                    s.partial_fail_title,
                    &format!("{}: {e}", s.clip_fail_prefix),
                );
            }
            (Ok(()), Err(e)) => {
                show_tray_balloon(
                    tray_hwnd,
                    s.partial_fail_title,
                    &format!("{}: {e}", s.save_fail_prefix),
                );
            }
            (Err(e1), Err(e2)) => {
                show_tray_balloon(tray_hwnd, s.capture_fail_title, &format!("{e1}; {e2}"));
            }
        }
        Ok(())
    })();

    IS_SELECTING.store(false, Ordering::SeqCst);
    trim_working_set();

    if let Err(err) = result {
        show_tray_balloon(tray_hwnd, tr().capture_err_title, &err);
    }
}

struct TrayAppState {
    save_dir: PathBuf,
    custom_dir: Option<PathBuf>,
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayAppState };

    if !state_ptr.is_null() {
        let state = unsafe { &*state_ptr };
        match msg {
            WM_HOTKEY if w_param == HOTKEY_ID as usize => {
                handle_screenshot(hwnd, &state.save_dir);
                return 0;
            }
            WM_APP_CAPTURE => {
                handle_screenshot(hwnd, &state.save_dir);
                return 0;
            }
            WM_TRAYICON => {
                let event = l_param as u32;
                if event == WM_RBUTTONUP {
                    show_tray_menu(hwnd);
                } else if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                    handle_screenshot(hwnd, &state.save_dir);
                }
                return 0;
            }
            WM_COMMAND => {
                let cmd = w_param & 0xFFFF;
                match cmd {
                    MENU_CAPTURE => {
                        handle_screenshot(hwnd, &state.save_dir);
                    }
                    MENU_OPEN_DIR => {
                        open_folder_in_explorer(&state.save_dir);
                    }
                    MENU_AUTOSTART => {
                        let s = tr();
                        let target = !is_autostart_enabled();
                        match set_autostart(target, state.custom_dir.as_deref()) {
                            Ok(()) => {
                                let msg = if target {
                                    s.autostart_on
                                } else {
                                    s.autostart_off
                                };
                                show_tray_balloon(hwnd, s.autostart_title, msg);
                            }
                            Err(e) => {
                                show_tray_balloon(hwnd, s.setting_fail_title, &e);
                            }
                        }
                    }
                    MENU_EXIT => unsafe {
                        DestroyWindow(hwnd);
                    },
                    _ => {}
                }
                return 0;
            }
            WM_DESTROY => unsafe {
                remove_tray_icon(hwnd);
                PostQuitMessage(0);
                return 0;
            },
            _ => {}
        }
    }

    unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
}

fn main() {
    // 单实例保护：若托盘窗口已存在，直接退出避免重复启动
    let class_name = to_wide("MyShotTrayWindowClass");
    if !unsafe { FindWindowW(class_name.as_ptr(), ptr::null()) }.is_null() {
        return;
    }

    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let custom_dir = env::args().nth(1).map(PathBuf::from);
    let save_dir = custom_dir.clone().unwrap_or_else(default_save_dir);

    let _ = fs::create_dir_all(&save_dir);

    let hinstance = unsafe { GetModuleHandleW(ptr::null()) };
    let title = to_wide("MyShot");

    unsafe {
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: ptr::null_mut(),
            hCursor: ptr::null_mut(),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
    }

    let mut app_state = TrayAppState {
        save_dir,
        custom_dir,
    };
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        )
    };

    if hwnd.is_null() {
        return;
    }

    unsafe {
        SetWindowLongPtrW(
            hwnd,
            GWLP_USERDATA,
            &mut app_state as *mut TrayAppState as isize,
        );
    }
    TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);

    let hicon = unsafe {
        let icon_w = GetSystemMetrics(SM_CXSMICON);
        let icon_h = GetSystemMetrics(SM_CYSMICON);
        let embedded = LoadImageW(
            hinstance,
            1 as *const u16,
            IMAGE_ICON,
            icon_w,
            icon_h,
            if icon_w == 0 || icon_h == 0 {
                LR_DEFAULTSIZE
            } else {
                0
            },
        ) as HICON;
        if !embedded.is_null() {
            embedded
        } else {
            create_tray_icon()
        }
    };
    add_tray_icon(hwnd, hicon);

    let used_hotkey = unsafe { RegisterHotKey(hwnd, HOTKEY_ID, 0, VK_F1 as u32) != 0 };
    let hook = if used_hotkey {
        ptr::null_mut()
    } else {
        unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(low_level_keyboard_proc),
                ptr::null_mut(),
                0,
            )
        }
    };

    show_tray_balloon(
        hwnd,
        tr().started_title,
        &format!("F1 | {}", app_state.save_dir.display()),
    );

    trim_working_set();

    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if used_hotkey {
            UnregisterHotKey(hwnd, HOTKEY_ID);
        }
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
        if !hicon.is_null() {
            DestroyIcon(hicon);
        }
    }
}
