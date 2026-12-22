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
    if let Some(idx) = name_lower.find(q_lower) {
        if let Some(prev) = name_lower[..idx].chars().next_back() {
            if matches!(prev, ' ' | '-' | '_' | '.') {
                return 900;
            }
        }
        return 750;
    }
    if tokens.len() > 1 && tokens.iter().all(|t| name_lower.contains(t)) {
        return 680;
    }

    // Subsequence fuzzy match for short abbreviations (e.g. "vsc", "tg", "експ")
    let q_char_len = q_lower.chars().count();
    if (2..=12).contains(&q_char_len) {
        // First check if query is a subsequence of word initials (e.g. "vsc" -> "visual studio code")
        let mut init_q = q_lower.chars().peekable();
        let mut prev = ' ';
        for ch in name_lower.chars() {
            if matches!(prev, ' ' | '-' | '_' | '.') && init_q.peek() == Some(&ch) {
                init_q.next();
                if init_q.peek().is_none() {
                    return 500 + (q_char_len as i32) * 35;
                }
            }
            prev = ch;
        }

        // General subsequence match with word-boundary bonus
        let mut q_chars = q_lower.chars().peekable();
        let mut hits = 0i32;
        let mut prev = ' ';
        for ch in name_lower.chars() {
            if q_chars.peek() == Some(&ch) {
                if matches!(prev, ' ' | '-' | '_' | '.') {
                    hits += 1;
                }
                q_chars.next();
                if q_chars.peek().is_none() {
                    return 500 + hits * 35;
                }
            }
            prev = ch;
        }
    }
    0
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
        assert_eq!(score_app("notepad", "pad", &["pad"]), 750);
        assert_eq!(
            score_app("visual studio code", "code visual", &["code", "visual"]),
            680
        );
        assert!(score_app("visual studio code", "vsc", &["vsc"]) >= 605);
        assert_eq!(score_app("calculator", "zzz", &["zzz"]), 0);
    }

    #[test]
    fn score_cyrillic_utf8_safe() {
        // Multi-byte UTF-8 boundary and char-count fuzzy length
        assert_eq!(score_app("блокнот тест", "тест", &["тест"]), 900);
        assert!(score_app("провідник файлів", "провфай", &["провфай"]) > 0);
    }
}
