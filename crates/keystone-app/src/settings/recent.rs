//! The recent models list: every model opened or saved, newest first,
//! pinned models before the others. At most [`MAX_UNPINNED`] unpinned
//! entries are kept (the oldest drop off); pinned entries never age out.
//! The same file opened again moves to the top (paths compare as the
//! operating system does: case-insensitively on Windows).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Unpinned entries kept.
pub const MAX_UNPINNED: usize = 30;
/// Entries in File › Open recent.
pub const MENU_ENTRIES: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentModel {
    pub path: PathBuf,
    /// The file name without its extension when it was last opened.
    pub name: String,
    /// When it was last opened or saved (seconds since 1970, UTC).
    pub last_opened: u64,
    #[serde(default)]
    pub pinned: bool,
}

impl RecentModel {
    /// The folder the file is in, as text.
    pub fn folder(&self) -> String {
        self.path.parent().map(|p| p.display().to_string()).unwrap_or_default()
    }

    pub fn exists(&self) -> bool {
        self.path.is_file()
    }
}

/// Seconds since 1970 now.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The path as the list keeps it: absolute, without `.` parts.
pub fn normalise(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// A key that is equal for two spellings of the same file.
pub fn key(path: &Path) -> String {
    let s = normalise(path).display().to_string();
    if cfg!(windows) { s.replace('/', "\\").to_lowercase() } else { s }
}

fn name_of(path: &Path) -> String {
    path.file_stem().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// Puts `path` at the top of `list` (opened or saved at `time`), keeping its pin.
pub fn touch(list: &mut Vec<RecentModel>, path: &Path, time: u64) {
    let k = key(path);
    let pinned = list.iter().any(|r| key(&r.path) == k && r.pinned);
    list.retain(|r| key(&r.path) != k);
    let path = normalise(path);
    list.insert(0, RecentModel { name: name_of(&path), path, last_opened: time, pinned });
    trim(list);
}

/// Drops the oldest unpinned entries beyond [`MAX_UNPINNED`].
pub fn trim(list: &mut Vec<RecentModel>) {
    sort(list);
    let mut unpinned = 0;
    list.retain(|r| {
        if r.pinned {
            return true;
        }
        unpinned += 1;
        unpinned <= MAX_UNPINNED
    });
}

/// Newest first (the order kept in the file; pins are applied by [`ordered`]).
fn sort(list: &mut [RecentModel]) {
    list.sort_by_key(|r| std::cmp::Reverse(r.last_opened));
}

/// The entries in display order: pinned first, then the others, each newest first.
pub fn ordered(list: &[RecentModel]) -> Vec<&RecentModel> {
    let mut v: Vec<&RecentModel> = list.iter().collect();
    v.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.last_opened.cmp(&a.last_opened)));
    v
}

/// Pins or unpins the entry of `path`.
pub fn set_pinned(list: &mut Vec<RecentModel>, path: &Path, pinned: bool) {
    let k = key(path);
    for r in list.iter_mut().filter(|r| key(&r.path) == k) {
        r.pinned = pinned;
    }
    trim(list);
}

/// Removes the entry of `path`.
pub fn remove(list: &mut Vec<RecentModel>, path: &Path) {
    let k = key(path);
    list.retain(|r| key(&r.path) != k);
}

/// File › Open recent › Clear list: removes every entry that is not pinned.
pub fn clear_unpinned(list: &mut Vec<RecentModel>) {
    list.retain(|r| r.pinned);
}

/// Replaces the path of a moved file (Locate…), keeping its pin.
pub fn relocate(list: &mut Vec<RecentModel>, old: &Path, new: &Path, time: u64) {
    let pinned = list.iter().any(|r| key(&r.path) == key(old) && r.pinned);
    remove(list, old);
    touch(list, new, time);
    if pinned {
        set_pinned(list, new, true);
    }
}

