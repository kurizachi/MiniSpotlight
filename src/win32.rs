//! Minimal, audited Win32 & COM FFI bindings with RAII handle wrappers.

#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::{c_void, OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::ptr::{null, null_mut};

// --- Primitive Win32 types ---
pub type BOOL = i32;
pub type UINT = u32;
pub type DWORD = u32;
pub type WORD = u16;
pub type WCHAR = u16;
pub type LONG = i32;
pub type ULONG = u32;
pub type BYTE = u8;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type ATOM = u16;
pub type HANDLE = *mut c_void;
pub type HWND = HANDLE;
pub type HINSTANCE = HANDLE;
pub type HMODULE = HANDLE;
pub type HICON = HANDLE;
pub type HCURSOR = HANDLE;
pub type HBRUSH = HANDLE;
pub type HMENU = HANDLE;
pub type HDC = HANDLE;
pub type HBITMAP = HANDLE;
pub type HFONT = HANDLE;
pub type HPEN = HANDLE;
pub type HRGN = HANDLE;
pub type HGDIOBJ = HANDLE;
pub type HMONITOR = HANDLE;
pub type COLORREF = u32;
pub type HRESULT = i32;

pub type WNDPROC = unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;

pub const FALSE: BOOL = 0;
pub const TRUE: BOOL = 1;

// --- Window messages ---
pub const WM_DESTROY: UINT = 0x0002;
pub const WM_ACTIVATE: UINT = 0x0006;
pub const WM_PAINT: UINT = 0x000F;
pub const WM_CLOSE: UINT = 0x0010;
pub const WM_ERASEBKGND: UINT = 0x0014;
pub const WM_ENDSESSION: UINT = 0x0016;
pub const WM_SETCURSOR: UINT = 0x0020;
pub const WM_SETFONT: UINT = 0x0030;
pub const WM_COPYDATA: UINT = 0x004A;
pub const WM_KEYDOWN: UINT = 0x0100;
pub const WM_CHAR: UINT = 0x0102;
pub const WM_COMMAND: UINT = 0x0111;
pub const WM_TIMER: UINT = 0x0113;
pub const WM_CTLCOLOREDIT: UINT = 0x0133;
pub const WM_MOUSEMOVE: UINT = 0x0200;
pub const WM_LBUTTONDOWN: UINT = 0x0201;
pub const WM_LBUTTONDBLCLK: UINT = 0x0203;
pub const WM_RBUTTONUP: UINT = 0x0205;
pub const WM_MOUSELEAVE: UINT = 0x02A3;
pub const WM_HOTKEY: UINT = 0x0312;
pub const WM_APP: UINT = 0x8000;
pub const WM_TRAY: UINT = WM_APP + 1;
pub const WM_ICON_READY: UINT = WM_APP + 2;
pub const WM_MINI_INDEX_READY: UINT = WM_APP + 3;

// --- Edit control messages & notifications ---
pub const EM_GETSEL: UINT = 0x00B0;
pub const EM_SETSEL: UINT = 0x00B1;
pub const EM_REPLACESEL: UINT = 0x00C2;
pub const EM_SETCUEBANNER: UINT = 0x1501;
pub const EN_CHANGE: UINT = 0x0300;

// --- Virtual keys ---
pub const VK_BACK: WPARAM = 0x08;
pub const VK_TAB: WPARAM = 0x09;
pub const VK_RETURN: WPARAM = 0x0D;
pub const VK_SHIFT: i32 = 0x10;
pub const VK_CONTROL: i32 = 0x11;
pub const VK_ESCAPE: WPARAM = 0x1B;
pub const VK_SPACE: UINT = 0x20;
pub const VK_UP: WPARAM = 0x26;
pub const VK_DOWN: WPARAM = 0x28;
pub const VK_C: WPARAM = 0x43;

// --- Window styles & flags ---
pub const WA_INACTIVE: WPARAM = 0;
pub const HTCLIENT: LPARAM = 1;
pub const GWLP_WNDPROC: i32 = -4;

