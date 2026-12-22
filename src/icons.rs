//! Arrow-free Shell icon extractor, Condvar-driven STA background worker, and FIFO-bounded cache.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::ptr::null_mut;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use crate::apps::{ResultKind, SearchItem};
use crate::win32::*;

const MAX_ICON_CACHE: usize = 200;

struct WorkerQueue {
    pending: VecDeque<String>,
    stop: bool,
}

/// Asynchronous STA icon loader backed by a `Condvar` (0% CPU / 0 wakeups while idle).
pub struct IconManager {
    cache: HashMap<String, Option<OwnedIcon>>,
    cache_order: VecDeque<String>,
    loading: HashSet<String>,
    folder_icon: Option<OwnedIcon>,

    queue: Arc<(Mutex<WorkerQueue>, Condvar)>,
    done: Arc<Mutex<Vec<(String, Option<OwnedIcon>)>>>,
    worker: Option<JoinHandle<()>>,
}

impl IconManager {
    pub fn new(notify_hwnd: HWND) -> Self {
        let folder_icon = extract_shell_icon("folder", true, true);
        let queue = Arc::new((
            Mutex::new(WorkerQueue {
                pending: VecDeque::new(),
                stop: false,
            }),
            Condvar::new(),
        ));
        let done = Arc::new(Mutex::new(Vec::<(String, Option<OwnedIcon>)>::new()));

        let q_worker = queue.clone();
        let d_worker = done.clone();
        let hwnd_raw = notify_hwnd as usize;

        let worker = thread::spawn(move || {
            let hr = unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED) };
            let com_ok = hr >= 0;

            loop {
                let next_path = {
                    let (lock, cvar) = &*q_worker;
                    let Ok(mut state) = lock.lock() else {
                        break;
                    };
                    while state.pending.is_empty() && !state.stop {
                        state = match cvar.wait(state) {
                            Ok(s) => s,
                            Err(_) => return,
                        };
                    }
                    if state.stop {
                        break;
                    }
                    state.pending.pop_front()
                };

                if let Some(path) = next_path {
                    let key = path.to_lowercase();
                    let icon = extract_shell_icon(&path, false, false);
                    if let Ok(mut out) = d_worker.lock() {
                        out.push((key, icon));
                    }
                    unsafe {
                        PostMessageW(hwnd_raw as HWND, WM_ICON_READY, 0, 0);
                    }
                }
            }

            if com_ok {
                unsafe { CoUninitialize() };
            }
        });

        Self {
            cache: HashMap::with_capacity(64),
            cache_order: VecDeque::with_capacity(64),
            loading: HashSet::new(),
            folder_icon,
            queue,
            done,
            worker: Some(worker),
        }
    }

    /// Look up (or lazily queue) an item's icon without ever blocking the paint thread on disk I/O.
    pub fn get_or_request(&mut self, item: &SearchItem) -> Option<HICON> {
        if item.kind == ResultKind::Folder {
            return self.folder_icon.as_ref().map(OwnedIcon::raw);
        }

        let ext = Path::new(&item.path)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .unwrap_or_default();

        let per_file = item.kind == ResultKind::App
            || matches!(
                ext.as_str(),
                "exe" | "lnk" | "ico" | "cur" | "url" | "scr" | "cpl" | "msc"
            );

        let cache_key = if per_file {
            item.path_lower.clone()
        } else if ext.is_empty() {
            "__noext__".to_string()
        } else {
            format!("ext:{ext}")
        };

        if let Some(entry) = self.cache.get(&cache_key) {
            return entry.as_ref().map(OwnedIcon::raw);
        }

        if !per_file {
            // Extension-only icon via SHGFI_USEFILEATTRIBUTES: instant, zero disk I/O
            let fake = if ext.is_empty() {
                "file".to_string()
            } else {
                format!("file.{ext}")
            };
            let icon = extract_shell_icon(&fake, false, true);
            let raw = icon.as_ref().map(OwnedIcon::raw);
            self.put_cache(cache_key, icon);
            return raw;
        }

        if self.loading.insert(cache_key) {
            let (lock, cvar) = &*self.queue;
            if let Ok(mut st) = lock.lock() {
                if !st.stop {
                    st.pending.push_back(item.path.clone());
                    cvar.notify_one();
                }
            }
        }
        None
    }

    /// Drain icons completed by the background STA worker into the UI cache.
    pub fn drain_ready(&mut self) -> bool {
        let ready: Vec<(String, Option<OwnedIcon>)> = self
            .done
            .lock()
            .map(|mut d| d.drain(..).collect())
            .unwrap_or_default();
        if ready.is_empty() {
            return false;
        }
        for (key, icon) in ready {
            self.loading.remove(&key);
            self.put_cache(key, icon);
        }
        true
    }

    fn put_cache(&mut self, key: String, icon: Option<OwnedIcon>) {
        if self.cache.contains_key(&key) {
            // Replacing drops the previous OwnedIcon automatically
            self.cache.insert(key, icon);
            return;
        }
        while self.cache_order.len() >= MAX_ICON_CACHE {
            if let Some(oldest) = self.cache_order.pop_front() {
                self.cache.remove(&oldest);
            }
        }
        self.cache_order.push_back(key.clone());
        self.cache.insert(key, icon);
    }

    pub fn shutdown(&mut self) {
        {
            let (lock, cvar) = &*self.queue;
            if let Ok(mut st) = lock.lock() {
                st.stop = true;
                st.pending.clear();
                cvar.notify_all();
            }
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        // Drain any icons completed right before shutdown so their OwnedIcons drop cleanly
        if let Ok(mut d) = self.done.lock() {
            d.clear();
        }
    }
}

