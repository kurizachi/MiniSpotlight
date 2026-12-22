//! Start Menu application indexing, UTF-8-safe scoring, and atomic launch-frequency persistence.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultKind {
    App,
    Folder,
    File,
}

#[derive(Clone, Debug)]
pub struct SearchItem {
    pub name: String,
    pub name_lower: String,
    pub path: String,
    pub path_lower: String,
    pub subtitle: String,
    pub kind: ResultKind,
    pub score: i32,
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn index_start_menu_apps() -> Vec<SearchItem> {
    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    let mut roots = Vec::with_capacity(2);

    if let Ok(pd) = std::env::var("ProgramData") {
        roots.push(PathBuf::from(pd).join("Microsoft\\Windows\\Start Menu"));
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        roots.push(PathBuf::from(ad).join("Microsoft\\Windows\\Start Menu"));
    }

    for root in roots {
        collect_shortcuts(&root, &mut seen, &mut apps);
    }

    apps.sort_by(|a, b| a.name_lower.cmp(&b.name_lower));
    apps
}

fn collect_shortcuts(dir: &Path, seen: &mut HashSet<String>, out: &mut Vec<SearchItem>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_shortcuts(&path, seen, out);
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|n| n.to_str()).filter(|n| !n.is_empty()) else {
            continue;
        };
        let lower = name.to_lowercase();
        if lower.contains("uninstall") || lower.contains("деінстал") || lower.contains("удалить") {
            continue;
        }
        if !seen.insert(lower.clone()) {
            continue;
        }
        let full_path = path.to_string_lossy().into_owned();
        let path_lower = full_path.to_lowercase();
        out.push(SearchItem {
            name: name.to_string(),
            name_lower: lower,
            path: full_path,
            path_lower,
            subtitle: "Application".to_string(),
            kind: ResultKind::App,
            score: 0,
        });
    }
}

/// Score an application name (already lowercased) against a lowercased query & whitespace tokens.
/// Fully UTF-8/Unicode safe (handles Cyrillic and multi-byte characters accurately).
pub fn score_app(name_lower: &str, q_lower: &str, tokens: &[&str]) -> i32 {
    if name_lower == q_lower {
        return 1200;
    }
    if name_lower.starts_with(q_lower) {
        return 1000;
    }
    // Prefix of any word inside the app name (e.g. "exp" -> "file explorer")
    if name_lower
        .split(|c: char| matches!(c, ' ' | '-' | '_' | '.'))
        .any(|w| !w.is_empty() && w.starts_with(q_lower))
    {
        return 900;
    }
    if tokens.len() > 1 && tokens.iter().all(|t| name_lower.contains(t)) {
        return 780;
    }

    let q_char_len = q_lower.chars().count();

    // Mid-word substring only for 3+ chars (e.g. "pad" -> "notepad"), avoiding 1-2 char noise
    if q_char_len >= 3 && name_lower.contains(q_lower) {
        return 700;
    }

    // Word-initials abbreviation match (e.g. "vsc" -> "visual studio code", "cm" -> "character map")
    if (2..=10).contains(&q_char_len) {
        let mut init_q = q_lower.chars().peekable();
        let mut prev = ' ';
        for ch in name_lower.chars() {
            if matches!(prev, ' ' | '-' | '_' | '.') && init_q.peek() == Some(&ch) {
                init_q.next();
                if init_q.peek().is_none() {
                    return 550 + (q_char_len as i32) * 35;
                }
            }
            prev = ch;
        }
    }
    0
}

/// Merge matched applications (always shown first!) with matched files/folders so neither
/// starves the other out of the visible list:
/// - Apps always sit at the top.
/// - Up to half of `max_rows` (4 of 8) are reserved for file/folder matches when available.
/// - Any unused slots on either side are given to the other side.
pub fn merge_apps_and_files(
    apps: &[SearchItem],
    files: Vec<SearchItem>,
    max_rows: usize,
) -> Vec<SearchItem> {
    let mut app_paths = HashSet::with_capacity(apps.len());
    for a in apps {
        app_paths.insert(a.path_lower.as_str());
    }

    let mut seen_files = HashSet::with_capacity(files.len());
    let mut unique_files = Vec::with_capacity(files.len().min(max_rows));
    for f in files {
        if app_paths.contains(f.path_lower.as_str()) {
            continue;
        }
        if seen_files.insert(f.path_lower.clone()) {
            unique_files.push(f);
            if unique_files.len() >= max_rows {
                break;
            }
        }
    }

    let reserved_for_files = unique_files.len().min(max_rows / 2);
    let app_cap = max_rows.saturating_sub(reserved_for_files);

    let mut combined = Vec::with_capacity(max_rows);
    let mut seen = HashSet::with_capacity(max_rows * 2);

    for app in apps.iter().take(app_cap) {
        if seen.insert(app.path_lower.clone()) {
            combined.push(app.clone());
        }
    }
    for file in unique_files {
        if combined.len() >= max_rows {
            break;
        }
        if seen.insert(file.path_lower.clone()) {
            combined.push(file);
        }
    }
    combined
}

