//! The section library: built-in tables plus the tables in the user's
//! section library folder, with search and filters.

use super::format::{self, Parsed};
use super::names::{self, Parametric};
use super::{Origin, SectionEntry, SectionTable, ShapeKind};
use keystone_core::units::LengthUnit;
use std::path::{Path, PathBuf};

/// One type-ahead suggestion for a typed section name ([`Library::suggest`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Suggestion {
    /// An entry of an installed table.
    Entry(EntryRef),
    /// A shape built from the name itself.
    Parametric(Parametric),
}

/// Built-in tables: (identifier, text), embedded from `data/sections/`.
///
/// Only tables whose licence clearly allows redistribution in a commercial
/// program are embedded (see `data/SOURCES.md`). Producer and standards
/// tables (AISC, European EN 10365 / EN 10210 / EN 10219 profiles) are not:
/// users import them into their own library folder.
pub const BUILT_IN: &[(&str, &str)] = &[(
    "keystone-bars",
    include_str!("../../../../data/sections/bars/keystone-bars.csv"),
)];

/// The built-in tables, parsed.
pub fn built_in_tables() -> Vec<SectionTable> {
    BUILT_IN
        .iter()
        .map(|(id, text)| {
            let mut t = format::parse(text, id, None)
                .unwrap_or_else(|e| panic!("built-in table {id}: {e}"))
                .table;
            t.meta.origin = Origin::BuiltIn;
            t
        })
        .collect()
}

/// The user's section library folder: `KEYSTONE_SECTION_LIBRARY` if set,
/// else the folder the user chose in the library window (remembered by
/// [`remember_user_library_dir`]), else [`default_user_library_dir`].
pub fn user_library_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("KEYSTONE_SECTION_LIBRARY").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(d));
    }
    folder_choice_file()
        .and_then(|f| read_folder_choice(&f))
        .or_else(default_user_library_dir)
}

/// True when `KEYSTONE_SECTION_LIBRARY` decides the folder (a choice made in
/// the window would not apply).
pub fn library_dir_from_environment() -> bool {
    std::env::var_os("KEYSTONE_SECTION_LIBRARY").is_some_and(|v| !v.is_empty())
}

/// The file that remembers a section library folder chosen by the user:
/// `section-library-folder.txt` next to the default folder.
pub fn folder_choice_file() -> Option<PathBuf> {
    default_user_library_dir().and_then(|d| d.parent().map(|p| p.join("section-library-folder.txt")))
}

/// The folder named in a choice file (first line), if any.
pub fn read_folder_choice(file: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(file).ok()?;
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

/// Writes (`Some`) or removes (`None`) a folder choice file.
pub fn write_folder_choice(file: &Path, dir: Option<&Path>) -> std::io::Result<()> {
    match dir {
        Some(d) => {
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(file, format!("{}\n", d.display()))
        }
        None => match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// Remembers `dir` as the section library folder (`None`: back to the default).
pub fn remember_user_library_dir(dir: Option<&Path>) -> std::io::Result<()> {
    let file = folder_choice_file()
        .ok_or_else(|| std::io::Error::other("no application data folder (HOME / APPDATA not set)"))?;
    write_folder_choice(&file, dir)
}

/// The default section library folder:
/// `~/Library/Application Support/Keystone/Sections` on macOS and iPadOS,
/// `%APPDATA%\Keystone\Sections` on Windows and
/// `$XDG_DATA_HOME/keystone/sections` (or `~/.local/share/…`) elsewhere.
pub fn default_user_library_dir() -> Option<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(any(target_os = "macos", target_os = "ios")) {
        var("HOME").map(|h| h.join("Library/Application Support/Keystone/Sections"))
    } else if cfg!(windows) {
        var("APPDATA")
            .or_else(|| var("LOCALAPPDATA"))
            .map(|d| d.join("Keystone").join("Sections"))
    } else {
        var("XDG_DATA_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".local/share")))
            .map(|d| d.join("keystone/sections"))
    }
}

/// A file name for a table id: letters, digits, `-` and `_` kept, the rest `-`.
pub fn file_stem_for(id: &str) -> String {
    let s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "sections".into() } else { s }
}

/// Saves `table` in the Keystone format as `<dir>/<id>.csv`, creating the
/// folder; an existing file of that name is replaced. Returns the path.
pub fn save_table(dir: &Path, table: &SectionTable) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}.csv", file_stem_for(&table.meta.id)));
    let tmp = path.with_extension("csv.tmp");
    std::fs::write(&tmp, format::write(table))?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// One entry of the library: (table index, entry index).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntryRef {
    pub table: usize,
    pub entry: usize,
}