pub const WS_POPUP: DWORD = 0x8000_0000;
pub const WS_CHILD: DWORD = 0x4000_0000;
pub const WS_VISIBLE: DWORD = 0x1000_0000;
pub const WS_CLIPCHILDREN: DWORD = 0x0200_0000;
pub const WS_EX_TOPMOST: DWORD = 0x0000_0008;
pub const WS_EX_TOOLWINDOW: DWORD = 0x0000_0080;
pub const ES_AUTOHSCROLL: DWORD = 0x0080;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;
pub const SWP_NOSIZE: UINT = 0x0001;
pub const SWP_NOMOVE: UINT = 0x0002;
pub const SWP_NOZORDER: UINT = 0x0004;
pub const SWP_NOREDRAW: UINT = 0x0008;
pub const SWP_NOACTIVATE: UINT = 0x0010;

pub const RDW_INVALIDATE: UINT = 0x0001;
pub const RDW_ERASE: UINT = 0x0004;
pub const RDW_FRAME: UINT = 0x0400;
pub const RDW_ALLCHILDREN: UINT = 0x0080;
pub const RDW_UPDATENOW: UINT = 0x0100;

pub const MOD_ALT: UINT = 0x0001;
pub const MOD_NOREPEAT: UINT = 0x4000;
pub const MONITOR_DEFAULTTONEAREST: DWORD = 0x0000_0002;
pub const TME_LEAVE: DWORD = 0x0000_0002;
pub const LOGPIXELSX: i32 = 88;
pub const ERROR_ALREADY_EXISTS: DWORD = 183;

// --- Tray & Menu ---
pub const NIM_ADD: DWORD = 0;
pub const NIM_MODIFY: DWORD = 1;
pub const NIM_DELETE: DWORD = 2;
pub const NIF_MESSAGE: UINT = 0x0001;
pub const NIF_ICON: UINT = 0x0002;
pub const NIF_TIP: UINT = 0x0004;
pub const NIF_INFO: UINT = 0x0010;
pub const NIIF_WARNING: DWORD = 0x0002;
pub const MF_STRING: UINT = 0x0000;
pub const MF_SEPARATOR: UINT = 0x0800;
pub const TPM_RIGHTBUTTON: UINT = 0x0002;
pub const TPM_BOTTOMALIGN: UINT = 0x0020;

// --- GDI & Text ---
pub const TRANSPARENT: i32 = 1;
pub const BI_RGB: DWORD = 0;
pub const DIB_RGB_COLORS: UINT = 0;
pub const SRCCOPY: DWORD = 0x00CC_0020;
pub const CLEARTYPE_QUALITY: DWORD = 5;
pub const FW_NORMAL: i32 = 400;
pub const FW_BOLD: i32 = 700;
pub const DEFAULT_CHARSET: DWORD = 1;
pub const DT_LEFT: UINT = 0x0000;
pub const DT_CENTER: UINT = 0x0001;
pub const DT_RIGHT: UINT = 0x0002;
pub const DT_VCENTER: UINT = 0x0004;
pub const DT_SINGLELINE: UINT = 0x0020;
pub const DT_NOPREFIX: UINT = 0x0800;
pub const DT_PATH_ELLIPSIS: UINT = 0x4000;
pub const DT_END_ELLIPSIS: UINT = 0x8000;
pub const DI_NORMAL: UINT = 0x0003;

// --- Cursors, Icons, Shell, IPC ---
pub const IDC_ARROW: *const WCHAR = 32512 as *const WCHAR;
pub const IDC_HAND: *const WCHAR = 32649 as *const WCHAR;
pub const IDI_APPLICATION: *const WCHAR = 32512 as *const WCHAR;
pub const SMTO_ABORTIFHUNG: UINT = 0x0002;
pub const MSGFLT_ALLOW: DWORD = 1;
pub const CF_UNICODETEXT: UINT = 13;
pub const GMEM_MOVEABLE: UINT = 0x0002;

pub const SHGFI_ICON: UINT = 0x0000_0100;
pub const SHGFI_LARGEICON: UINT = 0x0000_0000;
pub const SHGFI_SYSICONINDEX: UINT = 0x0000_4000;
pub const SHGFI_USEFILEATTRIBUTES: UINT = 0x0000_0010;
pub const FILE_ATTRIBUTE_DIRECTORY: DWORD = 0x0000_0010;
pub const FILE_ATTRIBUTE_NORMAL: DWORD = 0x0000_0080;
pub const SHIL_LARGE: i32 = 0;
pub const ILD_TRANSPARENT: UINT = 0x0000_0001;
pub const COINIT_APARTMENTTHREADED: DWORD = 0x2;
pub const CLSCTX_INPROC_SERVER: DWORD = 0x1;
pub const ACTCTX_FLAG_RESOURCE_NAME_VALID: DWORD = 0x0000_0008;
pub const ACTCTX_FLAG_HMODULE_VALID: DWORD = 0x0000_0080;
pub const INVALID_HANDLE_VALUE: HANDLE = (-1isize) as HANDLE;

