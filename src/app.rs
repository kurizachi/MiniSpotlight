//! Main window controller, safe thread-local state management, tray icon, and input handling.

use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::ptr::{null, null_mut};

use crate::apps::{
    exe_dir, index_start_menu_apps, merge_apps_and_files, score_app, LaunchCounts, ResultKind,
    SearchItem,
};
use crate::everything::{
    is_everything_available, notify_run_count, parse_reply, send_query, IpcReply,
    MAX_EVERYTHING_FETCH,
};
use crate::icons::IconManager;
use crate::mini_index::{self, MiniIndexWorker};
use crate::render::{Fonts, Renderer};
use crate::theme::*;
use crate::win32::*;

const SEARCH_TIMER_ID: usize = 1;
const SEARCH_DEBOUNCE_MS: UINT = 35;
const TRAY_ICON_ID: UINT = 1;

const IDM_OPEN: UINT = 1001;
const IDM_RELOAD: UINT = 1002;
const IDM_EXIT: UINT = 1003;

const IDM_ITEM_OPEN: UINT = 2001;
const IDM_ITEM_RUNAS: UINT = 2002;
const IDM_ITEM_FOLDER: UINT = 2003;
const IDM_ITEM_COPY: UINT = 2004;

const PLACEHOLDER_TEXT: &str = "Search apps and files...";

struct AppState {
    hwnd: HWND,
    edit_hwnd: HWND,
    prev_edit_proc: Option<WNDPROC>,
    taskbar_created_msg: UINT,
    toggle_msg: UINT,

    metrics: Metrics,
    edit_top: i32,
    edit_h: i32,
    last_rgn_w: i32,
    last_rgn_h: i32,

    fonts: Fonts,
    search_brush: OwnedBrush,
    cursor_arrow: HCURSOR,
    cursor_hand: HCURSOR,
    renderer: Renderer,
    icons: IconManager,
    mini_index: MiniIndexWorker,

    apps: Vec<SearchItem>,
    results: Vec<SearchItem>,
    pending_apps: Vec<SearchItem>,
    pending_query_lower: String,
    launch_counts: LaunchCounts,
    user_profile_prefix: String,

    selected: usize,
    hover: i32,
    tracking_mouse: bool,
    visible: bool,
    everything_ok: bool,
    search_seq: i32,
    last_ipc_reply_seq: i32,
    cleaned_up: bool,
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

/// Borrow state immutably for a short, non-reentrant closure.
fn with_app<R>(f: impl FnOnce(&AppState) -> R) -> Option<R> {
    APP.with(|cell| cell.borrow().as_ref().map(f))
}

/// Borrow state mutably for a short, non-reentrant closure.
fn with_app_mut<R>(f: impl FnOnce(&mut AppState) -> R) -> Option<R> {
    APP.with(|cell| cell.borrow_mut().as_mut().map(f))
}

pub fn run() {
    let _single_instance = match SingleInstanceGuard::acquire("Local\\MiniSpotlight_SingleInstance_Mutex") {
        Some(g) => g,
        None => return,
    };

    unsafe {
        SetProcessDPIAware();
    }
    enable_visual_styles();

    let dpi = system_dpi_scale();
    let metrics = Metrics::for_dpi(dpi);
    let fonts = Fonts::new(dpi);
    let search_brush = OwnedBrush::solid(search_bg_color().colorref());

    let hinst = unsafe { GetModuleHandleW(null()) };
    let cls_name = wide("MiniSpotlightWin32");
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    let toggle_msg = unsafe { RegisterWindowMessageW(wide("MiniSpotlightToggle").as_ptr()) };

    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: unsafe { LoadIconW(null_mut(), IDI_APPLICATION) },
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: cls_name.as_ptr(),
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls_name.as_ptr(),
            wide("MiniSpotlight").as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            metrics.form_w,
            metrics.search_h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        return;
    }