/// Search criteria; empty fields match everything.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    /// Words that must all appear in the name or series (case, spaces and
    /// `x`/`×` ignored: "w14 x 90" finds "W14X90", "ipe 300" finds "IPE 300").
    pub text: String,
    pub table: Option<usize>,
    pub series: Option<String>,
    pub kind: Option<ShapeKind>,
    /// Overall depth range, m.
    pub depth: (Option<f64>, Option<f64>),
    /// Mass per length range (tabulated, else estimated), kg/m.
    pub mass: (Option<f64>, Option<f64>),
}

fn normalise(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| {
            if c == '×' {
                'X'
            } else {
                c.to_ascii_uppercase()
            }
        })
        .collect()
}

fn in_range(v: f64, (lo, hi): (Option<f64>, Option<f64>)) -> bool {
    lo.is_none_or(|lo| v >= lo * (1.0 - 1e-9)) && hi.is_none_or(|hi| v <= hi * (1.0 + 1e-9))
}

impl Query {
    pub fn matches(&self, e: &SectionEntry) -> bool {
        if self.kind.is_some_and(|k| k != e.kind()) {
            return false;
        }
        if self
            .series
            .as_ref()
            .is_some_and(|s| !s.eq_ignore_ascii_case(&e.series))
        {
            return false;
        }
        if !in_range(e.depth(), self.depth) || !in_range(e.mass_per_length(), self.mass) {
            return false;
        }
        let words: Vec<String> = self
            .text
            .split_whitespace()
            .map(normalise)
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            return true;
        }
        let hay = format!("{} {}", normalise(&e.name), normalise(&e.series));
        // "W14 X 90" splits into "W14", "X", "90": also try the words joined.
        words.iter().all(|w| hay.contains(w.as_str())) || hay.contains(&words.concat())
    }

    /// True when the name contains the search words joined together ("fl 100
    /// x 10" in "FL 100x10"): such entries are preferred over ones that only
    /// contain each word somewhere ("FL 100x12" contains "10" too).
    fn matches_joined(&self, e: &SectionEntry) -> bool {
        let words: Vec<String> = self.text.split_whitespace().map(normalise).collect();
        words.len() > 1 && normalise(&e.name).contains(&words.concat())
    }
}

/// Built-in and user tables.
#[derive(Debug, Clone, Default)]
pub struct Library {
    pub tables: Vec<SectionTable>,
    /// Problems met while loading (unreadable files, skipped rows).
    pub warnings: Vec<String>,
}

impl Library {
    /// The built-in tables only.
    pub fn built_in() -> Self {
        Self {
            tables: built_in_tables(),
            warnings: Vec::new(),
        }
    }

    /// The built-in tables plus every `*.csv` table in `dir` (if it exists).
    pub fn with_dir(dir: Option<&Path>) -> Self {
        let mut lib = Self::built_in();
        if let Some(d) = dir {
            lib.load_dir(d);
        }
        lib
    }