// --- Win32 Structs ---
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: LONG,
    pub y: LONG,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: LONG,
    pub top: LONG,
    pub right: LONG,
    pub bottom: LONG,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: UINT,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: DWORD,
    pub pt: POINT,
}

#[repr(C)]
pub struct WNDCLASSW {
    pub style: UINT,
    pub lpfnWndProc: Option<WNDPROC>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: *const WCHAR,
    pub lpszClassName: *const WCHAR,
}

#[repr(C)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: BOOL,
    pub rcPaint: RECT,
    pub fRestore: BOOL,
    pub fIncUpdate: BOOL,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
pub struct COPYDATASTRUCT {
    pub dwData: usize,
    pub cbData: DWORD,
    pub lpData: *mut c_void,
}

#[repr(C)]
pub struct MONITORINFO {
    pub cbSize: DWORD,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: DWORD,
}

#[repr(C)]
pub struct TRACKMOUSEEVENT {
    pub cbSize: DWORD,
    pub dwFlags: DWORD,
    pub hwndTrack: HWND,
    pub dwHoverTime: DWORD,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cbSize: DWORD,
    pub hWnd: HWND,
    pub uID: UINT,
    pub uFlags: UINT,
    pub uCallbackMessage: UINT,
    pub hIcon: HICON,
    pub szTip: [WCHAR; 128],
    pub dwState: DWORD,
    pub dwStateMask: DWORD,
    pub szInfo: [WCHAR; 256],
    pub uTimeoutOrVersion: UINT,
    pub szInfoTitle: [WCHAR; 64],
    pub dwInfoFlags: DWORD,
    pub guidItem: GUID,
    pub hBalloonIcon: HICON,
}

#[repr(C)]
pub struct SHFILEINFOW {
    pub hIcon: HICON,
    pub iIcon: i32,
    pub dwAttributes: DWORD,
    pub szDisplayName: [WCHAR; 260],
    pub szTypeName: [WCHAR; 80],
}

#[repr(C)]
pub struct BITMAPINFOHEADER {
    pub biSize: DWORD,
    pub biWidth: LONG,
    pub biHeight: LONG,
    pub biPlanes: WORD,
    pub biBitCount: WORD,
    pub biCompression: DWORD,
    pub biSizeImage: DWORD,
    pub biXPelsPerMeter: LONG,
    pub biYPelsPerMeter: LONG,
    pub biClrUsed: DWORD,
    pub biClrImportant: DWORD,
}

#[repr(C)]
pub struct BITMAPINFO {
    pub bmiHeader: BITMAPINFOHEADER,
    pub bmiColors: [DWORD; 1],
}

#[repr(C)]
pub struct ACTCTXW {
    pub cbSize: ULONG,
    pub dwFlags: DWORD,
    pub lpSource: *const WCHAR,
    pub wProcessorArchitecture: WORD,
    pub wLangId: WORD,
    pub lpAssemblyDirectory: *const WCHAR,
    pub lpResourceName: *const WCHAR,
    pub lpApplicationName: *const WCHAR,
    pub hModule: HMODULE,
}

#[repr(C)]
pub struct TEXTMETRICW {
    pub tmHeight: LONG,
    pub tmAscent: LONG,
    pub tmDescent: LONG,
    pub tmInternalLeading: LONG,
    pub tmExternalLeading: LONG,
    pub tmAveCharWidth: LONG,
    pub tmMaxCharWidth: LONG,
    pub tmWeight: LONG,
    pub tmOverhang: LONG,
    pub tmDigitizedAspectX: LONG,
    pub tmDigitizedAspectY: LONG,
    pub tmFirstChar: WCHAR,
    pub tmLastChar: WCHAR,
    pub tmDefaultChar: WCHAR,
    pub tmBreakChar: WCHAR,
    pub tmItalic: BYTE,
    pub tmUnderlined: BYTE,
    pub tmStruckOut: BYTE,
    pub tmPitchAndFamily: BYTE,
    pub tmCharSet: BYTE,
}

