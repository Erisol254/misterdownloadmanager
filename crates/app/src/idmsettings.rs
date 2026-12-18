//! Options → Export / Import settings → Import from IDM: Internet Download Manager's settings
//! brought over, for people moving from it. Nothing of IDM's is run, opened or copied but the
//! person's own settings, as Windows keeps them: the key IDM's FAQ ("I plan to reinstall my
//! system or change computer...") says to export, `HKEY_CURRENT_USER\Software\DownloadManager`.
//! They come either from a `.reg` file of that key (`reg export`, or Registry Editor's
//! File → Export), on any system, or, on Windows, straight from the registry
//! (`win32::idm_settings`, which exports it the same way).
//!
//! What is read, by the names public guides and scripts give the values (never learned from
//! IDM's program): the main download folder (`LocalPathW`, `LocalPath`), the file types taken
//! over (`Extensions`) and the sites never taken over (`ExceptionServers`), both added to MDM's
//! own lists (MDM's longer list of types stays whole: nothing it takes is dropped), the
//! connections per download (`MaxConnectionsNumber`, which IDM writes only once changed),
//! watching the clipboard (`MonitorUrlClipboard`), and each category (`FoldersTree\<name>`:
//! `mask`, `pathW` / `path`, `forSiteOnly`, `sites`).
//!
//! Reading is never applying: [`incoming`] makes the settings MDM would have with them, as an
//! import of MDM's own settings would bring them (`settingsio::Incoming`), and the same review
//! lists each change, to tick or not, before anything is made.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::model::{BuiltinEdit, Category, CustomCategory};
use crate::settings::Settings;

/// The key IDM keeps its settings in, under HKEY_CURRENT_USER (read on Windows only: win32.rs).
#[cfg_attr(not(windows), allow(dead_code))]
pub const KEY: &str = r"Software\DownloadManager";
/// The largest `.reg` file read: the key also holds IDM's download list, a key per download, so
/// a long list makes a file of some megabytes (UTF-16, two bytes a letter).
pub const MAX_BYTES: u64 = 64 << 20;

/// A value as a `.reg` file writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegValue {
    /// `"text"` (REG_SZ), or `hex(2):` / `hex(1):` text.
    Text(String),
    /// `dword:0000001e`.
    Dword(u32),
    /// `hex:...` or `hex(n):...` bytes of another kind (IDM writes its folders as UTF-16 bytes).
    Bytes(Vec<u8>),
}

impl RegValue {
    /// As text: a text as it is, bytes as the UTF-16 text they hold (to the first NUL).
    fn text(&self) -> Option<String> {
        match self {
            RegValue::Text(t) => Some(t.clone()),
            RegValue::Bytes(b) => Some(utf16_until_nul(b)),
            RegValue::Dword(_) => None,
        }
    }

    fn number(&self) -> Option<u32> {
        match self {
            RegValue::Dword(n) => Some(*n),
            RegValue::Text(t) => t.trim().parse().ok(),
            RegValue::Bytes(_) => None,
        }
    }
}

/// The keys of a `.reg` file under IDM's ([`KEY`]), by their path below it, lower-cased (`""`
/// for IDM's own, `foldertree\video`...), each with its values by lower-cased name and its name
/// as written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reg {
    pub keys: BTreeMap<String, RegKey>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegKey {
    /// The last part of its path, as written (a category's name).
    pub name: String,
    pub values: BTreeMap<String, RegValue>,
}

impl Reg {
    fn key(&self, path: &str) -> Option<&RegKey> {
        self.keys.get(&path.to_ascii_lowercase())
    }

    fn value(&self, path: &str, name: &str) -> Option<&RegValue> {
        self.key(path)?.values.get(&name.to_ascii_lowercase())
    }

    /// The categories (`FoldersTree\<name>`), in the file's order of names.
    fn categories(&self) -> impl Iterator<Item = &RegKey> {
        self.keys
            .iter()
            .filter(|(k, _)| {
                k.strip_prefix("folderstree\\")
                    .is_some_and(|rest| !rest.is_empty() && !rest.contains('\\'))
            })
            .map(|(_, v)| v)
    }
}

/// `bytes` as text: UTF-16 (with its byte-order mark, as `reg export` and Registry Editor write
/// it), else UTF-8.
pub fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes)).into_owned()
}