    /// Adds the `*.csv` tables of `dir`, in file-name order. Files that cannot
    /// be read are reported in `warnings`, as are skipped rows.
    pub fn load_dir(&mut self, dir: &Path) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        let mut files: Vec<PathBuf> = read
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("csv")))
            .collect();
        files.sort();
        for f in files {
            match format::parse_file(&f) {
                Ok(p) => self.add(p),
                Err(e) => self.warnings.push(e),
            }
        }
    }

    /// Adds a parsed table, noting skipped rows in `warnings`.
    pub fn add(&mut self, parsed: Parsed) {
        if !parsed.skipped.is_empty() {
            let (line, why) = &parsed.skipped[0];
            self.warnings.push(format!(
                "{}: {} rows skipped (first: line {line}: {why})",
                parsed.table.meta.display_name(),
                parsed.skipped.len()
            ));
        }
        self.tables.push(parsed.table);
    }

    pub fn len(&self) -> usize {
        self.tables.iter().map(|t| t.entries.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn entry(&self, r: EntryRef) -> &SectionEntry {
        &self.tables[r.table].entries[r.entry]
    }

    /// Entries matching `q`, in table and file order. When some names contain
    /// the search words joined together, only those are returned.
    pub fn search(&self, q: &Query) -> Vec<EntryRef> {
        let mut out = Vec::new();
        for (ti, t) in self.tables.iter().enumerate() {
            if q.table.is_some_and(|x| x != ti) {
                continue;
            }
            for (ei, e) in t.entries.iter().enumerate() {
                if q.matches(e) {
                    out.push(EntryRef {
                        table: ti,
                        entry: ei,
                    });
                }
            }
        }
        if out.iter().any(|&r| q.matches_joined(self.entry(r))) {
            out.retain(|&r| q.matches_joined(self.entry(r)));
        }
        out
    }

    /// Distinct series (in first-seen order) of one table or of all.
    pub fn series(&self, table: Option<usize>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (ti, t) in self.tables.iter().enumerate() {
            if table.is_some_and(|x| x != ti) {
                continue;
            }
            for e in &t.entries {
                if !out.iter().any(|s| s.eq_ignore_ascii_case(&e.series)) {
                    out.push(e.series.clone());
                }
            }
        }
        out
    }

    /// Shape families present in one table or in all.
    pub fn kinds(&self, table: Option<usize>) -> Vec<ShapeKind> {
        let mut out: Vec<ShapeKind> = self
            .tables
            .iter()
            .enumerate()
            .filter(|(ti, _)| table.is_none_or(|x| x == *ti))
            .flat_map(|(_, t)| t.entries.iter().map(SectionEntry::kind))
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// True when a table other than the built-in ones is loaded.
    pub fn has_user_tables(&self) -> bool {
        self.tables.iter().any(|t| t.meta.origin != Origin::BuiltIn)
    }

    /// Type-ahead for a section name typed by the user (RFEM-style "IPE 240"
    /// in the name field): entries whose name matches, the same name (spaces,
    /// case and `x`/`×` ignored) first, then the parametric shape the name
    /// describes ([`names::parse_parametric`], dimensions in `unit`) unless a
    /// table entry already has that name. At most `limit` suggestions.
    pub fn suggest(&self, text: &str, unit: LengthUnit, limit: usize) -> Vec<Suggestion> {
        let text = text.trim();
        if text.is_empty() || limit == 0 {
            return Vec::new();
        }
        let typed = normalise(text);
        let q = Query {
            text: text.to_string(),
            ..Query::default()
        };
        let mut hits = self.search(&q);
        // Exact names first (stable within each group).
        hits.sort_by_key(|&r| normalise(&self.entry(r).name) != typed);
        let mut out: Vec<Suggestion> = Vec::new();
        let parametric = names::parse_parametric(text, unit).filter(|p| {
            let n = normalise(&p.name);
            !self.tables.iter().flat_map(|t| &t.entries).any(|e| normalise(&e.name) == n)
        });
        let exact_entry = hits.first().is_some_and(|&r| normalise(&self.entry(r).name) == typed);
        if let Some(p) = parametric.clone().filter(|_| !exact_entry) {
            out.push(Suggestion::Parametric(p));
        }
        out.extend(hits.into_iter().map(Suggestion::Entry));
        if exact_entry {
            if let Some(p) = parametric {
                out.push(Suggestion::Parametric(p));
            }
        }
        out.truncate(limit);
        out
    }

    /// First entry with this exact name (case-insensitive), any table.
    pub fn find(&self, name: &str) -> Option<EntryRef> {
        self.tables.iter().enumerate().find_map(|(ti, t)| {
            t.entries
                .iter()
                .position(|e| e.name.eq_ignore_ascii_case(name))
                .map(|ei| EntryRef {
                    table: ti,
                    entry: ei,
                })
        })
    }
}