// --- COM VTables ---
#[repr(C)]
pub struct ComObject<T> {
    pub vtbl: *const T,
}

#[repr(C)]
pub struct IShellLinkWVtbl {
    pub query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    pub add_ref: unsafe extern "system" fn(*mut c_void) -> ULONG,
    pub release: unsafe extern "system" fn(*mut c_void) -> ULONG,
    pub get_path: unsafe extern "system" fn(*mut c_void, *mut WCHAR, i32, *mut c_void, DWORD) -> HRESULT,
    pub get_id_list: *const c_void,
    pub set_id_list: *const c_void,
    pub get_description: *const c_void,
    pub set_description: *const c_void,
    pub get_working_dir: *const c_void,
    pub set_working_dir: *const c_void,
    pub get_arguments: *const c_void,
    pub set_arguments: *const c_void,
    pub get_hotkey: *const c_void,
    pub set_hotkey: *const c_void,
    pub get_show_cmd: *const c_void,
    pub set_show_cmd: *const c_void,
    pub get_icon_location: unsafe extern "system" fn(*mut c_void, *mut WCHAR, i32, *mut i32) -> HRESULT,
}

#[repr(C)]
pub struct IPersistFileVtbl {
    pub query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    pub add_ref: unsafe extern "system" fn(*mut c_void) -> ULONG,
    pub release: unsafe extern "system" fn(*mut c_void) -> ULONG,
    pub get_class_id: *const c_void,
    pub is_dirty: *const c_void,
    pub load: unsafe extern "system" fn(*mut c_void, *const WCHAR, DWORD) -> HRESULT,
}

#[repr(C)]
pub struct IImageListVtbl {
    pub query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    pub add_ref: unsafe extern "system" fn(*mut c_void) -> ULONG,
    pub release: unsafe extern "system" fn(*mut c_void) -> ULONG,
    pub add: *const c_void,
    pub replace_icon: *const c_void,
    pub set_overlay_image: *const c_void,
    pub replace: *const c_void,
    pub add_masked: *const c_void,
    pub draw: *const c_void,
    pub remove: *const c_void,
    pub get_icon: unsafe extern "system" fn(*mut c_void, i32, UINT, *mut HICON) -> HRESULT,
}