    // Size the EDIT control from actual font metrics so descenders (g, y, р, у, д) are never clipped
    let edit_h = (fonts.search.line_height() + metrics.s(12)).min(metrics.search_h - metrics.s(4));
    let edit_top = (metrics.search_h - edit_h) / 2;
    let edit_hwnd = unsafe {
        CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL,
            metrics.s(50),
            edit_top,
            metrics.edit_width(true),
            edit_h,
            hwnd,
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    if edit_hwnd.is_null() {
        unsafe { DestroyWindow(hwnd) };
        return;
    }

    unsafe {
        SendMessageW(edit_hwnd, WM_SETFONT, fonts.search.raw() as WPARAM, 1);
        let cue = wide(PLACEHOLDER_TEXT);
        SendMessageW(edit_hwnd, EM_SETCUEBANNER, 1, cue.as_ptr() as LPARAM);
    }

    let prev_proc_raw = unsafe {
        SetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC, edit_proc as *const () as isize)
    };
    let prev_edit_proc: Option<WNDPROC> = unsafe { core::mem::transmute(prev_proc_raw) };

    let user_profile = std::env::var("USERPROFILE").unwrap_or_default().to_lowercase();
    let user_profile_prefix = if !user_profile.is_empty() && !user_profile.ends_with('\\') {
        format!("{user_profile}\\")
    } else {
        user_profile
    };

    let state = AppState {
        hwnd,
        edit_hwnd,
        prev_edit_proc,
        taskbar_created_msg,
        toggle_msg,
        metrics,
        edit_top,
        edit_h,
        last_rgn_w: -1,
        last_rgn_h: -1,
        fonts,
        search_brush,
        cursor_arrow: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        cursor_hand: unsafe { LoadCursorW(null_mut(), IDC_HAND) },
        renderer: Renderer::new(),
        icons: IconManager::new(hwnd),
        mini_index: MiniIndexWorker::new(hwnd),
        apps: index_start_menu_apps(),
        results: Vec::with_capacity(MAX_VISIBLE_ROWS),
        pending_apps: Vec::new(),
        pending_query_lower: String::new(),
        launch_counts: LaunchCounts::load(exe_dir().join("counts.txt")),
        user_profile_prefix,
        selected: 0,
        hover: -1,
        tracking_mouse: false,
        visible: false,
        everything_ok: is_file_index_available(),
        search_seq: 0,
        last_ipc_reply_seq: 0,
        cleaned_up: false,
    };

    APP.with(|cell| {
        *cell.borrow_mut() = Some(state);
    });

    // Preload Start Menu app icons in the background before the first open
    with_app_mut(|st| {
        for app in st.apps.iter().take(60) {
            let _ = st.icons.get_or_request(app);
        }
    });

    update_window_geometry();
    center_on_cursor_monitor();

    unsafe {
        ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, null_mut());
    }

    add_tray_icon(hwnd);

    let mut msg: MSG = unsafe { zeroed() };
    unsafe {
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    cleanup_and_drop();
}

fn cleanup_and_drop() {
    let hwnd = with_app_mut(|st| {
        if st.cleaned_up {
            return null_mut();
        }
        st.cleaned_up = true;
        st.mini_index.shutdown();
        st.icons.shutdown();
        st.hwnd
    })
    .unwrap_or(null_mut());

    if !hwnd.is_null() {
        unsafe {
            KillTimer(hwnd, SEARCH_TIMER_ID);
        }
        remove_tray_icon(hwnd);
    }

    APP.with(|cell| {
        let _ = cell.borrow_mut().take();
    });
}

// --- Tray icon helpers ---
fn add_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as DWORD;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
    copy_wide_fixed("MiniSpotlight", &mut nid.szTip);
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as DWORD;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