/// Entries whose name or folder contain every word of `query` (any case).
pub fn filter<'a>(list: &[&'a RecentModel], query: &str) -> Vec<&'a RecentModel> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    list.iter()
        .copied()
        .filter(|r| {
            let hay = format!("{} {}", r.name, r.path.display()).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect()
}

/// "just now", "5 minutes ago", "3 hours ago", "yesterday", "4 days ago",
/// then the date ("12 Oct 2026", UTC).
pub fn when(time: u64, now: u64) -> String {
    let age = now.saturating_sub(time);
    let plural = |n: u64, unit: &str| if n == 1 { format!("1 {unit} ago") } else { format!("{n} {unit}s ago") };
    match age {
        0..60 => "just now".into(),
        60..3600 => plural(age / 60, "minute"),
        3600..86_400 => plural(age / 3600, "hour"),
        86_400..172_800 => "yesterday".into(),
        172_800..604_800 => format!("{} days ago", age / 86_400),
        _ => date(time),
    }
}

/// The civil date of `time` (UTC) as "12 Oct 2026".
pub fn date(time: u64) -> String {
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = (time / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{day} {} {year}", MONTHS[(month - 1) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str) -> PathBuf {
        std::env::temp_dir().join("keystone-recent").join(format!("{name}.ksm"))
    }

    fn names(list: &[RecentModel]) -> Vec<String> {
        ordered(list).iter().map(|r| r.name.clone()).collect()
    }

    #[test]
    fn newest_first_and_reopening_moves_to_the_top() {
        let mut l = Vec::new();
        touch(&mut l, &p("a"), 10);
        touch(&mut l, &p("b"), 20);
        touch(&mut l, &p("c"), 30);
        assert_eq!(names(&l), ["c", "b", "a"]);
        touch(&mut l, &p("a"), 40);
        assert_eq!(names(&l), ["a", "c", "b"]);
        assert_eq!(l.len(), 3, "no duplicate");
        // Another spelling of the same file is the same entry.
        let dotted = std::env::temp_dir().join("keystone-recent").join(".").join("b.ksm");
        touch(&mut l, &dotted, 50);
        assert_eq!(l.len(), 3);
        assert_eq!(names(&l)[0], "b");
    }

    #[test]
    fn pinned_first_and_kept_when_reopened() {
        let mut l = Vec::new();
        for (k, n) in ["a", "b", "c"].iter().enumerate() {
            touch(&mut l, &p(n), k as u64);
        }
        set_pinned(&mut l, &p("a"), true);
        assert_eq!(names(&l), ["a", "c", "b"]);
        touch(&mut l, &p("a"), 100);
        assert!(l.iter().find(|r| r.name == "a").unwrap().pinned, "the pin stays");
        set_pinned(&mut l, &p("a"), false);
        touch(&mut l, &p("b"), 200);
        assert_eq!(names(&l), ["b", "a", "c"]);
    }

    #[test]
    fn the_list_is_limited_but_pins_never_age_out() {
        let mut l = Vec::new();
        touch(&mut l, &p("pinned"), 0);
        set_pinned(&mut l, &p("pinned"), true);
        for k in 0..(MAX_UNPINNED + 10) {
            touch(&mut l, &p(&format!("m{k}")), 1 + k as u64);
        }
        assert_eq!(l.len(), MAX_UNPINNED + 1);
        assert_eq!(names(&l)[0], "pinned");
        assert!(l.iter().any(|r| r.name == format!("m{}", MAX_UNPINNED + 9)), "the newest stays");
        assert!(!l.iter().any(|r| r.name == "m0"), "the oldest drops off");
    }

    #[test]
    fn remove_clear_relocate_and_filter() {
        let mut l = Vec::new();
        touch(&mut l, &p("tower"), 1);
        touch(&mut l, &p("hall"), 2);
        touch(&mut l, &p("bridge"), 3);
        set_pinned(&mut l, &p("tower"), true);
        remove(&mut l, &p("hall"));
        assert_eq!(names(&l), ["tower", "bridge"]);
        relocate(&mut l, &p("tower"), &p("tower-moved"), 9);
        assert_eq!(names(&l), ["tower-moved", "bridge"]);
        assert!(l[0].pinned || l.iter().find(|r| r.name == "tower-moved").unwrap().pinned);
        let all = ordered(&l);
        assert_eq!(filter(&all, "BRID").len(), 1);
        assert_eq!(filter(&all, "keystone-recent tower").len(), 1, "every word, also in the folder");
        assert_eq!(filter(&all, "").len(), 2);
        clear_unpinned(&mut l);
        assert_eq!(names(&l), ["tower-moved"]);
    }

    #[test]
    fn times_read_naturally() {
        let now = 1_792_141_200; // 2026-10-16 09:00 UTC
        assert_eq!(when(now - 5, now), "just now");
        assert_eq!(when(now - 60, now), "1 minute ago");
        assert_eq!(when(now - 3 * 3600, now), "3 hours ago");
        assert_eq!(when(now - 30 * 3600, now), "yesterday");
        assert_eq!(when(now - 4 * 86_400, now), "4 days ago");
        assert_eq!(when(now - 10 * 86_400, now), "6 Oct 2026");
        assert_eq!(date(0), "1 Jan 1970");
    }
}