pub const CLSID_SHELL_LINK: GUID = GUID {
    data1: 0x0002_1401,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
pub const IID_ISHELL_LINK_W: GUID = GUID {
    data1: 0x0002_14F9,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
pub const IID_IPERSIST_FILE: GUID = GUID {
    data1: 0x0000_010B,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
pub const IID_IIMAGE_LIST: GUID = GUID {
    data1: 0x46EB_5926,
    data2: 0x582E,
    data3: 0x4017,
    data4: [0x9F, 0xDF, 0xE8, 0x99, 0x8D, 0xAA, 0x09, 0x50],
};

// --- Win32 Imports ---
#[link(name = "user32")]
extern "system" {
    pub fn SetProcessDPIAware() -> BOOL;
    pub fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> ATOM;
    pub fn RegisterWindowMessageW(lpString: *const WCHAR) -> UINT;
    pub fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: *const WCHAR,
        lpWindowName: *const WCHAR,
        dwStyle: DWORD,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    pub fn DestroyWindow(hWnd: HWND) -> BOOL;
    pub fn DefWindowProcW(hWnd: HWND, msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn CallWindowProcW(
        lpPrevWndFunc: Option<WNDPROC>,
        hWnd: HWND,
        msg: UINT,
        wParam: WPARAM,
        lParam: LPARAM,
    ) -> LRESULT;
    pub fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    pub fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: UINT, wMsgFilterMax: UINT) -> BOOL;
    pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    pub fn PostQuitMessage(nExitCode: i32);
    pub fn PostMessageW(hWnd: HWND, msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    pub fn SendMessageW(hWnd: HWND, msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn SendMessageTimeoutW(
        hWnd: HWND,
        msg: UINT,
        wParam: WPARAM,
        lParam: LPARAM,
        fuFlags: UINT,
        uTimeout: UINT,
        lpdwResult: *mut usize,
    ) -> LRESULT;
    pub fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
    pub fn SetForegroundWindow(hWnd: HWND) -> BOOL;
    pub fn BringWindowToTop(hWnd: HWND) -> BOOL;
    pub fn GetForegroundWindow() -> HWND;
    pub fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut DWORD) -> DWORD;
    pub fn AttachThreadInput(idAttach: DWORD, idAttachTo: DWORD, fAttach: BOOL) -> BOOL;
    pub fn SetFocus(hWnd: HWND) -> HWND;
    pub fn FillRect(hDC: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetCurrentThreadId() -> DWORD;
}

#[link(name = "user32")]
extern "system" {
    pub fn SetWindowPos(
        hWnd: HWND,
        hWndInsertAfter: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        uFlags: UINT,
    ) -> BOOL;
    pub fn SetWindowRgn(hWnd: HWND, hRgn: HRGN, bRedraw: BOOL) -> i32;
    pub fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: BOOL) -> BOOL;
    pub fn UpdateWindow(hWnd: HWND) -> BOOL;
    pub fn RedrawWindow(hWnd: HWND, lprcUpdate: *const RECT, hrgnUpdate: HRGN, flags: UINT) -> BOOL;
    pub fn BeginPaint(hWnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hWnd: HWND, lpPaint: *const PAINTSTRUCT) -> BOOL;
    pub fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    pub fn GetDC(hWnd: HWND) -> HDC;
    pub fn ReleaseDC(hWnd: HWND, hDC: HDC) -> i32;
    pub fn DrawTextW(hdc: HDC, lpchText: *const WCHAR, cchText: i32, lprc: *mut RECT, format: UINT) -> i32;
    pub fn DrawIconEx(
        hdc: HDC,
        xLeft: i32,
        yTop: i32,
        hIcon: HICON,
        cxWidth: i32,
        cyWidth: i32,
        istepIfAniCur: UINT,
        hbrFlickerFreeDraw: HBRUSH,
        diFlags: UINT,
    ) -> BOOL;
    pub fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const WCHAR) -> HCURSOR;
    pub fn SetCursor(hCursor: HCURSOR) -> HCURSOR;
    pub fn LoadIconW(hInstance: HINSTANCE, lpIconName: *const WCHAR) -> HICON;
    pub fn DestroyIcon(hIcon: HICON) -> BOOL;
    pub fn RegisterHotKey(hWnd: HWND, id: i32, fsModifiers: UINT, vk: UINT) -> BOOL;
    pub fn UnregisterHotKey(hWnd: HWND, id: i32) -> BOOL;
    pub fn FindWindowW(lpClassName: *const WCHAR, lpWindowName: *const WCHAR) -> HWND;
    pub fn SetTimer(hWnd: HWND, nIDEvent: usize, uElapse: UINT, lpTimerFunc: *const c_void) -> usize;
    pub fn KillTimer(hWnd: HWND, uIDEvent: usize) -> BOOL;
    pub fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
    pub fn MonitorFromPoint(pt: POINT, dwFlags: DWORD) -> HMONITOR;
    pub fn GetMonitorInfoW(hMonitor: HMONITOR, lpmi: *mut MONITORINFO) -> BOOL;
    pub fn TrackMouseEvent(lpEventTrack: *mut TRACKMOUSEEVENT) -> BOOL;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(hMenu: HMENU, uFlags: UINT, uIDNewItem: usize, lpNewItem: *const WCHAR) -> BOOL;
    pub fn TrackPopupMenu(
        hMenu: HMENU,
        uFlags: UINT,
        x: i32,
        y: i32,
        nReserved: i32,
        hWnd: HWND,
        prcRect: *const RECT,
    ) -> BOOL;
    pub fn DestroyMenu(hMenu: HMENU) -> BOOL;
    pub fn GetKeyState(nVirtKey: i32) -> i16;
    pub fn GetWindowTextLengthW(hWnd: HWND) -> i32;
    pub fn GetWindowTextW(hWnd: HWND, lpString: *mut WCHAR, nMaxCount: i32) -> i32;
    pub fn SetWindowTextW(hWnd: HWND, lpString: *const WCHAR) -> BOOL;
    pub fn OpenClipboard(hWndNewOwner: HWND) -> BOOL;
    pub fn EmptyClipboard() -> BOOL;
    pub fn SetClipboardData(uFormat: UINT, hMem: HANDLE) -> HANDLE;
    pub fn CloseClipboard() -> BOOL;
    pub fn ChangeWindowMessageFilterEx(
        hWnd: HWND,
        message: UINT,
        action: DWORD,
        pChangeFilterStruct: *mut c_void,
    ) -> BOOL;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn GetDeviceCaps(hdc: HDC, index: i32) -> i32;
    pub fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    pub fn CreateFontW(
        cHeight: i32,
        cWidth: i32,
        cEscapement: i32,
        cOrientation: i32,
        cWeight: i32,
        bItalic: DWORD,
        bUnderline: DWORD,
        bStrikeOut: DWORD,
        iCharSet: DWORD,
        iOutPrecision: DWORD,
        iClipPrecision: DWORD,
        iQuality: DWORD,
        iPitchAndFamily: DWORD,
        pszFaceName: *const WCHAR,
    ) -> HFONT;
    pub fn GetTextMetricsW(hdc: HDC, lptm: *mut TEXTMETRICW) -> BOOL;
    pub fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> HRGN;
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn CreateDIBSection(
        hdc: HDC,
        pbmi: *const BITMAPINFO,
        usage: UINT,
        ppvBits: *mut *mut c_void,
        hSection: HANDLE,
        offset: DWORD,
    ) -> HBITMAP;
    pub fn DeleteDC(hdc: HDC) -> BOOL;
    pub fn DeleteObject(ho: HGDIOBJ) -> BOOL;
    pub fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    pub fn BitBlt(
        hdc: HDC,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdcSrc: HDC,
        x1: i32,
        y1: i32,
        rop: DWORD,
    ) -> BOOL;
    pub fn GdiFlush() -> BOOL;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetBkColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(dwMessage: DWORD, lpData: *const NOTIFYICONDATAW) -> BOOL;
    pub fn SHGetFileInfoW(
        pszPath: *const WCHAR,
        dwFileAttributes: DWORD,
        psfi: *mut SHFILEINFOW,
        cbFileInfo: UINT,
        uFlags: UINT,
    ) -> usize;
    pub fn ExtractIconExW(
        lpszFile: *const WCHAR,
        nIconIndex: i32,
        phiconLarge: *mut HICON,
        phiconSmall: *mut HICON,
        nIcons: UINT,
    ) -> UINT;
    pub fn ShellExecuteW(
        hwnd: HWND,
        lpOperation: *const WCHAR,
        lpFile: *const WCHAR,
        lpParameters: *const WCHAR,
        lpDirectory: *const WCHAR,
        nShowCmd: i32,
    ) -> HINSTANCE;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(lpModuleName: *const WCHAR) -> HMODULE;
    pub fn LoadLibraryW(lpLibFileName: *const WCHAR) -> HMODULE;
    pub fn GetProcAddress(hModule: HMODULE, lpProcName: *const u8) -> *const c_void;
    pub fn CreateActCtxW(pActCtx: *const ACTCTXW) -> HANDLE;
    pub fn ActivateActCtx(hActCtx: HANDLE, lpCookie: *mut usize) -> BOOL;
    pub fn CreateMutexW(
        lpMutexAttributes: *mut c_void,
        bInitialOwner: BOOL,
        lpName: *const WCHAR,
    ) -> HANDLE;
    pub fn CloseHandle(hObject: HANDLE) -> BOOL;
    pub fn GetLastError() -> DWORD;
    pub fn GlobalAlloc(uFlags: UINT, dwBytes: usize) -> HANDLE;
    pub fn GlobalFree(hMem: HANDLE) -> HANDLE;
    pub fn GlobalLock(hMem: HANDLE) -> *mut c_void;
    pub fn GlobalUnlock(hMem: HANDLE) -> BOOL;
    pub fn ExpandEnvironmentStringsW(lpSrc: *const WCHAR, lpDst: *mut WCHAR, nSize: DWORD) -> DWORD;
}

#[link(name = "ole32")]
extern "system" {
    pub fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: DWORD) -> HRESULT;
    pub fn CoUninitialize();
    pub fn CoCreateInstance(
        rclsid: *const GUID,
        pUnkOuter: *mut c_void,
        dwClsContext: DWORD,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT;
}

// --- UTF-16 & OS helpers ---
pub fn wide(s: &str) -> Vec<WCHAR> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn wide_into(s: &str, buf: &mut Vec<WCHAR>) {
    buf.clear();
    buf.extend(OsStr::new(s).encode_wide());
    buf.push(0);
}

pub fn from_wide_slice(s: &[WCHAR]) -> String {
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    OsString::from_wide(&s[..end]).to_string_lossy().into_owned()
}

pub fn copy_wide_fixed<const N: usize>(s: &str, dst: &mut [WCHAR; N]) {
    dst.fill(0);
    for (slot, ch) in dst.iter_mut().take(N.saturating_sub(1)).zip(OsStr::new(s).encode_wide()) {
        *slot = ch;
    }
}

pub fn expand_env(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let w = wide(s);
    let mut buf = vec![0u16; 1024];
    let n = unsafe { ExpandEnvironmentStringsW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as DWORD) };
    if n > 0 && (n as usize) <= buf.len() {
        from_wide_slice(&buf[..(n as usize).saturating_sub(1)])
    } else {
        s.to_string()
    }
}

pub fn is_key_down(vk: i32) -> bool {
    unsafe { (GetKeyState(vk) as u16 & 0x8000) != 0 }
}

/// Activate Windows ComCtl32 v6 visual styles via `shell32.dll` resource #124
/// (the same mechanism .NET `Application.EnableVisualStyles()` uses), enabling native
/// `EM_SETCUEBANNER` placeholders without needing an external manifest or `windres`.
pub fn enable_visual_styles() {
    unsafe {
        let name = wide("shell32.dll");
        let mut hmod = GetModuleHandleW(name.as_ptr());
        if hmod.is_null() {
            hmod = LoadLibraryW(name.as_ptr());
        }
        if hmod.is_null() {
            return;
        }
        let mut actctx: ACTCTXW = core::mem::zeroed();
        actctx.cbSize = core::mem::size_of::<ACTCTXW>() as ULONG;
        actctx.dwFlags = ACTCTX_FLAG_RESOURCE_NAME_VALID | ACTCTX_FLAG_HMODULE_VALID;
        actctx.lpResourceName = 124usize as *const WCHAR;
        actctx.hModule = hmod;
        let ctx = CreateActCtxW(&actctx);
        if !ctx.is_null() && ctx != INVALID_HANDLE_VALUE {
            let mut cookie = 0usize;
            ActivateActCtx(ctx, &mut cookie);
        }
    }
}

/// Resolve `SHGetImageList` dynamically from `shell32.dll` (ordinal 727 / named export)
/// so we never depend on import-library quirks across MinGW/MSVC toolchains.
pub unsafe fn sh_get_image_list(
    i_image_list: i32,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    type FnType = unsafe extern "system" fn(i32, *const GUID, *mut *mut c_void) -> HRESULT;
    let shell_name = wide("shell32.dll");
    let hmod = GetModuleHandleW(shell_name.as_ptr());
    if hmod.is_null() {
        return -1;
    }
    let mut proc = GetProcAddress(hmod, b"SHGetImageList\0".as_ptr());
    if proc.is_null() {
        // Fallback to ordinal #727
        proc = GetProcAddress(hmod, 727usize as *const u8);
    }
    if proc.is_null() {
        return -1;
    }
    let func: FnType = core::mem::transmute(proc);
    func(i_image_list, riid, ppv)
}

/// Copy a UTF-16 string to the Windows clipboard, properly freeing memory on failure.
pub fn copy_text_to_clipboard(owner: HWND, text: &str) -> bool {
    let w = wide(text);
    let bytes = w.len() * 2;
    unsafe {
        if OpenClipboard(owner) == FALSE {
            return false;
        }
        EmptyClipboard();
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if mem.is_null() {
            CloseClipboard();
            return false;
        }
        let dst = GlobalLock(mem) as *mut u16;
        if dst.is_null() {
            GlobalFree(mem);
            CloseClipboard();
            return false;
        }
        core::ptr::copy_nonoverlapping(w.as_ptr(), dst, w.len());
        GlobalUnlock(mem);
        let ok = !SetClipboardData(CF_UNICODETEXT, mem).is_null();
        if !ok {
            GlobalFree(mem);
        }
        CloseClipboard();
        ok
    }
}

/// Read text from an EDIT control.
pub fn get_window_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
        from_wide_slice(&buf)
    }
}