// --- Window geometry & visibility (all Win32 calls happen outside RefCell borrows) ---
/// Resize window and update rounded region atomically. Returns `true` if dimensions changed
/// (in which case both parent and child EDIT have already been synchronously redrawn).
fn update_window_geometry() -> bool {
    let Some((hwnd, w, h, corner_r, need_rgn)) = with_app_mut(|st| {
        let w = st.metrics.form_w;
        let h = st.metrics.window_height(st.results.len());
        let need_rgn = st.last_rgn_w != w || st.last_rgn_h != h;
        if need_rgn {
            st.last_rgn_w = w;
            st.last_rgn_h = h;
        }
        (st.hwnd, w, h, st.metrics.corner_r, need_rgn)
    }) else {
        return false;
    };

    if !need_rgn {
        return false;
    }

    unsafe {
        // Resize and apply new region with redraw suppressed so DWM never sees a half-painted
        // surface with a transparent hole over the WS_CLIPCHILDREN child EDIT control.
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOREDRAW,
        );
        let e = corner_r * 2;
        let rgn = CreateRoundRectRgn(0, 0, w, h, e, e);
        if !rgn.is_null() {
            // SetWindowRgn takes ownership of `rgn` on success
            if SetWindowRgn(hwnd, rgn, TRUE) == 0 {
                DeleteObject(rgn);
            }
        }
        // Synchronously repaint both parent and child EDIT in one pass
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
    }
    true
}

fn sync_edit_width() {
    let Some((edit_hwnd, x, y, w, h)) = with_app(|st| {
        (
            st.edit_hwnd,
            st.metrics.s(50),
            st.edit_top,
            st.metrics.edit_width(st.everything_ok),
            st.edit_h,
        )
    }) else {
        return;
    };
    unsafe {
        SetWindowPos(edit_hwnd, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn center_on_cursor_monitor() {
    let Some((hwnd, form_w)) = with_app(|st| (st.hwnd, st.metrics.form_w)) else {
        return;
    };
    let wa = cursor_monitor_work_area();
    let x = wa.left + (wa.right - wa.left - form_w) / 2;
    let y = wa.top + ((wa.bottom - wa.top) as f32 * 0.22) as i32;
    unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE,
        );
    }
}

fn apply_results(items: Vec<SearchItem>) {
    let Some(hwnd) = with_app_mut(|st| {
        st.results.clear();
        for item in items.into_iter().take(MAX_VISIBLE_ROWS) {
            st.results.push(item);
        }
        if st.selected >= st.results.len() {
            st.selected = 0;
        }
        if st.hover >= st.results.len() as i32 {
            st.hover = -1;
        }
        st.hwnd
    }) else {
        return;
    };

    if !update_window_geometry() {
        unsafe {
            InvalidateRect(hwnd, null(), FALSE);
        }
    }
}

fn show_default_apps() {
    let Some(list) = with_app(|st| {
        let mut list = st.apps.clone();
        if !st.launch_counts.is_empty() {
            list.sort_by(|a, b| {
                let ca = st.launch_counts.get(&a.path_lower);
                let cb = st.launch_counts.get(&b.path_lower);
                cb.cmp(&ca).then_with(|| a.name_lower.cmp(&b.name_lower))
            });
        }
        list
    }) else {
        return;
    };
    apply_results(list);
}

fn is_file_index_available() -> bool {
    mini_index::is_available() || is_everything_available()
}

fn show_launcher() {
    let ev_ok = is_file_index_available();
    let Some((hwnd, edit_hwnd, ev_changed)) = with_app_mut(|st| {
        let changed = st.everything_ok != ev_ok;
        st.everything_ok = ev_ok;
        st.hover = -1;
        st.tracking_mouse = false;
        st.visible = true;
        (st.hwnd, st.edit_hwnd, changed)
    }) else {
        return;
    };

    if ev_changed {
        sync_edit_width();
    }
    show_default_apps();
    center_on_cursor_monitor();

    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
        let fg = GetForegroundWindow();
        let cur_tid = GetCurrentThreadId();
        let fg_tid = if !fg.is_null() {
            GetWindowThreadProcessId(fg, null_mut())
        } else {
            0
        };
        let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        SetFocus(edit_hwnd);
        if attached {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
    }
}

fn hide_launcher() {
    let Some((hwnd, edit_hwnd)) = with_app_mut(|st| {
        st.search_seq = st.search_seq.wrapping_add(1);
        st.hover = -1;
        st.tracking_mouse = false;
        st.selected = 0;
        st.visible = false;
        (st.hwnd, st.edit_hwnd)
    }) else {
        return;
    };

    unsafe {
        KillTimer(hwnd, SEARCH_TIMER_ID);
        ShowWindow(hwnd, SW_HIDE);
        if GetWindowTextLengthW(edit_hwnd) > 0 {
            let empty = wide("");
            SetWindowTextW(edit_hwnd, empty.as_ptr());
            KillTimer(hwnd, SEARCH_TIMER_ID);
        }
    }
}

fn run_search(query: &str) {
    let q = query.trim();
    if q.is_empty() {
        with_app_mut(|st| {
            st.search_seq = st.search_seq.wrapping_add(1);
            st.pending_apps.clear();
            st.pending_query_lower.clear();
        });
        show_default_apps();
        return;
    }

    let q_lower = q.to_lowercase();

    let use_mini_index = mini_index::is_available();
    let Some((hwnd, seq, app_matches, sent_mini)) = with_app_mut(|st| {
        st.search_seq = st.search_seq.wrapping_add(1);
        let seq = st.search_seq;

        let mut matches = Vec::new();
        {
            let tokens: Vec<&str> = q_lower.split_whitespace().collect();
            for app in &st.apps {
                let mut score = score_app(&app.name_lower, &q_lower, &tokens);
                if score > 0 {
                    let c = st.launch_counts.get(&app.path_lower);
                    score += (c * 25).min(150);
                    let mut cloned = app.clone();
                    cloned.score = score;
                    matches.push(cloned);
                }
            }
        }
        matches.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.len().cmp(&b.name.len())));

        st.pending_apps = matches.clone();
        st.pending_query_lower = q_lower;
        if use_mini_index {
            st.mini_index.enqueue(
                seq,
                q.to_string(),
                st.user_profile_prefix.clone(),
                MAX_EVERYTHING_FETCH as usize,
            );
        }
        (st.hwnd, seq, matches, use_mini_index)
    }) else {
        return;
    };

    // Prefer MiniIndex Named Pipe when available; otherwise fall back to Everything IPC
    let sent = if sent_mini {
        true
    } else {
        send_query(hwnd, q, seq, MAX_EVERYTHING_FETCH)
    };

    let Some((ev_changed, already_replied)) = with_app_mut(|st| {
        let changed = st.everything_ok != sent;
        st.everything_ok = sent;
        let replied = st.last_ipc_reply_seq == seq;
        (changed, replied)
    }) else {
        return;
    };

    if ev_changed {
        sync_edit_width();
    }

    // Show instant app matches immediately if file backend hasn't replied yet.
    // Cap preview to 4 rows while waiting on file backend so the window expands smoothly instead of shrinking.
    if !already_replied && (!app_matches.is_empty() || !sent) {
        let cap = if sent { MAX_VISIBLE_ROWS / 2 } else { MAX_VISIBLE_ROWS };
        let preview: Vec<SearchItem> = app_matches.into_iter().take(cap).collect();
        apply_results(preview);
    }
}

