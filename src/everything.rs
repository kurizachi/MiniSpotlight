//! Native Everything 1.4 / 1.5 IPC v2 client (`WM_COPYDATA`) and result ranking.

use std::collections::HashSet;
use std::path::Path;
use std::ptr::null;

use crate::apps::{ResultKind, SearchItem};
use crate::theme::MAX_VISIBLE_ROWS;
use crate::win32::*;

const EVERYTHING_IPC_COPYDATA_QUERY2W: usize = 18;
const EVERYTHING_IPC_COPYDATA_INC_RUN_COUNTW: usize = 24;
const EVERYTHING_IPC_QUERY2_REQUEST_FULL_PATH_AND_NAME: u32 = 0x0000_0004;
const EVERYTHING_IPC_SORT_DATE_MODIFIED_DESCENDING: u32 = 14;
const EVERYTHING_IPC_FOLDER: u32 = 0x0000_0001;
const IPC_REPLY_TAG_MASK: u32 = 0x7000_0000;

pub const MAX_EVERYTHING_FETCH: u32 = 32;

const NOISY_PATH_MARKERS: &[&str] = &[
    "\\windows\\winsxs\\",
    "\\windows\\prefetch\\",
    "\\windows\\servicing\\",
    "\\windows\\installer\\",
    "\\$recycle.bin\\",
    "\\appdata\\local\\temp\\",
    "\\appdata\\local\\packages\\",
    "\\node_modules\\",
    "\\.git\\",
    "\\__pycache__\\",
];

/// Outcome of handling an incoming `WM_COPYDATA` message.
pub enum IpcReply {
    /// Not an Everything reply belonging to us; pass to `DefWindowProcW`.
    NotOurs,
    /// Valid Everything reply, but stale (superseded by newer query or hidden).
    Stale,
    /// Fresh merged results (may be empty — caller should still apply to clear stale rows).
    Results(Vec<SearchItem>),
}

pub fn find_everything_hwnd() -> HWND {
    let c1 = wide("EVERYTHING_TASKBAR_NOTIFICATION");
    let h = unsafe { FindWindowW(c1.as_ptr(), null()) };
    if !h.is_null() {
        return h;
    }
    let c2 = wide("EVERYTHING_TASKBAR_NOTIFICATION_(1.5a)");
    unsafe { FindWindowW(c2.as_ptr(), null()) }
}

pub fn is_everything_available() -> bool {
    !find_everything_hwnd().is_null()
}

fn reply_tag(seq: i32) -> u32 {
    IPC_REPLY_TAG_MASK | ((seq as u32) & 0x0FFF_FFFF)
}

/// Build the packed `EVERYTHING_IPC_QUERY2` wire payload (7 DWORDs + UTF-16LE NUL query).
fn build_query_payload(reply_hwnd_u32: u32, seq: i32, query: &str, max_results: u32) -> Vec<u8> {
    let q_wide = wide(query);
    let mut buf = Vec::with_capacity(28 + q_wide.len() * 2);
    // Win32 HWNDs are guaranteed 32-bit sign-extended values in user space;
    // Everything's IPC_QUERY2 protocol defines `reply_hwnd` as a 32-bit DWORD.
    buf.extend_from_slice(&reply_hwnd_u32.to_le_bytes());
    buf.extend_from_slice(&reply_tag(seq).to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // search_flags
    buf.extend_from_slice(&0u32.to_le_bytes()); // offset
    buf.extend_from_slice(&max_results.to_le_bytes());
    buf.extend_from_slice(&EVERYTHING_IPC_QUERY2_REQUEST_FULL_PATH_AND_NAME.to_le_bytes());
    buf.extend_from_slice(&EVERYTHING_IPC_SORT_DATE_MODIFIED_DESCENDING.to_le_bytes());
    for ch in q_wide {
        buf.extend_from_slice(&ch.to_le_bytes());
    }
    buf
}

/// Send an asynchronous Everything IPC v2 query.
/// Note: callers MUST NOT hold any mutable `RefCell` borrow across this call because
/// `SendMessageTimeoutW` can synchronously dispatch `WM_COPYDATA` replies.
pub fn send_query(reply_hwnd: HWND, query: &str, seq: i32, max_results: u32) -> bool {
    let ev = find_everything_hwnd();
    if ev.is_null() {
        return false;
    }

    let mut buf = build_query_payload(reply_hwnd as usize as u32, seq, query, max_results);
    let mut cds = COPYDATASTRUCT {
        dwData: EVERYTHING_IPC_COPYDATA_QUERY2W,
        cbData: buf.len() as DWORD,
        lpData: buf.as_mut_ptr().cast(),
    };
    let mut res = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            ev,
            WM_COPYDATA,
            reply_hwnd as WPARAM,
            (&mut cds as *mut COPYDATASTRUCT) as LPARAM,
            SMTO_ABORTIFHUNG,
            300,
            &mut res,
        )
    };
    sent != 0 && res != 0
}

