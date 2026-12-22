//! Async Named Pipe client for `MiniIndex` (`\\.\pipe\MiniIndex`).
//! Runs on a `Condvar`-driven background thread (0% CPU / 0 wakeups when idle).

use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use crate::apps::{ResultKind, SearchItem};
use crate::win32::*;

const PIPE_NAME: &str = r"\\.\pipe\MiniIndex";
const GENERIC_READ: DWORD = 0x8000_0000;
const GENERIC_WRITE: DWORD = 0x4000_0000;
const OPEN_EXISTING: DWORD = 3;
const ERROR_SEM_TIMEOUT: DWORD = 121;
const ERROR_PIPE_BUSY: DWORD = 231;
const ERROR_BROKEN_PIPE: DWORD = 109;
const ERROR_NO_DATA: DWORD = 232;
const ERROR_PIPE_NOT_CONNECTED: DWORD = 233;
const INVALID_HANDLE_VALUE: HANDLE = (-1isize) as HANDLE;

#[link(name = "kernel32")]
extern "system" {
    fn WaitNamedPipeW(lpNamedPipeName: *const WCHAR, nTimeOut: DWORD) -> BOOL;
    fn CreateFileW(
        lpFileName: *const WCHAR,
        dwDesiredAccess: DWORD,
        dwShareMode: DWORD,
        lpSecurityAttributes: *mut c_void,
        dwCreationDisposition: DWORD,
        dwFlagsAndAttributes: DWORD,
        hTemplateFile: HANDLE,
    ) -> HANDLE;
    fn WriteFile(
        hFile: HANDLE,
        lpBuffer: *const c_void,
        nNumberOfBytesToWrite: DWORD,
        lpNumberOfBytesWritten: *mut DWORD,
        lpOverlapped: *mut c_void,
    ) -> BOOL;
    fn ReadFile(
        hFile: HANDLE,
        lpBuffer: *mut c_void,
        nNumberOfBytesToRead: DWORD,
        lpNumberOfBytesRead: *mut DWORD,
        lpOverlapped: *mut c_void,
    ) -> BOOL;
}

/// Instant non-blocking check whether `MiniIndex` Named Pipe server is listening.
pub fn is_available() -> bool {
    let pipe_w = wide(PIPE_NAME);
    unsafe {
        if WaitNamedPipeW(pipe_w.as_ptr(), 0) != FALSE {
            return true;
        }
        GetLastError() == ERROR_SEM_TIMEOUT
    }
}

