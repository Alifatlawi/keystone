//! Matching and ranking of the command search: every word typed must be
//! found in an item's label or in its menu path (or folder), as the start
//! of the text, the start of a word, anywhere, or as letters in order
//! ("ldcmb" finds "Load combinations"). Labels count more than paths,
//! starts of words more than the middle, recently used commands come first
//! and disabled ones last among equals.

/// What a match counts, best first.
const LABEL_START: i32 = 100;
const LABEL_WORD: i32 = 80;
const LABEL_ANY: i32 = 60;
const PATH_WORD: i32 = 40;
const PATH_ANY: i32 = 30;
const LABEL_LETTERS: i32 = 25;
const PATH_LETTERS: i32 = 8;

/// One entry the search can find.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub label: String,
    /// Menu path ("Define › Loads"), the folder of a recent model, or what
    /// a window is.
    pub path: String,
    pub enabled: bool,
    /// Its name among the recently used commands (empty: never remembered).
    pub key: String,
    /// Added to the score (open windows rank a little higher).
    pub boost: i32,
}

/// Positions of the starts of words in `s` (after a space, a punctuation
/// mark or "›").
fn word_starts(s: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut prev_alnum = false;
    for (k, ch) in s.char_indices() {
        let alnum = ch.is_alphanumeric();
        if alnum && !prev_alnum {
            out.push(k);
        }
        prev_alnum = alnum;
    }
    out
}

/// The letters of `word` in order in `hay`: a score that favours letters
/// at word starts and runs of letters, or `None`.
fn letters(word: &str, hay: &str) -> Option<i32> {
    let starts = word_starts(hay);
    let mut score = 0;
    let mut chars = hay.char_indices().peekable();
    let mut last: Option<usize> = None;
    for w in word.chars() {
        let mut found = None;
        for (k, h) in chars.by_ref() {
            if h == w {
                found = Some(k);
                break;
            }
        }
        let k = found?;
        if starts.contains(&k) {
            score += 3;
        }
        if last.is_some_and(|l| hay[l..k].chars().count() == 1) {
            score += 2;
        }
        last = Some(k);
    }
    Some(score)
}

/// The score of one typed word against a lower-case label and path.
fn word_score(word: &str, label: &str, path: &str) -> Option<i32> {
    let in_words = |hay: &str| word_starts(hay).iter().any(|&k| hay[k..].starts_with(word));
    if label.starts_with(word) {
        Some(LABEL_START)
    } else if in_words(label) {
        Some(LABEL_WORD)
    } else if label.contains(word) {
        Some(LABEL_ANY)
    } else if in_words(path) {
        Some(PATH_WORD)
    } else if path.contains(word) {
        Some(PATH_ANY)
    } else if word.chars().count() >= 2 {
        letters(word, label).map(|s| LABEL_LETTERS + s.min(20)).or_else(|| letters(word, path).map(|s| PATH_LETTERS + s.min(10)))
    } else {
        None
    }
}

/// The score of `entry` for `query`, or `None` when a word is not found.
pub fn score(entry: &Entry, query: &str) -> Option<i32> {
    let label = entry.label.trim_end_matches('…').to_lowercase();
    let path = entry.path.to_lowercase();
    let q = query.trim().to_lowercase();
    let mut total = 0;
    for w in q.split_whitespace() {
        total += word_score(w, &label, &path)?;
    }
    if label == q {
        total += 100;
    } else if label.starts_with(&q) {
        total += 40;
    }
    // Shorter labels first among equals; disabled entries after enabled ones.
    total -= (label.chars().count() / 8) as i32;
    if !entry.enabled {
        total -= 25;
    }
    Some(total + entry.boost)
}

/// The bonus of a recently used command: the newest the most.
fn recent_bonus(entry: &Entry, recent: &[String]) -> i32 {
    if entry.key.is_empty() {
        return 0;
    }
    recent.iter().position(|r| *r == entry.key).map_or(0, |k| 40 - 3 * k as i32)
}

/// The entries found for `query`, best first, as indexes into `entries`.
/// With an empty query: the recently used commands (newest first), then
/// every other entry in its order.
pub fn rank(entries: &[Entry], query: &str, recent: &[String]) -> Vec<usize> {
    if query.trim().is_empty() {
        let mut first: Vec<(usize, usize)> = entries
            .iter()
            .enumerate()
            .filter_map(|(k, e)| (!e.key.is_empty()).then(|| recent.iter().position(|r| *r == e.key).map(|p| (p, k))).flatten())
            .collect();
        first.sort();
        let mut out: Vec<usize> = first.into_iter().map(|(_, k)| k).collect();
        let boosted = entries.iter().enumerate().filter(|(k, e)| e.boost > 0 && !out.contains(k)).map(|(k, _)| k).collect::<Vec<_>>();
        out.extend(boosted);
        let rest: Vec<usize> = (0..entries.len()).filter(|k| !out.contains(k)).collect();
        out.extend(rest);
        return out;
    }
    let mut found: Vec<(i32, usize)> = entries.iter().enumerate().filter_map(|(k, e)| score(e, query).map(|s| (s + recent_bonus(e, recent), k))).collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| entries[a.1].label.cmp(&entries[b.1].label)));
    found.into_iter().map(|(_, k)| k).collect()
}