pub fn notify_run_count(reply_hwnd: HWND, path: &str) {
    let ev = find_everything_hwnd();
    if ev.is_null() || path.is_empty() {
        return;
    }
    let mut w = wide(path);
    let mut cds = COPYDATASTRUCT {
        dwData: EVERYTHING_IPC_COPYDATA_INC_RUN_COUNTW,
        cbData: (w.len() * 2) as DWORD,
        lpData: w.as_mut_ptr().cast(),
    };
    let mut res = 0usize;
    unsafe {
        SendMessageTimeoutW(
            ev,
            WM_COPYDATA,
            reply_hwnd as WPARAM,
            (&mut cds as *mut COPYDATASTRUCT) as LPARAM,
            SMTO_ABORTIFHUNG,
            100,
            &mut res,
        );
    }
}

pub fn parse_reply(
    lparam: LPARAM,
    current_seq: i32,
    visible: bool,
    pending_apps: &[SearchItem],
    pending_query_lower: &str,
    user_profile_prefix: &str,
) -> IpcReply {
    if lparam == 0 {
        return IpcReply::NotOurs;
    }
    let cds = unsafe { &*(lparam as *const COPYDATASTRUCT) };
    let tag = cds.dwData as u32;
    if (tag & 0xF000_0000) != IPC_REPLY_TAG_MASK {
        return IpcReply::NotOurs;
    }
    if tag != reply_tag(current_seq) || !visible {
        return IpcReply::Stale;
    }

    let files = if cds.lpData.is_null() || cds.cbData < 20 {
        Vec::new()
    } else {
        let data = unsafe { core::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize) };
        parse_list2_bytes(data, pending_query_lower, user_profile_prefix)
    };

    let mut seen = HashSet::with_capacity(MAX_VISIBLE_ROWS * 2);
    let mut combined = Vec::with_capacity(MAX_VISIBLE_ROWS);

    for app in pending_apps {
        if combined.len() >= MAX_VISIBLE_ROWS {
            break;
        }
        if seen.insert(app.path_lower.clone()) {
            combined.push(app.clone());
        }
    }
    for file in files {
        if combined.len() >= MAX_VISIBLE_ROWS {
            break;
        }
        if seen.insert(file.path_lower.clone()) {
            combined.push(file);
        }
    }

    IpcReply::Results(combined)
}