/// Whether `text` is a `.reg` file (of any key).
pub fn looks_like_reg(text: &str) -> bool {
    let head = text.trim_start_matches('\u{feff}').trim_start();
    head.starts_with("Windows Registry Editor") || head.starts_with("REGEDIT4")
}

/// The UTF-16 text in `bytes`, to its first NUL.
fn utf16_until_nul(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|u| *u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// A `.reg` file's keys under IDM's ([`KEY`], in HKEY_CURRENT_USER or a user's hive under
/// HKEY_USERS); None when it has none.
pub fn parse(text: &str) -> Option<Reg> {
    let mut reg = Reg::default();
    // Where the values read go: a key under IDM's, or nowhere (another key).
    let mut current: Option<String> = None;
    let mut found = false;
    for line in logical_lines(text) {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(path) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = below_idm(path);
            if let Some(sub) = &current {
                found = true;
                let name = path.rsplit('\\').next().unwrap_or_default().to_owned();
                reg.keys.entry(sub.to_ascii_lowercase()).or_insert(RegKey {
                    name,
                    values: BTreeMap::new(),
                });
            }
            continue;
        }
        let Some(sub) = &current else { continue };
        if let Some((name, value)) = value_line(line) {
            reg.keys
                .entry(sub.to_ascii_lowercase())
                .or_default()
                .values
                .insert(name.to_ascii_lowercase(), value);
        }
    }
    found.then_some(reg)
}

/// The lines of a `.reg` file, a value written over several (a trailing `\` after hex bytes)
/// joined into one.
fn logical_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut acc = String::new();
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let line = raw.trim_end_matches('\r');
        let piece = if acc.is_empty() {
            line
        } else {
            line.trim_start()
        };
        match piece.strip_suffix('\\') {
            // A key's path never ends with `\`, nor does a text value (it ends with `"`): only
            // hex bytes go on to the next line.
            Some(rest) if !piece.trim_start().starts_with('[') && !piece.ends_with("\"\\") => {
                acc.push_str(rest);
            }
            _ => {
                acc.push_str(piece);
                out.push(std::mem::take(&mut acc));
            }
        }
    }
    if !acc.is_empty() {
        out.push(acc);
    }
    out
}

/// The path of a key below IDM's (`""` for IDM's own), when `path` is one.
fn below_idm(path: &str) -> Option<String> {
    let lower = path.to_ascii_lowercase();
    let at = lower.find(r"\software\downloadmanager")?;
    let root = &lower[..at];
    let in_user = root == "hkey_current_user"
        || root == "hkcu"
        || (root.starts_with("hkey_users\\") && !root[11..].contains('\\'));
    if !in_user {
        return None;
    }
    let rest = &path[at + r"\software\downloadmanager".len()..];
    if rest.is_empty() {
        Some(String::new())
    } else {
        rest.strip_prefix('\\').map(str::to_owned)
    }
}

/// `"name"=value` (or `@=value`, the key's default), read.
fn value_line(line: &str) -> Option<(String, RegValue)> {
    let (name, rest) = if let Some(rest) = line.strip_prefix('@') {
        (String::new(), rest)
    } else {
        let (name, len) = quoted(line)?;
        (name, &line[len..])
    };
    let rest = rest.trim_start().strip_prefix('=')?.trim();
    let value = if rest.starts_with('"') {
        RegValue::Text(quoted(rest)?.0)
    } else if let Some(hex) = rest.strip_prefix("dword:") {
        RegValue::Dword(u32::from_str_radix(hex.trim(), 16).ok()?)
    } else {
        let after = rest.strip_prefix("hex")?;
        let (kind, bytes) = match after.strip_prefix('(') {
            Some(k) => {
                let (kind, bytes) = k.split_once("):")?;
                (u32::from_str_radix(kind, 16).ok()?, bytes)
            }
            None => (3, after.strip_prefix(':')?),
        };
        let bytes: Vec<u8> = bytes
            .split(',')
            .map(str::trim)
            .filter(|b| !b.is_empty())
            .map(|b| u8::from_str_radix(b, 16))
            .collect::<Result<_, _>>()
            .ok()?;
        match kind {
            // REG_SZ, REG_EXPAND_SZ written as bytes: UTF-16 text.
            1 | 2 => RegValue::Text(utf16_until_nul(&bytes)),
            // REG_DWORD written as bytes.
            4 if bytes.len() == 4 => {
                RegValue::Dword(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
            }
            _ => RegValue::Bytes(bytes),
        }
    };
    Some((name, value))
}

/// The text of a `"quoted"` string at the start of `s` (its `\\` and `\"` read), and how many
/// bytes it took.
fn quoted(s: &str) -> Option<(String, usize)> {
    let mut chars = s.char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }
    let mut out = String::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => out.push(chars.next()?.1),
            '"' => return Some((out, i + 1)),
            c => out.push(c),
        }
    }
    None
}