fn launch_selected(open_folder: bool) {
    let Some((hwnd, item)) = with_app_mut(|st| {
        if st.selected >= st.results.len() {
            return None;
        }
        let item = st.results[st.selected].clone();
        st.launch_counts.increment_and_save(&item.path_lower);
        Some((st.hwnd, item))
    })
    .flatten() else {
        return;
    };

    hide_launcher();

    if item.kind != ResultKind::App {
        notify_run_count(hwnd, &item.path);
    }

    if open_folder {
        shell_reveal_in_explorer(&item.path);
    } else {
        let working_dir = if item.kind != ResultKind::Folder {
            Path::new(&item.path).parent().and_then(|p| p.to_str())
        } else {
            None
        };
        shell_open(&item.path, working_dir);
    }
}

fn show_item_menu(hwnd: HWND) {
    let Some(item) = with_app(|st| st.results.get(st.selected).cloned()).flatten() else {
        return;
    };
    let mut pt = POINT::default();
    let cmd = unsafe {
        GetCursorPos(&mut pt);
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING, IDM_ITEM_OPEN as usize, wide("Open").as_ptr());
        if item.kind != ResultKind::Folder {
            AppendMenuW(menu, MF_STRING, IDM_ITEM_RUNAS as usize, wide("Run as administrator").as_ptr());
        }
        AppendMenuW(menu, MF_STRING, IDM_ITEM_FOLDER as usize, wide("Open containing folder").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, IDM_ITEM_COPY as usize, wide("Copy path").as_ptr());
        let cmd = TrackPopupMenu(
            menu,
            0x0100 | TPM_RIGHTBUTTON, // TPM_RETURNCMD
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        ) as UINT;
        DestroyMenu(menu);
        cmd
    };
    match cmd {
        IDM_ITEM_OPEN => launch_selected(false),
        IDM_ITEM_RUNAS => {
            with_app_mut(|st| st.launch_counts.increment_and_save(&item.path_lower));
            hide_launcher();
            let dir = Path::new(&item.path).parent().and_then(|p| p.to_str());
            let w_dir = dir.map(wide);
            unsafe {
                ShellExecuteW(
                    null_mut(),
                    wide("runas").as_ptr(),
                    wide(&item.path).as_ptr(),
                    null(),
                    w_dir.as_ref().map(|d| d.as_ptr()).unwrap_or(null()),
                    1, // SW_SHOWNORMAL
                );
            }
        }
        IDM_ITEM_FOLDER => launch_selected(true),
        IDM_ITEM_COPY => copy_selected_path(),
        _ => {}
    }
}