impl Drop for IconManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct ResolvedShortcut {
    icon_location: Option<(String, i32)>,
    target_path: Option<String>,
}

/// Resolve a `.lnk` file using Unicode COM (`IShellLinkW` + `IPersistFile`) with env-var expansion.
fn resolve_shortcut(lnk_path: &str) -> ResolvedShortcut {
    let mut out = ResolvedShortcut {
        icon_location: None,
        target_path: None,
    };

    unsafe {
        let mut psl: *mut c_void = null_mut();
        if CoCreateInstance(
            &CLSID_SHELL_LINK,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ISHELL_LINK_W,
            &mut psl,
        ) != 0
            || psl.is_null()
        {
            return out;
        }
        let link = &*(psl as *const ComObject<IShellLinkWVtbl>);

        let mut ppf: *mut c_void = null_mut();
        if ((*link.vtbl).query_interface)(psl, &IID_IPERSIST_FILE, &mut ppf) == 0 && !ppf.is_null()
        {
            let pf = &*(ppf as *const ComObject<IPersistFileVtbl>);
            let wpath = wide(lnk_path);
            if ((*pf.vtbl).load)(ppf, wpath.as_ptr(), 0) == 0 {
                let mut buf = [0u16; 520];
                let mut icon_idx = 0i32;
                if ((*link.vtbl).get_icon_location)(psl, buf.as_mut_ptr(), buf.len() as i32, &mut icon_idx) == 0 {
                    let raw = from_wide_slice(&buf);
                    let expanded = expand_env(raw.trim().trim_matches('"'));
                    if !expanded.is_empty() && Path::new(&expanded).exists() {
                        out.icon_location = Some((expanded, icon_idx));
                    }
                }

                buf.fill(0);
                if ((*link.vtbl).get_path)(psl, buf.as_mut_ptr(), buf.len() as i32, null_mut(), 0) == 0 {
                    let raw = from_wide_slice(&buf);
                    let expanded = expand_env(raw.trim().trim_matches('"'));
                    if !expanded.is_empty() && Path::new(&expanded).exists() {
                        out.target_path = Some(expanded);
                    }
                }
            }
            ((*pf.vtbl).release)(ppf);
        }
        ((*link.vtbl).release)(psl);
    }

    out
}