/// Get the work area of the monitor currently containing the mouse cursor.
pub fn cursor_monitor_work_area() -> RECT {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = core::mem::zeroed();
        mi.cbSize = core::mem::size_of::<MONITORINFO>() as DWORD;
        if !hmon.is_null() && GetMonitorInfoW(hmon, &mut mi) != FALSE {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    }
}

/// Read primary screen DPI scale factor (>= 1.0).
pub fn system_dpi_scale() -> f32 {
    unsafe {
        let dc = GetDC(null_mut());
        let dpi = if dc.is_null() {
            96
        } else {
            let v = GetDeviceCaps(dc, LOGPIXELSX);
            ReleaseDC(null_mut(), dc);
            v
        };
        (dpi as f32 / 96.0).max(1.0)
    }
}

// --- RAII Handle Wrappers (zero leaks guaranteed) ---
pub struct OwnedBrush(HBRUSH);
impl OwnedBrush {
    pub fn solid(color: COLORREF) -> Self {
        Self(unsafe { CreateSolidBrush(color) })
    }
    pub fn raw(&self) -> HBRUSH {
        self.0
    }
}
impl Drop for OwnedBrush {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DeleteObject(self.0) };
        }
    }
}

pub struct OwnedFont(HFONT);
impl OwnedFont {
    pub fn create(face: &str, pt: f32, dpi: f32, weight: i32) -> Self {
        let height = -(pt * 96.0 * dpi / 72.0).round() as i32;
        let face_w = wide(face);
        let h = unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                face_w.as_ptr(),
            )
        };
        Self(h)
    }
    pub fn raw(&self) -> HFONT {
        self.0
    }
    pub fn line_height(&self) -> i32 {
        unsafe {
            let screen_dc = GetDC(null_mut());
            if screen_dc.is_null() {
                return 24;
            }
            let prev = SelectObject(screen_dc, self.0);
            let mut tm: TEXTMETRICW = core::mem::zeroed();
            let ok = GetTextMetricsW(screen_dc, &mut tm);
            SelectObject(screen_dc, prev);
            ReleaseDC(null_mut(), screen_dc);
            if ok != FALSE && tm.tmHeight > 0 {
                tm.tmHeight
            } else {
                24
            }
        }
    }
}
impl Drop for OwnedFont {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DeleteObject(self.0) };
        }
    }
}

