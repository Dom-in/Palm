//! The mods as they were when the game last ran without a crash. After a crash, Palm compares them with
//! those of now: what is new, updated or switched on since is the likely cause, and can be undone at once.

use std::{collections::BTreeMap, path::Path};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::{
    fsx,
    library::{Library, Record, State},
    runner,
    sessions::Session,
    txn::Progress,
};

/// A shorter session does not show that the mods work.
const LONG: u64 = 5 * 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Was {
    updated: String,
    version: Option<String>,
    on: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Good {
    at: u64,
    /// By the record's id.
    mods: BTreeMap<String, Was>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    New,
    Updated,
    On,
}

#[derive(Debug, Clone, Serialize)]
pub struct Change {
    id: String,
    pub name: String,
    pub kind: Kind,
    from: Option<String>,
    to: Option<String>,
    /// Palm can undo it: with the backup of the old version, or by switching the mod off.
    pub undo: bool,
    #[serde(skip)]
    backup: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Since {
    /// When the game last ran without a crash.
    pub at: u64,
    pub mods: Vec<Change>,
}

/// Whether the session shows that its mods work. `crash` is the time of the runner's newest crash report.
pub fn ran_well(s: &Session, crash: Option<u64>) -> bool {
    !s.live && s.whole && s.end >= s.start + LONG && crash.is_none_or(|c| c < s.start)
}

fn all(data: &Path) -> BTreeMap<String, Good> {
    fsx::read_json(&data.join("last-good.json")).unwrap_or_default()
}

fn key(dir: &Path) -> String {
    dir.to_string_lossy().to_lowercase()
}

/// Remember the mods of this runner as working.
pub fn note(data: &Path, dir: &Path, records: &[Record], at: u64) -> Result<()> {
    let mine = records.iter().filter(|r| runner::same_path(&r.runner_dir, dir));
    let mods = mine.map(|r| (r.id.clone(), Was { updated: r.updated_at.clone(), version: r.version.clone(), on: r.state() != State::Off })).collect();
    let mut known = all(data);
    known.insert(key(dir), Good { at, mods });
    fsx::write_json(&data.join("last-good.json"), &known)
}

/// What is new, updated or switched on since the game last ran well, for a crash after that.
pub fn since(data: &Path, library: &Library, dir: &Path, records: &[Record], crash: u64) -> Option<Since> {
    let good = all(data).remove(&key(dir)).filter(|g| g.at < crash)?;
    let before = |r: &Record| chrono::DateTime::parse_from_rfc3339(&r.updated_at).is_ok_and(|t| t.timestamp() <= crash as i64);
    let mut sets = None;
    let mut mods = vec![];
    for r in records.iter().filter(|r| runner::same_path(&r.runner_dir, dir) && r.state() != State::Off) {
        let was = good.mods.get(&r.id);
        let kind = match was {
            // Palm only started to manage it: it was there before.
            None if r.adopted => continue,
            None => Kind::New,
            Some(w) if w.updated != r.updated_at => Kind::Updated,
            Some(w) if !w.on => Kind::On,
            Some(_) => continue,
        };
        if kind != Kind::On && !before(r) {
            continue;
        }
        // The backup that holds the very version from then, also after several updates.
        let backup = was.filter(|_| kind == Kind::Updated).and_then(|w| {
            let sets = sets.get_or_insert_with(|| library.store.sets());
            let is = |v: &serde_json::Value| v["id"] == r.id.as_str() && v["updatedAt"] == w.updated.as_str();
            sets.iter().find(|s| s.record.as_ref().is_some_and(is)).map(|s| s.id.clone())
        });
        let undo = backup.is_some() || r.files.iter().any(|f| f.slot.is_some());
        mods.push(Change { id: r.id.clone(), name: r.info.name.clone(), kind, from: was.and_then(|w| w.version.clone()), to: r.version.clone(), undo, backup });
    }
    Some(Since { at: good.at, mods })
}

/// Bring the mods back to how they were then. New ones are only switched off. One that fails does not stop the others.
pub fn undo(library: &Library, changes: &[Change], progress: Progress) -> Result<()> {
    let mut failed = vec![];
    for c in changes.iter().filter(|c| c.undo) {
        let done = match &c.backup {
            // Kept at that version, or the next "Update all" would bring the crash back.
            Some(set) => library.restore(set, progress).and_then(|()| library.set_keep(&c.id, true).map(drop)),
            None => library.set_enabled(&c.id, false),
        };
        if let Err(e) = done {
            failed.push(format!("{}: {e:#}", c.name));
        }
    }
    if !failed.is_empty() {
        bail!("Not everything could be undone. {}", failed.join("; "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_long_session_that_ended_without_a_crash_counts() {
        let s = |end, whole, live| Session { start: 1_000, end, whole, live, ..Default::default() };
        assert!(ran_well(&s(1_300, true, false), None));
        assert!(ran_well(&s(1_300, true, false), Some(999)), "an older crash");
        assert!(!ran_well(&s(1_300, true, false), Some(1_300)));
        assert!(!ran_well(&s(1_299, true, false), None), "too short");
        assert!(!ran_well(&s(9_000, false, false), None), "nobody saw it end");
        assert!(!ran_well(&s(9_000, false, true), None));
    }
}