/// Send a single query to `MiniIndex` over Named Pipe and parse `<D|F>\t<score>\t<path>\n`.
fn query_pipe(query: &str, max_results: usize, user_profile_lower: &str) -> Option<Vec<SearchItem>> {
    let pipe_w = wide(PIPE_NAME);
    let mut handle = INVALID_HANDLE_VALUE;
    for _ in 0..3 {
        handle = unsafe {
            CreateFileW(
                pipe_w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null_mut(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
            break;
        }
        if unsafe { GetLastError() } != ERROR_PIPE_BUSY {
            return None;
        }
        unsafe {
            WaitNamedPipeW(pipe_w.as_ptr(), 100);
        }
    }
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return None;
    }

    let req = format!("{max_results}\t{user_profile_lower}\t{query}\n");
    let req_bytes = req.as_bytes();
    let mut written_total = 0usize;
    while written_total < req_bytes.len() {
        let mut written: DWORD = 0;
        let ok = unsafe {
            WriteFile(
                handle,
                req_bytes[written_total..].as_ptr().cast(),
                (req_bytes.len() - written_total) as DWORD,
                &mut written,
                null_mut(),
            )
        };
        if ok == FALSE || written == 0 {
            unsafe { CloseHandle(handle) };
            return None;
        }
        written_total += written as usize;
    }

    let mut resp = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    loop {
        let mut read: DWORD = 0;
        let ok = unsafe {
            ReadFile(
                handle,
                chunk.as_mut_ptr().cast(),
                chunk.len() as DWORD,
                &mut read,
                null_mut(),
            )
        };
        if ok == FALSE {
            let err = unsafe { GetLastError() };
            // Server reuses the pipe via DisconnectNamedPipe, which signals EOF as
            // ERROR_PIPE_NOT_CONNECTED (233) or ERROR_BROKEN_PIPE (109) / ERROR_NO_DATA (232).
            if matches!(err, ERROR_BROKEN_PIPE | ERROR_PIPE_NOT_CONNECTED | ERROR_NO_DATA) {
                break;
            }
            unsafe { CloseHandle(handle) };
            return None;
        }
        if read == 0 {
            break;
        }
        resp.extend_from_slice(&chunk[..read as usize]);
    }
    unsafe { CloseHandle(handle) };

    let text = String::from_utf8_lossy(&resp);
    let mut items = Vec::new();
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let Some(kind_s) = parts.next() else { continue };
        let Some(score_s) = parts.next() else { continue };
        let Some(full_path) = parts.next() else { continue };
        if full_path.is_empty() {
            continue;
        }
        let is_dir = kind_s == "D";
        let score = score_s.parse::<i32>().unwrap_or(0);
        let name = Path::new(full_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(full_path)
            .to_string();
        items.push(SearchItem {
            name_lower: name.to_lowercase(),
            name,
            path_lower: full_path.to_lowercase(),
            subtitle: full_path.to_string(),
            path: full_path.to_string(),
            kind: if is_dir {
                ResultKind::Folder
            } else {
                ResultKind::File
            },
            score,
        });
    }
    Some(items)
}

struct PendingReq {
    req: Option<(i32, String, String, usize)>,
    stop: bool,
}

pub struct MiniIndexWorker {
    queue: Arc<(Mutex<PendingReq>, Condvar)>,
    done: Arc<Mutex<Option<(i32, Vec<SearchItem>)>>>,
    worker: Option<JoinHandle<()>>,
}

impl MiniIndexWorker {
    pub fn new(notify_hwnd: HWND) -> Self {
        let queue = Arc::new((
            Mutex::new(PendingReq {
                req: None,
                stop: false,
            }),
            Condvar::new(),
        ));
        let done = Arc::new(Mutex::new(None));

        let q_w = queue.clone();
        let d_w = done.clone();
        let hwnd_raw = notify_hwnd as usize;

        let worker = thread::spawn(move || loop {
            let next = {
                let (lock, cvar) = &*q_w;
                let Ok(mut st) = lock.lock() else {
                    break;
                };
                while st.req.is_none() && !st.stop {
                    st = match cvar.wait(st) {
                        Ok(s) => s,
                        Err(_) => return,
                    };
                }
                if st.stop {
                    break;
                }
                st.req.take()
            };

            if let Some((seq, query, user_profile_lower, max_results)) = next {
                // Always post WM_MINI_INDEX_READY (even if pipe fails mid-query) so UI never
                // stays stuck showing stale default apps when there are 0 matches!
                let items = query_pipe(&query, max_results, &user_profile_lower).unwrap_or_default();
                if let Ok(mut out) = d_w.lock() {
                    *out = Some((seq, items));
                }
                unsafe {
                    PostMessageW(hwnd_raw as HWND, WM_MINI_INDEX_READY, 0, 0);
                }
            }
        });

        Self {
            queue,
            done,
            worker: Some(worker),
        }
    }

    /// Submit a query (coalescing any older pending query so rapid typing stays snappy).
    pub fn enqueue(&self, seq: i32, query: String, user_profile_lower: String, max_results: usize) {
        let (lock, cvar) = &*self.queue;
        if let Ok(mut st) = lock.lock() {
            if !st.stop {
                st.req = Some((seq, query, user_profile_lower, max_results));
                cvar.notify_one();
            }
        }
    }

    pub fn take_ready(&self) -> Option<(i32, Vec<SearchItem>)> {
        self.done.lock().ok().and_then(|mut d| d.take())
    }

    pub fn shutdown(&mut self) {
        {
            let (lock, cvar) = &*self.queue;
            if let Ok(mut st) = lock.lock() {
                st.stop = true;
                st.req = None;
                cvar.notify_all();
            }
        }
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

impl Drop for MiniIndexWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_pipe_returns_files_and_folders_when_daemon_running() {
        if !is_available() {
            return;
        }
        let items = query_pipe("downloads", 10, "")
            .expect("query_pipe returned None despite live MiniIndex pipe");
        assert!(!items.is_empty(), "expected non-empty results for 'downloads'");
        assert!(
            items.iter().any(|i| i.kind == ResultKind::Folder),
            "expected at least one Folder hit for 'downloads'"
        );
    }
}