fn copy_selected_path() {
    let Some((hwnd, path)) = with_app(|st| {
        st.results
            .get(st.selected)
            .map(|item| (st.hwnd, item.path.clone()))
    })
    .flatten() else {
        return;
    };
    copy_text_to_clipboard(hwnd, &path);
}

fn delete_previous_word(edit_hwnd: HWND) {
    let mut sel_start: u32 = 0;
    let mut sel_end: u32 = 0;
    unsafe {
        SendMessageW(
            edit_hwnd,
            EM_GETSEL,
            (&mut sel_start as *mut u32) as WPARAM,
            (&mut sel_end as *mut u32) as LPARAM,
        );
    }

    let empty = wide("");
    if sel_start != sel_end {
        unsafe {
            SendMessageW(edit_hwnd, EM_REPLACESEL, TRUE as WPARAM, empty.as_ptr() as LPARAM);
        }
        return;
    }

    if sel_start == 0 {
        return;
    }

    let len = unsafe { GetWindowTextLengthW(edit_hwnd) };
    if len <= 0 {
        return;
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let copied = unsafe { GetWindowTextW(edit_hwnd, buf.as_mut_ptr(), len + 1) } as usize;
    let pos = (sel_start as usize).min(copied);
    if pos == 0 {
        return;
    }

    let is_ws = |u: u16| char::from_u32(u as u32).is_some_and(char::is_whitespace);
    let mut start = pos - 1;
    while start > 0 && is_ws(buf[start]) {
        start -= 1;
    }
    while start > 0 && !is_ws(buf[start - 1]) {
        start -= 1;
    }

    unsafe {
        SendMessageW(edit_hwnd, EM_SETSEL, start as WPARAM, pos as LPARAM);
        SendMessageW(edit_hwnd, EM_REPLACESEL, TRUE as WPARAM, empty.as_ptr() as LPARAM);
    }
}

// --- Subclassed EDIT Window Procedure ---
unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let Some(prev_proc) = with_app(|st| st.prev_edit_proc).flatten() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        WM_KEYDOWN => match wparam {
            VK_ESCAPE => {
                hide_launcher();
                return 0;
            }
            VK_DOWN => {
                move_selection(1);
                return 0;
            }
            VK_UP => {
                move_selection(-1);
                return 0;
            }
            VK_TAB => {
                let delta = if is_key_down(VK_SHIFT) { -1 } else { 1 };
                move_selection(delta);
                return 0;
            }
            VK_RETURN => {
                launch_selected(is_key_down(VK_CONTROL));
                return 0;
            }
            VK_C if is_key_down(VK_CONTROL) && is_key_down(VK_SHIFT) => {
                copy_selected_path();
                return 0;
            }
            VK_BACK if is_key_down(VK_CONTROL) => {
                delete_previous_word(hwnd);
                return 0;
            }
            _ => {}
        },
        WM_ERASEBKGND => {
            if let Some(brush) = with_app(|st| st.search_brush.raw()) {
                let hdc = wparam as HDC;
                let mut rc = RECT::default();
                GetClientRect(hwnd, &mut rc);
                FillRect(hdc, &rc, brush);
                return 1;
            }
        }
        // Suppress system beep & control glyphs for keys we handle on WM_KEYDOWN
        WM_CHAR => {
            if matches!(wparam, 0x09 | 0x0A | 0x0D | 0x1B | 0x7F) {
                return 0;
            }
            if wparam == 0x03 && is_key_down(VK_SHIFT) {
                return 0;
            }
        }
        _ => {}
    }

    CallWindowProcW(Some(prev_proc), hwnd, msg, wparam, lparam)
}