/// Byte ranges of `label` that match the words of `query` (for highlighting):
/// the first occurrence of each word, or its letters in order.
pub fn highlights(label: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    let lower = label.to_lowercase();
    // Lower-casing can change byte lengths outside ASCII: highlight nothing then.
    if lower.len() != label.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for w in query.to_lowercase().split_whitespace() {
        if let Some(k) = lower.find(w) {
            out.push(k..k + w.len());
            continue;
        }
        let mut from = 0;
        let mut ranges = Vec::new();
        for ch in w.chars() {
            match lower[from..].find(ch) {
                Some(k) => {
                    let at = from + k;
                    ranges.push(at..at + ch.len_utf8());
                    from = at + ch.len_utf8();
                }
                None => {
                    ranges.clear();
                    break;
                }
            }
        }
        out.extend(ranges);
    }
    out.sort_by_key(|r| r.start);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(label: &str, path: &str) -> Entry {
        Entry { label: label.into(), path: path.into(), enabled: true, key: label.into(), boost: 0 }
    }

    fn labels<'a>(entries: &'a [Entry], query: &str, recent: &[String]) -> Vec<&'a str> {
        rank(entries, query, recent).into_iter().map(|k| entries[k].label.as_str()).collect()
    }

    fn sample() -> Vec<Entry> {
        vec![
            e("Load patterns…", "Define"),
            e("Load cases…", "Define"),
            e("Load combinations…", "Define"),
            e("Combination wizard…", "Define"),
            e("Frame loads…", "Assign › Frame"),
            e("Run analysis", "Analyze"),
            e("Save as…", "File"),
            e("Save", "File"),
            e("Select all", "Select"),
        ]
    }

    #[test]
    fn starts_of_labels_and_words_rank_first() {
        let s = sample();
        assert_eq!(labels(&s, "save", &[])[..2], ["Save", "Save as…"]);
        let combo = labels(&s, "comb", &[]);
        assert_eq!(combo[0], "Combination wizard…", "the label starts with it");
        assert_eq!(combo[1], "Load combinations…", "a word starts with it");
        assert_eq!(labels(&s, "run", &[])[0], "Run analysis");
    }

    #[test]
    fn every_word_must_match_label_or_path() {
        let s = sample();
        assert_eq!(labels(&s, "load def", &[]).len(), 3, "load in the label, def in the path");
        assert_eq!(labels(&s, "frame assign", &[]), ["Frame loads…"]);
        assert!(labels(&s, "zzz", &[]).is_empty());
        // Letters in order find abbreviations.
        assert_eq!(labels(&s, "ldcmb", &[])[0], "Load combinations…");
    }

    #[test]
    fn recently_used_first_and_disabled_last() {
        let mut s = sample();
        let recent = vec!["Load cases…".to_string(), "Select all".to_string()];
        assert_eq!(labels(&s, "", &recent)[..3], ["Load cases…", "Select all", "Load patterns…"]);
        assert_eq!(labels(&s, "load", &recent)[0], "Load cases…");
        s[0].enabled = false;
        let found = labels(&s, "load", &[]);
        assert_eq!(found[..3], ["Load cases…", "Load combinations…", "Load patterns…"], "the disabled one after the equal matches");
        assert_eq!(*found.last().unwrap(), "Frame loads…", "but still before weaker matches");
    }

    #[test]
    fn boosted_entries_follow_the_recent_ones() {
        let mut s = sample();
        s.push(Entry { label: "Frame sections".into(), path: "Open window".into(), enabled: true, key: String::new(), boost: 10 });
        let recent = vec!["Save".to_string()];
        assert_eq!(labels(&s, "", &recent)[..2], ["Save", "Frame sections"]);
        assert_eq!(labels(&s, "frame", &[])[0], "Frame sections", "an open window first");
    }

    #[test]
    fn highlights_cover_the_match() {
        assert_eq!(highlights("Load combinations…", "comb"), vec![5..9]);
        assert_eq!(highlights("Load combinations…", "ldc"), [0..1, 3..4, 5..6]);
        assert!(highlights("Load", "x").is_empty());
    }
}