pub struct OwnedIcon(HICON);
// HICON handles are valid across threads in the same Windows process.
unsafe impl Send for OwnedIcon {}
unsafe impl Sync for OwnedIcon {}

impl OwnedIcon {
    pub unsafe fn from_raw(h: HICON) -> Option<Self> {
        if h.is_null() {
            None
        } else {
            Some(Self(h))
        }
    }
    pub fn raw(&self) -> HICON {
        self.0
    }
}
impl Drop for OwnedIcon {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DestroyIcon(self.0) };
        }
    }
}

pub struct OwnedHandle(HANDLE);
impl OwnedHandle {
    pub unsafe fn from_raw(h: HANDLE) -> Option<Self> {
        if h.is_null() {
            None
        } else {
            Some(Self(h))
        }
    }
}
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Keeps single-instance mutex alive for the lifetime of the process.
pub struct SingleInstanceGuard(Option<OwnedHandle>);
impl SingleInstanceGuard {
    pub fn acquire(name: &str) -> Option<Self> {
        let w = wide(name);
        unsafe {
            let h = CreateMutexW(null_mut(), TRUE, w.as_ptr());
            if h.is_null() {
                return None;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(h);
                return None;
            }
            Some(Self(OwnedHandle::from_raw(h)))
        }
    }
}

pub fn shell_open(path: &str, working_dir: Option<&str>) {
    let verb = wide("open");
    let file = wide(path);
    let dir_w = working_dir.map(wide);
    let dir_ptr = dir_w.as_ref().map(|v| v.as_ptr()).unwrap_or(null());
    unsafe {
        ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), null(), dir_ptr, SW_SHOW);
    }
}

pub fn shell_reveal_in_explorer(path: &str) {
    let safe = path.replace('"', "");
    let verb = wide("open");
    let exe = wide("explorer.exe");
    let args = wide(&format!("/select,\"{}\"", safe));
    unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            exe.as_ptr(),
            args.as_ptr(),
            null(),
            SW_SHOW,
        );
    }
}