/// Extract a specific icon index (including negative resource IDs) from an `.exe`, `.dll`, or `.ico`.
fn extract_icon_by_index(file_path: &str, icon_index: i32) -> Option<OwnedIcon> {
    let w = wide(file_path);
    let mut large: HICON = null_mut();
    let count = unsafe { ExtractIconExW(w.as_ptr(), icon_index, &mut large, null_mut(), 1) };
    if count > 0 && !large.is_null() {
        unsafe { OwnedIcon::from_raw(large) }
    } else {
        None
    }
}

/// Retrieve the clean system image-list icon without shortcut arrow overlays.
fn extract_via_sys_imagelist(path: &str, is_folder: bool, use_file_attrs: bool) -> Option<OwnedIcon> {
    let w = wide(path);
    let mut shfi: SHFILEINFOW = unsafe { zeroed() };
    let attrs = if is_folder {
        FILE_ATTRIBUTE_DIRECTORY
    } else {
        FILE_ATTRIBUTE_NORMAL
    };
    let mut flags = SHGFI_SYSICONINDEX | SHGFI_LARGEICON;
    if use_file_attrs {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }

    let res = unsafe {
        SHGetFileInfoW(
            w.as_ptr(),
            attrs,
            &mut shfi,
            size_of::<SHFILEINFOW>() as UINT,
            flags,
        )
    };
    if res == 0 || shfi.iIcon < 0 {
        return None;
    }

    unsafe {
        let mut piml: *mut c_void = null_mut();
        if sh_get_image_list(SHIL_LARGE, &IID_IIMAGE_LIST, &mut piml) != 0 || piml.is_null() {
            return None;
        }
        let iml = &*(piml as *const ComObject<IImageListVtbl>);
        let mut hicon: HICON = null_mut();
        let hr = ((*iml.vtbl).get_icon)(piml, shfi.iIcon, ILD_TRANSPARENT, &mut hicon);
        ((*iml.vtbl).release)(piml);
        if hr == 0 {
            OwnedIcon::from_raw(hicon)
        } else {
            None
        }
    }
}

/// Extract an icon for any file, folder, or `.lnk` shortcut without Windows shortcut arrow overlays.
pub fn extract_shell_icon(path: &str, is_folder: bool, use_file_attrs: bool) -> Option<OwnedIcon> {
    if !use_file_attrs && !is_folder && path.len() >= 4 && path[path.len() - 4..].eq_ignore_ascii_case(".lnk") {
        let resolved = resolve_shortcut(path);

        // 1. Exact icon location + index from shortcut (handles explorer.exe, shell32.dll, imageres.dll, custom .ico)
        if let Some((icon_file, icon_idx)) = resolved.icon_location {
            if let Some(ico) = extract_icon_by_index(&icon_file, icon_idx) {
                return Some(ico);
            }
            if let Some(ico) = extract_via_sys_imagelist(&icon_file, false, false) {
                return Some(ico);
            }
        }

        // 2. Shortcut target file or directory
        if let Some(target) = resolved.target_path {
            let target_is_dir = Path::new(&target).is_dir();
            if let Some(ico) = extract_via_sys_imagelist(&target, target_is_dir, false) {
                return Some(ico);
            }
        }
    }

    // 3. System image list (arrow-free even for unresolved shortcuts)
    if let Some(ico) = extract_via_sys_imagelist(path, is_folder, use_file_attrs) {
        return Some(ico);
    }

    // 4. Direct SHGFI_ICON fallback
    let w = wide(path);
    let mut shfi: SHFILEINFOW = unsafe { zeroed() };
    let attrs = if is_folder {
        FILE_ATTRIBUTE_DIRECTORY
    } else {
        FILE_ATTRIBUTE_NORMAL
    };
    let mut flags = SHGFI_ICON | SHGFI_LARGEICON;
    if use_file_attrs {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }
    let res = unsafe {
        SHGetFileInfoW(
            w.as_ptr(),
            attrs,
            &mut shfi,
            size_of::<SHFILEINFOW>() as UINT,
            flags,
        )
    };
    if res != 0 {
        unsafe { OwnedIcon::from_raw(shfi.hIcon) }
    } else {
        None
    }
}