/// What was found in IDM's settings that MDM has a setting for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The main download folder (General's in MDM).
    pub folder: Option<String>,
    /// The file types taken over (`ZIP RAR R0*`).
    pub types: Option<String>,
    /// The sites never taken over, space separated.
    pub excluded: Option<String>,
    pub max_connections: Option<u32>,
    pub clipboard: Option<bool>,
    pub categories: Vec<FoundCategory>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundCategory {
    pub name: String,
    /// IDM's number for it (`ID`).
    pub id: Option<u32>,
    pub types: String,
    pub folder: Option<String>,
    /// Only the files from these sites (`forSiteOnly` on and `sites`).
    pub sites: Option<String>,
}

/// A folder as IDM writes it, tidied: no NUL, no trailing `\` but a drive's own (`D:\`).
fn folder(text: &str) -> Option<String> {
    let t = text.trim_matches(char::from(0)).trim();
    if t.is_empty() {
        return None;
    }
    let t = t.trim_end_matches(['\\', '/']);
    Some(if t.len() == 2 && t.ends_with(':') {
        format!("{t}\\")
    } else {
        t.to_owned()
    })
}

/// A list of types or sites, its spaces made single; file types in capitals, as Options writes
/// them.
fn words(text: &str, upper: bool) -> String {
    text.split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|w| !w.is_empty())
        .map(|w| {
            if upper {
                w.to_uppercase()
            } else {
                w.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What `reg` says of the settings MDM has.
pub fn found(reg: &Reg) -> Found {
    let root = "";
    let text = |name: &str| reg.value(root, name).and_then(RegValue::text);
    let number = |name: &str| reg.value(root, name).and_then(RegValue::number);
    let categories = reg
        .categories()
        .map(|k| {
            let get = |n: &str| k.values.get(&n.to_ascii_lowercase());
            let only = get("forSiteOnly")
                .and_then(RegValue::number)
                .is_some_and(|n| n != 0);
            let sites = get("sites")
                .and_then(RegValue::text)
                .map(|s| words(&s, false))
                .filter(|s| only && !s.is_empty());
            FoundCategory {
                name: k.name.clone(),
                id: get("ID").and_then(RegValue::number),
                types: get("mask")
                    .and_then(RegValue::text)
                    .map(|m| words(&m, true))
                    .unwrap_or_default(),
                folder: get("pathW")
                    .or_else(|| get("path"))
                    .and_then(RegValue::text)
                    .and_then(|p| folder(&p)),
                sites,
            }
        })
        .collect();
    Found {
        folder: text("LocalPathW")
            .and_then(|p| folder(&p))
            .or_else(|| text("LocalPath").and_then(|p| folder(&p))),
        types: text("Extensions")
            .map(|t| words(&t, true))
            .filter(|t| !t.is_empty()),
        excluded: text("ExceptionServers")
            .map(|t| words(&t, false))
            .filter(|t| !t.is_empty()),
        max_connections: number("MaxConnectionsNumber").filter(|n| *n > 0),
        clipboard: number("MonitorUrlClipboard").map(|n| n != 0),
        categories,
    }
}

/// The built-in category an IDM category is: by its English name, else by the number IDM gives
/// its own five (Programs 1, Music 2, Video 3, Documents 5, Compressed 7), which stays when IDM
/// shows them in another language.
fn builtin_for(c: &FoundCategory) -> Option<Category> {
    let by_name = match c.name.trim().to_ascii_lowercase().as_str() {
        "general" => Some(Category::General),
        "compressed" => Some(Category::Compressed),
        "documents" => Some(Category::Documents),
        "music" => Some(Category::Music),
        "programs" => Some(Category::Programs),
        "video" | "videos" => Some(Category::Video),
        _ => None,
    };
    by_name.or(match c.id {
        Some(1) => Some(Category::Programs),
        Some(2) => Some(Category::Music),
        Some(3) => Some(Category::Video),
        Some(5) => Some(Category::Documents),
        Some(7) => Some(Category::Compressed),
        _ => None,
    })
}

/// The same list of words, in any case and order?
fn same_words(a: &str, b: &str) -> bool {
    let set = |s: &str| {
        let mut v: Vec<String> = s.split_whitespace().map(str::to_ascii_lowercase).collect();
        v.sort();
        v.dedup();
        v
    };
    set(a) == set(b)
}

/// `list` with each word of `more` it doesn't have yet (in any case) added at its end, space
/// separated: an import adds to MDM's lists, never taking a word off them.
fn add_words(list: &str, more: &str) -> String {
    let mut out = list.trim().to_owned();
    for word in more.split_whitespace() {
        if !out.split_whitespace().any(|w| w.eq_ignore_ascii_case(word)) {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    out
}

/// `current` with what `found` says put in: the settings MDM would have.
pub fn apply(current: &Settings, found: &Found) -> Settings {
    let mut s = current.clone();
    let set_dir = |s: &mut Settings, key: &str, dir: &str| match s
        .category_dirs
        .iter_mut()
        .find(|(k, _)| k == key)
    {
        Some(entry) => entry.1 = dir.to_owned(),
        None => s.category_dirs.push((key.to_owned(), dir.to_owned())),
    };
    if let Some(dir) = &found.folder {
        set_dir(&mut s, &Category::General.key(), dir);
    }
    if let Some(types) = &found.types {
        // Added to MDM's list, never replacing it: IDM's list is usually much shorter, and
        // replacing it would stop MDM taking hundreds of types it takes today.
        s.auto_types = add_words(&s.auto_types, types);
    }
    if let Some(excluded) = &found.excluded {
        // Added to MDM's list, never taking one off: a site MDM leaves to the browser stays so.
        s.excluded_sites = add_words(&s.excluded_sites, excluded);
    }
    if let Some(n) = found.max_connections {
        let n = n.clamp(1, mdm_engine::download::MAX_CONNECTIONS_UNLOCKED);
        if n > mdm_engine::download::MAX_CONNECTIONS {
            s.many_connections = true;
        }
        s.max_connections = n;
    }
    if let Some(on) = found.clipboard {
        s.clipboard_autostart = on;
    }
    for c in &found.categories {
        match builtin_for(c) {
            Some(Category::General) => {
                if let Some(dir) = &c.folder {
                    set_dir(&mut s, &Category::General.key(), dir);
                }
            }
            Some(cat) => {
                if let Some(dir) = &c.folder {
                    set_dir(&mut s, &cat.key(), dir);
                }
                let types =
                    (!same_words(&c.types, &cat.shipped_types_text())).then(|| c.types.clone());
                let at = s.builtin_categories.iter().position(|e| e.category == cat);
                let entry = match at {
                    Some(i) => &mut s.builtin_categories[i],
                    None => {
                        s.builtin_categories.push(BuiltinEdit {
                            category: cat,
                            name: None,
                            types: None,
                            sites: None,
                            deleted: false,
                        });
                        s.builtin_categories.last_mut().expect("just pushed")
                    }
                };
                entry.types = types;
                entry.sites = c.sites.clone();
                entry.deleted = false;
                // As Options keeps them: a built-in left as shipped has no entry.
                s.builtin_categories.retain(|e| {
                    e.name.is_some() || e.types.is_some() || e.sites.is_some() || e.deleted
                });
            }
            None => {
                let name = c.name.trim();
                if name.is_empty() {
                    continue;
                }
                let sites = c.sites.clone().unwrap_or_default();
                match s
                    .custom_categories
                    .iter_mut()
                    .find(|k| k.name.trim().eq_ignore_ascii_case(name))
                {
                    Some(k) => {
                        k.types = c.types.clone();
                        k.sites = sites;
                        if c.folder.is_some() {
                            k.folder = c.folder.clone();
                        }
                    }
                    None => {
                        let id = s
                            .custom_categories
                            .iter()
                            .map(|k| k.id + 1)
                            .max()
                            .unwrap_or(1);
                        s.custom_categories.push(CustomCategory {
                            id,
                            name: name.to_owned(),
                            types: c.types.clone(),
                            sites,
                            folder: c.folder.clone(),
                        });
                    }
                }
            }
        }
    }
    s
}

/// The settings an import from IDM brings, as MDM's own import reads them: only those that
/// differ from `current`. None when `text` isn't a `.reg` file of IDM's settings; an empty list
/// when it is but holds nothing MDM has.
pub fn incoming(text: &str, current: &Settings) -> Option<crate::settingsio::Incoming> {
    let reg = parse(text)?;
    let made = apply(current, &found(&reg));
    let obj = |s: &Settings| {
        serde_json::to_value(s)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    };
    let (before, after) = (obj(current), obj(&made));
    let values: Map<String, Value> = after
        .into_iter()
        .filter(|(k, v)| before.get(k) != Some(v))
        .collect();
    Some(crate::settingsio::Incoming {
        format: crate::settingsio::FORMAT,
        version: None,
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `.reg` export as Registry Editor writes one (the values public guides show).
    const EXPORT: &str = r#"Windows Registry Editor Version 5.00

[HKEY_CURRENT_USER\Software\DownloadManager]
"ExceptionServers"="*.update.microsoft.com download.windowsupdate.com example.org"
"Extensions"="3GP 7Z AAC EXE ISO MP4 PAQ R0* ZIP"
"LocalPathW"=hex(0):44,00,3a,00,5c,00,44,00,6f,00,77,00,6e,00,6c,00,6f,00,61,\
  00,64,00,73,00,00,00
"TempPath"="C:\\Users\\Test\\AppData\\Roaming\\IDM\\"
"LaunchOnStart"=dword:00000001
"MonitorUrlClipboard"=dword:00000000
"MaxConnectionsNumber"=dword:00000010

[HKEY_CURRENT_USER\Software\DownloadManager\FoldersTree]

[HKEY_CURRENT_USER\Software\DownloadManager\FoldersTree\Compressé]
"ID"=dword:00000007
"mask"="zip rar 7z"
"path"="D:\\Downloads\\Archives\\"
"rememberLastPath"=dword:00000000

[HKEY_CURRENT_USER\Software\DownloadManager\FoldersTree\Video]
"ID"=dword:00000003
"mask"="mp4 mkv"
"pathW"=hex(0):45,00,3a,00,5c,00,56,00,00,00

[HKEY_CURRENT_USER\Software\DownloadManager\FoldersTree\Books]
"ID"=dword:00000009
"mask"="epub mobi"
"path"="D:\\Books"
"forSiteOnly"=dword:00000001
"sites"="library.example.com"

[HKEY_CURRENT_USER\Software\DownloadManager\12]
"Url0"="https://example.com/file.zip"

[HKEY_CURRENT_USER\Software\Other]
"Extensions"="NOT THIS"
"#;

    #[test]
    fn reads_idms_values_and_categories() {
        let reg = parse(EXPORT).expect("IDM's key");
        let f = found(&reg);
        assert_eq!(f.folder.as_deref(), Some(r"D:\Downloads"));
        assert_eq!(
            f.types.as_deref(),
            Some("3GP 7Z AAC EXE ISO MP4 PAQ R0* ZIP")
        );
        assert_eq!(
            f.excluded.as_deref(),
            Some("*.update.microsoft.com download.windowsupdate.com example.org")
        );
        assert_eq!(f.max_connections, Some(16));
        assert_eq!(f.clipboard, Some(false));
        let names: Vec<&str> = f.categories.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Books", "Compressé", "Video"]);
        let video = &f.categories[2];
        assert_eq!(video.folder.as_deref(), Some(r"E:\V"));
        assert_eq!(video.types, "MP4 MKV");
        let books = &f.categories[0];
        assert_eq!(books.sites.as_deref(), Some("library.example.com"));
        assert_eq!(
            f.categories[1].folder.as_deref(),
            Some(r"D:\Downloads\Archives")
        );
    }

    #[test]
    fn utf16_file_as_reg_export_writes_it() {
        let mut bytes = vec![0xff, 0xfe];
        for u in EXPORT.replace('\n', "\r\n").encode_utf16() {
            bytes.extend(u.to_le_bytes());
        }
        let text = decode(&bytes);
        assert!(looks_like_reg(&text));
        let f = found(&parse(&text).unwrap());
        assert_eq!(f.folder.as_deref(), Some(r"D:\Downloads"));
        assert_eq!(f.categories.len(), 3);
    }

    #[test]
    fn another_key_or_another_file_is_not_idms() {
        assert!(parse("Windows Registry Editor Version 5.00\n\n[HKEY_CURRENT_USER\\Software\\Other]\n\"a\"=\"b\"\n").is_none());
        assert!(parse("{\"mdm_settings\":1}").is_none());
        // Another user's IDM, from HKEY_USERS, is read; HKLM is not IDM's settings.
        assert!(parse("REGEDIT4\n[HKEY_USERS\\S-1-5-21-1\\Software\\DownloadManager]\n\"Extensions\"=\"ZIP\"\n").is_some());
        assert!(parse("REGEDIT4\n[HKEY_LOCAL_MACHINE\\Software\\DownloadManager]\n").is_none());
    }

    #[test]
    fn makes_mdms_settings_from_them() {
        let current = Settings::default();
        let s = apply(&current, &found(&parse(EXPORT).unwrap()));
        let dir = |k: &str| {
            s.category_dirs
                .iter()
                .find(|(c, _)| c == k)
                .map(|(_, d)| d.as_str())
        };
        assert_eq!(dir("General"), Some(r"D:\Downloads"));
        // A category in another language is found by IDM's number for it.
        assert_eq!(dir("Compressed"), Some(r"D:\Downloads\Archives"));
        assert_eq!(dir("Video"), Some(r"E:\V"));
        // IDM's file types are added to MDM's, whose own all stay: PAQ, which only IDM's list
        // has, once at the end.
        let types: Vec<&str> = s.auto_types.split_whitespace().collect();
        for t in current.auto_types.split_whitespace() {
            assert!(types.contains(&t), "{t} dropped");
        }
        for t in ["3GP", "EXE", "R0*", "ZIP", "PAQ"] {
            assert!(types.contains(&t), "{t} missing");
        }
        assert_eq!(types.iter().filter(|t| **t == "PAQ").count(), 1);
        assert_eq!(types.last(), Some(&"PAQ"));
        assert_eq!(s.max_connections, 16);
        assert!(!s.clipboard_autostart);
        for site in ["*.update.microsoft.com", "example.org"] {
            assert!(s.excluded_sites.split_whitespace().any(|p| p == site));
        }
        // MDM's own exclusions stay.
        for site in current.excluded_sites.split_whitespace() {
            assert!(s.excluded_sites.split_whitespace().any(|p| p == site));
        }
        let video = s
            .builtin_categories
            .iter()
            .find(|e| e.category == Category::Video)
            .expect("Video's types changed");
        assert_eq!(video.types.as_deref(), Some("MP4 MKV"));
        let books = s
            .custom_categories
            .iter()
            .find(|c| c.name == "Books")
            .expect("Books made");
        assert_eq!(books.types, "EPUB MOBI");
        assert_eq!(books.folder.as_deref(), Some(r"D:\Books"));
        assert_eq!(books.sites, "library.example.com");
        // Twice is the same as once: nothing is added again.
        let again = apply(&s, &found(&parse(EXPORT).unwrap()));
        assert_eq!(again, s);
    }

    #[test]
    fn many_connections_unlocks_the_ceiling() {
        let f = Found {
            max_connections: Some(64),
            ..Found::default()
        };
        let s = apply(&Settings::default(), &f);
        assert_eq!(s.max_connections, 64);
        assert!(s.many_connections);
    }

    #[test]
    fn incoming_lists_only_what_changes_and_the_review_takes_it() {
        let current = Settings::default();
        let inc = incoming(EXPORT, &current).expect("IDM's settings");
        for key in [
            "auto_types",
            "max_connections",
            "category_dirs",
            "custom_categories",
        ] {
            assert!(inc.values.contains_key(key), "{key} missing");
        }
        assert!(!inc.values.contains_key("language"));
        let here = crate::settingsio::Here::this_computer();
        let review = crate::settingsio::review(&current, &inc, &here);
        assert!(review.changes.iter().any(|c| c.key == "max_connections"));
        assert_eq!(review.settings.max_connections, 16);
        // Already the same: nothing to change.
        let inc = incoming(EXPORT, &review.settings).unwrap();
        assert!(inc.values.is_empty(), "{:?}", inc.values.keys());
    }
}
