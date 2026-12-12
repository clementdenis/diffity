//! What kind of file each changed file is (source, test, lockfile, generated…), so review can start with what
//! matters and skim the rest. One class per file, from the first rule source that decides:
//!
//! 1. `.diffity/classes` and the repo-local `<git dir>/info/diffityclasses` (gitignore patterns under `[class]`
//!    headers; the local file wins);
//! 2. `.gitattributes` `linguist-generated`, `linguist-vendored` and `linguist-documentation` (`=false` switches a
//!    path rule off);
//! 3. path rules (`rules.rs`), except that a binary file is `binary` unless they say lockfile, vendored or
//!    generated;
//! 4. the content of files those left as source or undecided (`sniff.rs`);
//! 5. otherwise `source`, flagged as a default.
//!
//! On top of its class, an edit can be `mechanical`: whitespace only, a reformat, a pure rename or a mode change.

mod pairing;
pub mod rules;
mod sniff;

use std::collections::HashMap;
use std::path::Path;

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::{Deserialize, Serialize};

use crate::core::diff::{self, Source};
use crate::core::error::Result;
use crate::core::{diffignore, git};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    Source,
    Test,
    Migration,
    Ci,
    Build,
    Config,
    Manifest,
    Docs,
    Lockfile,
    Generated,
    Vendored,
    Binary,
}