fn move_selection(delta: isize) {
    let Some(hwnd) = with_app_mut(|st| {
        let len = st.results.len();
        if len == 0 {
            return null_mut();
        }
        st.selected = ((st.selected as isize + delta).rem_euclid(len as isize)) as usize;
        st.hwnd
    }) else {
        return;
    };
    if !hwnd.is_null() {
        unsafe {
            InvalidateRect(hwnd, null(), FALSE);
        }
    }
}

// --- Main Window Procedure ---
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let (taskbar_msg, toggle_msg) = with_app(|st| (st.taskbar_created_msg, st.toggle_msg)).unwrap_or((0, 0));
    if toggle_msg != 0 && msg == toggle_msg {
        if with_app(|st| st.visible).unwrap_or(false) {
            hide_launcher();
        } else {
            let apps = index_start_menu_apps();
            with_app_mut(|st| st.apps = apps);
            show_launcher();
        }
        return 0;
    }
    if taskbar_msg != 0 && msg == taskbar_msg {
        add_tray_icon(hwnd);
        return 0;
    }

    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_null() {
                let mut rc = RECT::default();
                GetClientRect(hwnd, &mut rc);
                let w = rc.right - rc.left;
                let h = rc.bottom - rc.top;
                with_app_mut(|st| {
                    st.renderer.paint(
                        hdc,
                        w,
                        h,
                        &st.metrics,
                        &st.fonts,
                        &st.results,
                        st.selected,
                        st.hover,
                        st.everything_ok,
                        &mut st.icons,
                    );
                });
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_CTLCOLOREDIT => {
            if let Some(brush) = with_app(|st| st.search_brush.raw()) {
                let hdc = wparam as HDC;
                SetTextColor(hdc, text_primary().colorref());
                SetBkColor(hdc, search_bg_color().colorref());
                return brush as LRESULT;
            }
        }
        WM_COPYDATA => {
            let reply = with_app_mut(|st| {
                let res = parse_reply(
                    lparam,
                    st.search_seq,
                    st.visible,
                    &st.pending_apps,
                    &st.pending_query_lower,
                    &st.user_profile_prefix,
                );
                if matches!(res, IpcReply::Results(_)) {
                    st.last_ipc_reply_seq = st.search_seq;
                }
                res
            });
            match reply {
                Some(IpcReply::Results(combined)) => {
                    apply_results(combined);
                    return 1;
                }
                Some(IpcReply::Stale) => return 1,
                Some(IpcReply::NotOurs) | None => {}
            }
        }
        WM_ICON_READY => {
            let should_repaint = with_app_mut(|st| st.icons.drain_ready() && st.visible).unwrap_or(false);
            if should_repaint {
                InvalidateRect(hwnd, null(), FALSE);
            }
            return 0;
        }
        WM_MINI_INDEX_READY => {
            let merged = with_app_mut(|st| {
                let (seq, files) = st.mini_index.take_ready()?;
                if seq != st.search_seq || !st.visible {
                    return None;
                }
                st.last_ipc_reply_seq = seq;
                Some(merge_apps_and_files(&st.pending_apps, files, MAX_VISIBLE_ROWS))
            })
            .flatten();
            if let Some(combined) = merged {
                apply_results(combined);
            }
            return 0;
        }
        WM_TIMER if wparam == SEARCH_TIMER_ID => {
            KillTimer(hwnd, SEARCH_TIMER_ID);
            let query = with_app(|st| {
                if st.visible {
                    Some(st.edit_hwnd)
                } else {
                    None
                }
            })
            .flatten()
            .map(get_window_text);
            if let Some(q) = query {
                run_search(&q);
            }
            return 0;
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as UINT;
            let code = ((wparam >> 16) & 0xFFFF) as UINT;
            let edit_change = with_app(|st| lparam as HWND == st.edit_hwnd && code == EN_CHANGE && st.visible)
                .unwrap_or(false);
            if edit_change {
                SetTimer(hwnd, SEARCH_TIMER_ID, SEARCH_DEBOUNCE_MS, null());
                return 0;
            }
            match id {
                IDM_OPEN => {
                    show_launcher();
                    return 0;
                }
                IDM_RELOAD => {
                    let apps = index_start_menu_apps();
                    let query = with_app_mut(|st| {
                        st.apps = apps;
                        if st.visible { Some(st.edit_hwnd) } else { None }
                    })
                    .flatten()
                    .map(get_window_text);
                    if let Some(q) = query {
                        run_search(&q);
                    }
                    return 0;
                }
                IDM_EXIT => {
                    DestroyWindow(hwnd);
                    return 0;
                }
                _ => {}
            }
        }
        WM_MOUSEMOVE => {
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let (changed, need_track) = with_app_mut(|st| {
                let idx = st.metrics.hit_test(y, st.results.len());
                let changed = idx != st.hover;
                st.hover = idx;
                let need_track = !st.tracking_mouse;
                st.tracking_mouse = true;
                (changed, need_track)
            })
            .unwrap_or((false, false));

            if need_track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as DWORD,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
            }
            if changed {
                InvalidateRect(hwnd, null(), FALSE);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            let changed = with_app_mut(|st| {
                st.tracking_mouse = false;
                let c = st.hover != -1;
                st.hover = -1;
                c
            })
            .unwrap_or(false);
            if changed {
                InvalidateRect(hwnd, null(), FALSE);
            }
            return 0;
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) == HTCLIENT {
                if let Some(cur) = with_app(|st| {
                    if st.hover >= 0 {
                        st.cursor_hand
                    } else {
                        st.cursor_arrow
                    }
                }) {
                    SetCursor(cur);
                    return TRUE as LRESULT;
                }
            }
        }
        WM_LBUTTONDOWN => {
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let clicked = with_app_mut(|st| {
                let idx = st.metrics.hit_test(y, st.results.len());
                if idx >= 0 {
                    st.selected = idx as usize;
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
            if clicked {
                launch_selected(is_key_down(VK_CONTROL));
            }
            return 0;
        }
        WM_RBUTTONUP => {
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let clicked = with_app_mut(|st| {
                let idx = st.metrics.hit_test(y, st.results.len());
                if idx >= 0 {
                    st.selected = idx as usize;
                    InvalidateRect(st.hwnd, null(), FALSE);
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
            if clicked {
                show_item_menu(hwnd);
            }
            return 0;
        }
        WM_ACTIVATE => {
            let active = (wparam & 0xFFFF) != WA_INACTIVE;
            let is_vis = with_app(|st| st.visible).unwrap_or(false);
            if !active && is_vis {
                hide_launcher();
            }
            return 0;
        }
        WM_TRAY => {
            let ev = (lparam & 0xFFFF) as UINT;
            if ev == WM_LBUTTONDBLCLK {
                show_launcher();
            } else if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            return 0;
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            return 0;
        }
        WM_ENDSESSION | WM_DESTROY => {
            cleanup_and_drop();
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let open = wide("Open (Alt + Space)");
    let reload = wide("Reload Apps");
    let exit = wide("Exit");
    AppendMenuW(menu, MF_STRING, IDM_OPEN as usize, open.as_ptr());
    AppendMenuW(menu, MF_STRING, IDM_RELOAD as usize, reload.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, IDM_EXIT as usize, exit.as_ptr());
    SetForegroundWindow(hwnd);
    TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
}