fn read_u32_le(data: &[u8], off: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn parse_list2_bytes(
    data: &[u8],
    q_lower: &str,
    user_profile_prefix: &str,
) -> Vec<SearchItem> {
    if data.len() < 20 {
        return Vec::new();
    }
    let Some(num_items) = read_u32_le(data, 4).map(|v| v as usize) else {
        return Vec::new();
    };
    let Some(req_flags) = read_u32_le(data, 12) else {
        return Vec::new();
    };
    if num_items == 0 || (req_flags & EVERYTHING_IPC_QUERY2_REQUEST_FULL_PATH_AND_NAME) == 0 {
        return Vec::new();
    }
    let Some(table_end) = num_items.checked_mul(8).and_then(|n| n.checked_add(20)) else {
        return Vec::new();
    };
    if table_end > data.len() {
        return Vec::new();
    }

    let wants_noisy = q_lower.contains("winsxs")
        || q_lower.contains("temp")
        || q_lower.contains("node_modules")
        || q_lower.contains("recycle");

    let mut files = Vec::with_capacity(num_items.min(MAX_EVERYTHING_FETCH as usize));
    let mut utf16 = Vec::with_capacity(260);

    for i in 0..num_items {
        let off = 20 + i * 8;
        let (Some(flags), Some(data_off)) = (read_u32_le(data, off), read_u32_le(data, off + 4)) else {
            break;
        };
        let mut cursor = data_off as usize;
        if cursor < table_end || cursor + 4 > data.len() {
            continue;
        }

        // Skip NAME (bit 0) and PATH (bit 1) fields if Everything included them before FULL_PATH_AND_NAME
        if (req_flags & 1) != 0 {
            let Some(skip) = read_u32_le(data, cursor).map(|v| v as usize) else { continue };
            let Some(next) = skip.checked_add(1).and_then(|n| n.checked_mul(2)).and_then(|b| cursor.checked_add(4 + b)) else { continue };
            cursor = next;
            if cursor + 4 > data.len() { continue; }
        }
        if (req_flags & 2) != 0 {
            let Some(skip) = read_u32_le(data, cursor).map(|v| v as usize) else { continue };
            let Some(next) = skip.checked_add(1).and_then(|n| n.checked_mul(2)).and_then(|b| cursor.checked_add(4 + b)) else { continue };
            cursor = next;
            if cursor + 4 > data.len() { continue; }
        }

        let Some(char_len) = read_u32_le(data, cursor).map(|v| v as usize) else { continue };
        let text_start = cursor + 4;
        let Some(text_end) = char_len.checked_mul(2).and_then(|b| text_start.checked_add(b)) else { continue };
        if char_len == 0 || text_end > data.len() {
            continue;
        }

        utf16.clear();
        for chunk in data[text_start..text_end].chunks_exact(2) {
            utf16.push(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        let full_path = from_wide_slice(&utf16);
        if full_path.is_empty() {
            continue;
        }

        let is_dir = (flags & EVERYTHING_IPC_FOLDER) != 0;
        let name = Path::new(&full_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&full_path)
            .to_string();
        let name_lower = name.to_lowercase();
        let path_lower = full_path.to_lowercase();

        let mut score = if is_dir { 400 } else { 350 };
        score += (32i32 - i as i32).max(0);

        if !q_lower.is_empty() {
            let stem = if is_dir {
                name_lower.as_str()
            } else {
                Path::new(&name_lower)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&name_lower)
            };
            if name_lower == q_lower || stem == q_lower {
                score += 260;
            } else if name_lower.starts_with(q_lower) {
                score += 160;
            } else if name_lower.contains(q_lower) {
                score += 60;
            }
        }

        if !user_profile_prefix.is_empty() && path_lower.starts_with(user_profile_prefix) {
            score += 120;
            if path_lower.contains("\\desktop\\")
                || path_lower.contains("\\documents\\")
                || path_lower.contains("\\downloads\\")
            {
                score += 60;
            }
        }

        if !wants_noisy && NOISY_PATH_MARKERS.iter().any(|m| path_lower.contains(m)) {
            score -= 320;
        }

        files.push(SearchItem {
            name,
            name_lower,
            subtitle: full_path.clone(),
            path: full_path,
            path_lower,
            kind: if is_dir { ResultKind::Folder } else { ResultKind::File },
            score,
        });
    }

    files.sort_by(|a, b| b.score.cmp(&a.score));
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_payload_header_layout() {
        let p = build_query_payload(0x1234_5678, 7, "abc", 32);
        assert_eq!(p.len(), 28 + 4 * 2);
        assert_eq!(read_u32_le(&p, 0), Some(0x1234_5678));
        assert_eq!(read_u32_le(&p, 4), Some(IPC_REPLY_TAG_MASK | 7));
        assert_eq!(read_u32_le(&p, 16), Some(32));
        assert_eq!(read_u32_le(&p, 20), Some(EVERYTHING_IPC_QUERY2_REQUEST_FULL_PATH_AND_NAME));
        assert_eq!(read_u32_le(&p, 24), Some(EVERYTHING_IPC_SORT_DATE_MODIFIED_DESCENDING));
    }

    #[test]
    fn list2_parser_ranks_user_files_above_winsxs() {
        // Construct a synthetic EVERYTHING_IPC_LIST2 payload with 2 entries:
        // item 0: C:\Windows\WinSxS\foo.dll (noisy)
        // item 1: C:\Users\demo\Documents\foo.txt (user profile + documents)
        let s0 = wide(r"C:\Windows\WinSxS\foo.dll");
        let s1 = wide(r"C:\Users\demo\Documents\foo.txt");
        let len0 = (s0.len() - 1) as u32;
        let len1 = (s1.len() - 1) as u32;

        let table_end = 20 + 2 * 8;
        let off0 = table_end as u32;
        let off1 = off0 + 4 + (s0.len() as u32) * 2;

        let mut buf = Vec::new();
        buf.extend_from_slice(&2u32.to_le_bytes()); // totitems
        buf.extend_from_slice(&2u32.to_le_bytes()); // numitems
        buf.extend_from_slice(&0u32.to_le_bytes()); // offset
        buf.extend_from_slice(&EVERYTHING_IPC_QUERY2_REQUEST_FULL_PATH_AND_NAME.to_le_bytes());
        buf.extend_from_slice(&EVERYTHING_IPC_SORT_DATE_MODIFIED_DESCENDING.to_le_bytes());
        // item 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&off0.to_le_bytes());
        // item 1
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&off1.to_le_bytes());
        // data 0
        buf.extend_from_slice(&len0.to_le_bytes());
        for c in &s0 { buf.extend_from_slice(&c.to_le_bytes()); }
        // data 1
        buf.extend_from_slice(&len1.to_le_bytes());
        for c in &s1 { buf.extend_from_slice(&c.to_le_bytes()); }

        let items = parse_list2_bytes(&buf, "foo", r"c:\users\demo\");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "foo.txt");
        assert_eq!(items[1].name, "foo.dll");
        assert!(items[0].score > items[1].score + 300);
    }
}