impl Class {
    pub const ALL: [Class; 12] = [
        Class::Source,
        Class::Test,
        Class::Migration,
        Class::Ci,
        Class::Build,
        Class::Config,
        Class::Manifest,
        Class::Docs,
        Class::Lockfile,
        Class::Generated,
        Class::Vendored,
        Class::Binary,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Class::Source => "source",
            Class::Test => "test",
            Class::Migration => "migration",
            Class::Ci => "ci",
            Class::Build => "build",
            Class::Config => "config",
            Class::Manifest => "manifest",
            Class::Docs => "docs",
            Class::Lockfile => "lockfile",
            Class::Generated => "generated",
            Class::Vendored => "vendored",
            Class::Binary => "binary",
        }
    }

    pub fn parse(name: &str) -> Option<Class> {
        Class::ALL.into_iter().find(|c| c.name().eq_ignore_ascii_case(name.trim()))
    }

    /// Produced by a tool or copied from elsewhere: listed, but collapsed and left out of agents' patches.
    pub fn skim(self) -> bool {
        matches!(self, Class::Lockfile | Class::Generated | Class::Vendored | Class::Binary)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Mechanical {
    Whitespace,
    Reformat,
    Rename,
    Mode,
}

impl Mechanical {
    pub fn name(self) -> &'static str {
        match self {
            Mechanical::Whitespace => "whitespace",
            Mechanical::Reformat => "reformat",
            Mechanical::Rename => "rename",
            Mechanical::Mode => "mode",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileClass {
    pub path: String,
    pub class: Class,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mechanical: Option<Mechanical>,
    /// Why, in a few words, for a tooltip.
    pub reason: String,
    /// The deciding rule: `config:<file>`, `gitattributes:<attr>`, `roles:<id>`, `manifests:<id>`, `fork:<id>`,
    /// `content:<check>`, `binary` or `default`.
    pub rule: String,
    /// For a test, the changed file it covers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pairs_with: Option<String>,
}

pub const CLASSES_FILE: &str = ".diffity/classes";
const LOCAL_CLASSES_FILE: &str = "diffityclasses";
/// Files larger than this are not read for content checks.
const MAX_READ_BYTES: u64 = 1024 * 1024;
const ZERO_ID: &str = "0000000000000000000000000000000000000000";

/// One changed file, from `git diff --raw`.
#[derive(Debug, Clone)]
struct Entry {
    path: String,
    status: char,
    similarity: u32,
    old_mode: String,
    new_mode: String,
    old_id: String,
    new_id: String,
}

/// The skim class (lockfile, generated, vendored) path rules alone give a file, for callers without a repo.
pub fn skim_class_by_path(path: &str) -> Option<Class> {
    rules::classify_path(path, &[]).map(|m| m.class).filter(|c| c.skim())
}

/// Classes for every file a view changes, in `git diff` order (untracked files last).
pub fn classify_view(repo: &Path, r#ref: &str) -> Result<Vec<FileClass>> {
    let plan = diff::plan(repo, r#ref)?;
    let mut entries = raw_entries(repo, &plan.args)?;
    if plan.include_untracked {
        for path in git::untracked_files(repo)? {
            entries.push(Entry {
                path,
                status: 'A',
                similarity: 0,
                old_mode: "000000".into(),
                new_mode: "100644".into(),
                old_id: ZERO_ID.into(),
                new_id: ZERO_ID.into(),
            });
        }
    }
    let binary = binary_paths(repo, &plan.args)?;
    let config = ClassConfig::load(repo)?;
    let attr_source = match &plan.new {
        Source::Commit(sha) => Some(sha.as_str()),
        _ => None,
    };
    let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    let attrs = linguist_attrs(repo, &paths, attr_source)?;

    // First pass: everything decidable from names.
    let mut decided: Vec<(FileClass, bool)> = entries
        .iter()
        .map(|e| {
            decide_by_name(e, binary.contains(&e.path), &config, attrs.get(&e.path))
        })
        .collect();

    // Second pass: content, for files the names left as (default) source, and for mechanical edits.
    let wants: Vec<(bool, bool)> = decided
        .iter()
        .zip(&entries)
        .map(|((fc, weak), e)| (*weak && fc.class == Class::Source, !fc.class.skim() && e.status == 'M'))
        .collect();
    let mut ids: Vec<String> = Vec::new();
    for (e, &(sniff, mech)) in entries.iter().zip(&wants) {
        if (sniff || mech) && e.new_id != ZERO_ID {
            ids.push(e.new_id.clone());
        }
        if (mech || (sniff && e.status == 'D')) && e.old_id != ZERO_ID {
            ids.push(e.old_id.clone());
        }
    }
    let blobs = read_blobs(repo, &ids)?;
    let new_side = |e: &Entry| -> Option<Vec<u8>> {
        if e.new_id != ZERO_ID {
            return blobs.get(&e.new_id).cloned();
        }
        if e.status == 'D' || !matches!(plan.new, Source::WorkTree) {
            return None;
        }
        read_worktree(repo, &e.path)
    };
    for (i, e) in entries.iter().enumerate() {
        let (sniff, mech) = wants[i];
        if !sniff && !mech {
            continue;
        }
        let new = new_side(e);
        let old = (e.old_id != ZERO_ID).then(|| blobs.get(&e.old_id).cloned()).flatten();
        let fc = &mut decided[i].0;
        if sniff {
            let current = if e.status == 'D' { old.as_deref() } else { new.as_deref() };
            if let Some((class, key, why)) = current.and_then(sniff::sniff) {
                fc.class = class;
                fc.reason = why.to_string();
                fc.rule = format!("content:{key}");
                if class.skim() {
                    fc.mechanical = None;
                    continue;
                }
            }
        }
        if mech && fc.mechanical.is_none() {
            if let (Some(old), Some(new)) = (old, new) {
                if old == new && e.old_mode != e.new_mode {
                    fc.mechanical = Some(Mechanical::Mode);
                } else {
                    fc.mechanical = sniff::mechanical(&old, &new, rules::indentation_sensitive(&e.path));
                }
            }
        }
    }

    let mut out: Vec<FileClass> = decided.into_iter().map(|(fc, _)| fc).collect();
    pair_tests(&mut out);
    Ok(out)
}

/// A file's class from its name, attributes and the diff's binary flag; the bool says whether content may still
/// change it (nothing but path rules for source, or no rule at all, decided it).
fn decide_by_name(e: &Entry, binary: bool, config: &ClassConfig, attrs: Option<&Attrs>) -> (FileClass, bool) {
    let mut fc = FileClass {
        path: e.path.clone(),
        class: Class::Source,
        mechanical: None,
        reason: String::new(),
        rule: String::new(),
        pairs_with: None,
    };
    if (e.status == 'R' || e.status == 'C') && e.similarity == 100 {
        fc.mechanical = Some(Mechanical::Rename);
    } else if e.status == 'M' && e.old_id == e.new_id && e.old_id != ZERO_ID && e.old_mode != e.new_mode {
        fc.mechanical = Some(Mechanical::Mode);
    }
    if let Some((class, file)) = config.class_of(&e.path) {
        fc.class = class;
        fc.reason = format!("listed under [{}] in {file}", class.name());
        fc.rule = format!("config:{file}");
        return (finish(fc), false);
    }
    let attrs = attrs.cloned().unwrap_or_default();
    if let Some((class, attr)) = attrs.forced {
        fc.class = class;
        fc.reason = format!("{attr} in .gitattributes");
        fc.rule = format!("gitattributes:{attr}");
        return (finish(fc), false);
    }
    let by_path = rules::classify_path(&e.path, &attrs.denied);
    if binary && !by_path.as_ref().is_some_and(|m| m.class.skim()) {
        fc.class = Class::Binary;
        fc.reason = "binary file".into();
        fc.rule = "binary".into();
        return (finish(fc), false);
    }
    match by_path {
        Some(m) => {
            let weak = m.class == Class::Source;
            fc.class = m.class;
            fc.reason = if m.matched == e.path {
                format!("file name matches {}", m.rule)
            } else {
                format!("under {}/ ({})", m.matched, m.rule)
            };
            fc.rule = m.rule;
            (finish(fc), weak)
        }
        None => {
            fc.reason = "no rule matched (default)".into();
            fc.rule = "default".into();
            (fc, true)
        }
    }
}

/// Mechanical edits only matter for files a reviewer reads.
fn finish(mut fc: FileClass) -> FileClass {
    if fc.class.skim() {
        fc.mechanical = None;
    }
    fc
}

fn pair_tests(files: &mut [FileClass]) {
    let others: Vec<&str> = files.iter().filter(|f| f.class != Class::Test).map(|f| f.path.as_str()).collect();
    let pairs: Vec<Option<String>> = files
        .iter()
        .map(|f| {
            (f.class == Class::Test)
                .then(|| pairing::subject_of(&f.path, &others).map(|i| others[i].to_string()))
                .flatten()
        })
        .collect();
    for (f, pair) in files.iter_mut().zip(pairs) {
        f.pairs_with = pair;
    }
}

fn diff_cmd<'a>(extra: &[&'a str], plan_args: &'a [String]) -> Vec<&'a str> {
    let mut args = vec!["diff", "--no-color", "--no-ext-diff", "--no-textconv", "--no-relative", "-M"];
    args.extend_from_slice(extra);
    args.extend(plan_args.iter().map(String::as_str));
    args
}

fn raw_entries(repo: &Path, plan_args: &[String]) -> Result<Vec<Entry>> {
    let out = git::run_bytes(repo, &diff_cmd(&["--raw", "-z", "--no-abbrev"], plan_args))?;
    Ok(parse_raw(&out))
}

/// `:<old mode> <new mode> <old id> <new id> <status>[score]\0<path>\0[<new path>\0]`.
fn parse_raw(out: &[u8]) -> Vec<Entry> {
    let fields: Vec<String> = git::split_nul(out);
    let mut entries = Vec::new();
    let mut it = fields.into_iter();
    while let Some(header) = it.next() {
        let Some(header) = header.strip_prefix(':') else { continue };
        let parts: Vec<&str> = header.split(' ').collect();
        if parts.len() < 5 {
            continue;
        }
        let status = parts[4].chars().next().unwrap_or('M');
        let similarity = parts[4][1..].parse().unwrap_or(0);
        let Some(first) = it.next() else { break };
        let path = if matches!(status, 'R' | 'C') {
            let Some(second) = it.next() else { break };
            second
        } else {
            first
        };
        entries.push(Entry {
            path,
            status,
            similarity,
            old_mode: parts[0].into(),
            new_mode: parts[1].into(),
            old_id: parts[2].into(),
            new_id: parts[3].into(),
        });
    }
    entries
}

/// Paths git diffs as binary (content or `.gitattributes` `binary`/`-diff`), from `--numstat`.
fn binary_paths(repo: &Path, plan_args: &[String]) -> Result<std::collections::HashSet<String>> {
    let out = git::run_bytes(repo, &diff_cmd(&["--numstat", "-z"], plan_args))?;
    let fields = git::split_nul(&out);
    let mut binary = std::collections::HashSet::new();
    let mut it = fields.into_iter();
    while let Some(field) = it.next() {
        let mut cols = field.splitn(3, '\t');
        let (added, _, path) = (cols.next(), cols.next(), cols.next().unwrap_or(""));
        // A rename leaves the path column empty; old and new paths follow as their own fields.
        let path = if path.is_empty() {
            let _old = it.next();
            it.next().unwrap_or_default()
        } else {
            path.to_string()
        };
        if added == Some("-") {
            binary.insert(path);
        }
    }
    Ok(binary)
}

/// Blob contents by id, skipping blobs over `MAX_READ_BYTES` and ids git does not have.
fn read_blobs(repo: &Path, ids: &[String]) -> Result<HashMap<String, Vec<u8>>> {
    let mut out = HashMap::new();
    let mut unique: Vec<&String> = ids.iter().collect();
    unique.sort();
    unique.dedup();
    // shortcut: chunked so stdin never outgrows the pipe while git blocks on stdout; a streaming reader would
    // avoid the extra processes on very large views.
    for chunk in unique.chunks(1000) {
        let input: String = chunk.iter().map(|id| format!("{id}\n")).collect();
        let sizes = git::run_with_stdin(repo, &["cat-file", "--batch-check"], input.as_bytes())?;
        let small: String = sizes
            .lines()
            .filter_map(|line| {
                let mut parts = line.split(' ');
                let (id, kind, size) = (parts.next()?, parts.next()?, parts.next()?);
                (kind == "blob" && size.parse::<u64>().ok()? <= MAX_READ_BYTES).then(|| format!("{id}\n"))
            })
            .collect();
        if small.is_empty() {
            continue;
        }
        let data = git::run_with_stdin_bytes(repo, &["cat-file", "--batch"], small.as_bytes())?;
        let mut pos = 0;
        while pos < data.len() {
            let Some(nl) = data[pos..].iter().position(|b| *b == b'\n') else { break };
            let header = String::from_utf8_lossy(&data[pos..pos + nl]).into_owned();
            pos += nl + 1;
            let mut parts = header.split(' ');
            let (Some(id), Some(_), Some(size)) = (parts.next(), parts.next(), parts.next()) else { break };
            let Ok(size) = size.parse::<usize>() else { break };
            let end = (pos + size).min(data.len());
            out.insert(id.to_string(), data[pos..end].to_vec());
            pos = end + 1;
        }
    }
    Ok(out)
}

fn read_worktree(repo: &Path, path: &str) -> Option<Vec<u8>> {
    let full = repo.join(path);
    let meta = std::fs::symlink_metadata(&full).ok()?;
    if !meta.is_file() || meta.len() > MAX_READ_BYTES {
        return None;
    }
    std::fs::read(full).ok()
}

/// What `.gitattributes` says about a path's class.
#[derive(Clone, Default, Debug)]
struct Attrs {
    forced: Option<(Class, &'static str)>,
    denied: Vec<Class>,
}

const LINGUIST: &[(&str, Class)] = &[
    ("linguist-generated", Class::Generated),
    ("linguist-vendored", Class::Vendored),
    ("linguist-documentation", Class::Docs),
];

/// One `git check-attr` for every path. Reads `.gitattributes` from the view's new commit when it has one; git
/// before 2.40 has no `--source`, so it falls back to the checkout's.
fn linguist_attrs(repo: &Path, paths: &[&str], source: Option<&str>) -> Result<HashMap<String, Attrs>> {
    if paths.is_empty() {
        return Ok(HashMap::new());
    }
    let input: Vec<u8> = paths.iter().flat_map(|p| p.bytes().chain([0])).collect();
    let mut args = vec!["check-attr", "-z", "--stdin"];
    let source_arg = source.map(|s| format!("--source={s}"));
    if let Some(arg) = &source_arg {
        args.push(arg);
    }
    args.extend(LINGUIST.iter().map(|(name, _)| *name));
    let out = match git::run_with_stdin_bytes(repo, &args, &input) {
        Ok(out) => out,
        Err(_) if source_arg.is_some() => {
            args.retain(|a| !a.starts_with("--source="));
            git::run_with_stdin_bytes(repo, &args, &input)?
        }
        Err(e) => return Err(e),
    };
    Ok(parse_check_attr(&git::split_nul(&out)))
}

fn parse_check_attr(fields: &[String]) -> HashMap<String, Attrs> {
    let mut map: HashMap<String, Attrs> = HashMap::new();
    for triple in fields.chunks(3) {
        let [path, attr, value] = triple else { continue };
        let Some((name, class)) = LINGUIST.iter().find(|(n, _)| n == attr) else { continue };
        let entry = map.entry(path.clone()).or_default();
        match value.as_str() {
            "set" | "true" => {
                // LINGUIST is in priority order, and git reports attributes in the order asked.
                if entry.forced.is_none() {
                    entry.forced = Some((*class, name));
                }
            }
            "unset" | "false" => entry.denied.push(*class),
            _ => {}
        }
    }
    map
}

/// `.diffity/classes` and the local list, as gitignore matchers per `[class]` section.
struct ClassConfig {
    /// (file label, sections in file order), local file first.
    sources: Vec<(String, Vec<(Class, Gitignore)>)>,
}

impl ClassConfig {
    fn load(repo: &Path) -> Result<ClassConfig> {
        let mut sources = Vec::new();
        if let Some(local) = diffignore::local_rules_path(repo)?.map(|p| p.with_file_name(LOCAL_CLASSES_FILE)) {
            if let Ok(text) = std::fs::read_to_string(&local) {
                sources.push(("info/diffityclasses".to_string(), parse_sections(repo, &local, &text)));
            }
        }
        let shared = repo.join(CLASSES_FILE);
        if let Ok(text) = std::fs::read_to_string(&shared) {
            sources.push((CLASSES_FILE.to_string(), parse_sections(repo, &shared, &text)));
        }
        Ok(ClassConfig { sources })
    }

    /// The class the first source assigns, where a later section in a file beats an earlier one.
    fn class_of(&self, path: &str) -> Option<(Class, &str)> {
        self.sources.iter().find_map(|(label, sections)| {
            sections
                .iter()
                .rev()
                .find(|(_, m)| m.matched_path_or_any_parents(path, false).is_ignore())
                .map(|(class, _)| (*class, label.as_str()))
        })
    }
}

/// `[class]` headers followed by gitignore-syntax lines. Lines before a header, unknown classes and invalid
/// patterns are skipped.
fn parse_sections(root: &Path, from: &Path, text: &str) -> Vec<(Class, Gitignore)> {
    let mut sections: Vec<(Class, GitignoreBuilder, usize)> = Vec::new();
    let mut current: Option<usize> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(name) = trimmed.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            current = Class::parse(name).map(|class| {
                sections.push((class, GitignoreBuilder::new(root), 0));
                sections.len() - 1
            });
            continue;
        }
        if let Some(i) = current {
            if sections[i].1.add_line(Some(from.to_path_buf()), line).is_ok() {
                sections[i].2 += 1;
            }
        }
    }
    sections
        .into_iter()
        .filter(|(_, _, n)| *n > 0)
        .filter_map(|(class, builder, _)| builder.build().ok().map(|m| (class, m)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_raw_with_renames() {
        let raw = b":100644 100644 aaaa bbbb M\0src/a.rs\0:100644 100644 cccc cccc R100\0old.rs\0new.rs\0:000000 100644 0000 dddd A\0b.txt\0";
        let entries = parse_raw(raw);
        assert_eq!(entries.len(), 3);
        assert_eq!((entries[1].status, entries[1].similarity), ('R', 100));
        assert_eq!(entries[1].path, "new.rs");
        assert_eq!(entries[2].path, "b.txt");
    }

    #[test]
    fn check_attr_forces_and_denies() {
        let fields: Vec<String> = [
            "gen.go", "linguist-generated", "set",
            "gen.go", "linguist-vendored", "unspecified",
            "dist/a.js", "linguist-generated", "false",
            "third/x.c", "linguist-vendored", "true",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let attrs = parse_check_attr(&fields);
        assert_eq!(attrs["gen.go"].forced.map(|f| f.0), Some(Class::Generated));
        assert_eq!(attrs["dist/a.js"].denied, vec![Class::Generated]);
        assert_eq!(attrs["third/x.c"].forced.map(|f| f.0), Some(Class::Vendored));
    }

    #[test]
    fn config_sections_last_wins_local_first() {
        let root = Path::new("/repo");
        let shared = parse_sections(root, &root.join(".diffity/classes"), "[generated]\nsrc/gen/\n[source]\nsrc/gen/keep.ts\n[bogus]\nx\n");
        let local = parse_sections(root, &root.join(".git/info/diffityclasses"), "[docs]\nsrc/gen/notes.ts\n");
        let config = ClassConfig {
            sources: vec![("local".into(), local), ("shared".into(), shared)],
        };
        assert_eq!(config.class_of("src/gen/a.ts"), Some((Class::Generated, "shared")));
        assert_eq!(config.class_of("src/gen/keep.ts"), Some((Class::Source, "shared")));
        assert_eq!(config.class_of("src/gen/notes.ts"), Some((Class::Docs, "local")));
        assert_eq!(config.class_of("x"), None);
    }

    #[test]
    fn pairs_tests_with_their_subjects() {
        let mk = |path: &str, class| FileClass {
            path: path.into(),
            class,
            mechanical: None,
            reason: String::new(),
            rule: String::new(),
            pairs_with: None,
        };
        let mut files = vec![mk("src/a.ts", Class::Source), mk("src/a.test.ts", Class::Test)];
        pair_tests(&mut files);
        assert_eq!(files[1].pairs_with.as_deref(), Some("src/a.ts"));
        assert_eq!(files[0].pairs_with, None);
    }
}