/// Persistent launch-frequency tracker with serialized atomic saves.
pub struct LaunchCounts {
    counts: HashMap<String, i32>,
    path: PathBuf,
    save_lock: Arc<Mutex<()>>,
}

impl LaunchCounts {
    pub fn load(path: PathBuf) -> Self {
        let mut counts = HashMap::new();
        if let Ok(text) = fs::read_to_string(&path) {
            for line in text.lines() {
                if let Some((cnt_str, p)) = line.split_once('\t') {
                    if let Ok(v) = cnt_str.parse::<i32>() {
                        if v > 0 && !p.is_empty() {
                            counts.insert(p.to_lowercase(), v);
                        }
                    }
                }
            }
        }
        Self {
            counts,
            path,
            save_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    pub fn get(&self, path_lower: &str) -> i32 {
        *self.counts.get(path_lower).unwrap_or(&0)
    }

    pub fn increment_and_save(&mut self, path_lower: &str) {
        let entry = self.counts.entry(path_lower.to_string()).or_insert(0);
        *entry = entry.saturating_add(1);

        let mut buf = String::with_capacity(self.counts.len() * 48);
        for (k, v) in &self.counts {
            buf.push_str(&format!("{v}\t{k}\n"));
        }

        let path = self.path.clone();
        let lock = self.save_lock.clone();
        std::thread::spawn(move || {
            let _guard = lock.lock();
            let tmp = path.with_extension("txt.tmp");
            if fs::write(&tmp, buf).is_ok() {
                if fs::rename(&tmp, &path).is_err() {
                    let _ = fs::copy(&tmp, &path);
                    let _ = fs::remove_file(&tmp);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_exact_prefix_word_boundary_and_fuzzy() {
        assert_eq!(score_app("alacritty", "alacritty", &["alacritty"]), 1200);
        assert_eq!(score_app("alacritty", "ala", &["ala"]), 1000);
        assert_eq!(score_app("file explorer", "exp", &["exp"]), 900);
        assert_eq!(score_app("notepad", "pad", &["pad"]), 700);
        // 1-letter mid-word should NOT match ("calculator" does not start with 'a')
        assert_eq!(score_app("calculator", "a", &["a"]), 0);
        assert_eq!(
            score_app("visual studio code", "code visual", &["code", "visual"]),
            780
        );
        assert!(score_app("visual studio code", "vsc", &["vsc"]) >= 650);
        assert_eq!(score_app("calculator", "zzz", &["zzz"]), 0);
    }

    #[test]
    fn score_cyrillic_utf8_safe() {
        assert_eq!(score_app("блокнот тест", "тест", &["тест"]), 900);
        assert!(score_app("провідник файлів", "пф", &["пф"]) > 0);
    }

    #[test]
    fn merge_keeps_apps_first_and_reserves_slots_for_files() {
        let mk = |name: &str, kind: ResultKind| SearchItem {
            name: name.into(),
            name_lower: name.to_lowercase(),
            path: format!("C:\\{name}"),
            path_lower: format!("c:\\{}", name.to_lowercase()),
            subtitle: String::new(),
            kind,
            score: 100,
        };
        let apps: Vec<_> = (0..6).map(|i| mk(&format!("App{i}"), ResultKind::App)).collect();
        let files: Vec<_> = (0..6).map(|i| mk(&format!("File{i}"), ResultKind::File)).collect();
        let merged = merge_apps_and_files(&apps, files, 8);
        assert_eq!(merged.len(), 8);
        assert!(merged[..4].iter().all(|x| x.kind == ResultKind::App));
        assert!(merged[4..].iter().all(|x| x.kind == ResultKind::File));
    }
}
