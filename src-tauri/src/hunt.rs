//! Find the mod that crashes the game: Palm switches part of the mods on, the user plays and says how it
//! went, and the rest follows from the answers.
//!
//! What always holds: the game ran with every mod in `good`, and crashed with `good` and `suspects` on.
//! So the last suspect is the one that made the difference, also when two mods only crash together.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::{
    library::{self, Record},
    runner::{self, Runner},
    sets::{self, Set, same},
};

/// Mods that are switched together: one mod, or one with the mods it needs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub names: Vec<String>,
    pub files: Vec<PathBuf>,
    /// The records of these mods, which stay the same through an update.
    ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hunt {
    pub dir: PathBuf,
    pub exe: PathBuf,
    /// Every file that could be switched when it began, on or off.
    seen: Vec<PathBuf>,
    /// What was on when it began.
    pub before: Set,
    groups: Vec<Group>,
    /// Loaders and mods without a switch: on all the time.
    pub fixed: Vec<String>,
    /// Did the game crash? One answer for every try so far. The first is with all of the mods off.
    pub answers: Vec<bool>,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    /// Play with these groups on. `suspects` are still in question after `good`.
    Try { on: Vec<usize>, suspects: usize },
    Found(usize),
    /// It also crashes without any of them.
    NotThese,
}

impl Hunt {
    pub fn start(r: &Runner, records: &[Record]) -> Result<Hunt> {
        let before = sets::now(r, records)?;
        let here: Vec<&Record> = records.iter().filter(|x| runner::same_path(&x.runner_dir, &r.dir)).collect();
        let mut fixed: Vec<String> = here.iter().filter(|x| x.framework.is_some() || x.state() == library::State::Fixed).map(|x| x.info.name.clone()).collect();
        // Each file goes to its mod. One Palm does not manage is a group of its own.
        let mut of: Vec<(Vec<usize>, Group)> = vec![];
        for (f, at) in sets::all(r, records)?.into_iter().filter(|(f, _)| f.enabled) {
            let owner = here.iter().position(|x| x.owns(&f.path));
            if library::is_hook(&at) || owner.is_some_and(|i| here[i].framework.is_some()) {
                if owner.is_none() {
                    fixed.push(f.name);
                }
                continue;
            }
            match of.iter_mut().find(|(i, _)| owner.is_some_and(|o| i.contains(&o))) {
                Some((_, g)) => g.files.push(at),
                None => of.push((owner.into_iter().collect(), Group { names: vec![owner.map_or(f.name, |o| here[o].info.name.clone())], files: vec![at], ids: vec![] })),
            }
        }
        // A mod without the one it needs would do nothing, and so look innocent.
        for (a, x) in here.iter().enumerate() {
            for (b, y) in here.iter().enumerate() {
                let needs = a != b && (x.needs.iter().filter_map(|n| n.strip_prefix("mod:")).any(|id| y.is(id)) || x.shared().any(|p| y.owns(&p)));
                let at = |i: usize, of: &[(Vec<usize>, Group)]| of.iter().position(|(all, _)| all.contains(&i));
                if let (true, Some(i), Some(j)) = (needs, at(a, &of), at(b, &of))
                    && i != j
                {
                    let (who, g) = of.remove(i.max(j));
                    let into = &mut of[i.min(j)];
                    into.0.extend(who);
                    into.1.names.extend(g.names);
                    into.1.files.extend(g.files);
                }
            }
        }
        fixed.dedup();
        let groups = of.into_iter().map(|(who, g)| Group { ids: who.into_iter().map(|i| here[i].id.clone()).collect(), ..g }).collect();
        let seen = sets::all(r, records)?.into_iter().map(|(_, at)| at).collect();
        Ok(Hunt { dir: r.dir.clone(), exe: r.exe.clone(), seen, before, groups, fixed, answers: vec![] })
    }

    /// Whether there is a file the search does not know, as after an update, or one is on that was off before.
    /// Such a file was on in every try or in none, so the answers say nothing about it.
    pub fn outdated(&self, r: &Runner, records: &[Record]) -> Result<bool> {
        let has = |l: &[PathBuf], p: &Path| l.iter().any(|x| same(x, p));
        Ok(sets::all(r, records)?.iter().any(|(f, at)| !has(&self.seen, at) || (f.enabled && !has(&self.before.files, at))))
    }

    pub fn len(&self) -> usize {
        self.groups.len()
    }
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    pub fn step(&self) -> Step {
        let mut said = self.answers.iter();
        let (mut good, mut suspects): (Vec<usize>, Vec<usize>) = (vec![], (0..self.groups.len()).collect());
        match said.next() {
            None => return Step::Try { on: vec![], suspects: suspects.len() },
            Some(true) => return Step::NotThese,
            Some(false) => {}
        }
        while suspects.len() > 1 {
            let rest = suspects.split_off(suspects.len() / 2);
            match said.next() {
                None => {
                    let all = suspects.len() + rest.len();
                    good.extend(suspects);
                    return Step::Try { on: good, suspects: all };
                }
                Some(true) => {}
                Some(false) => good.extend(std::mem::replace(&mut suspects, rest)),
            }
        }
        suspects.first().map_or(Step::NotThese, |i| Step::Found(*i))
    }

    pub fn names(&self, of: &[usize]) -> Vec<String> {
        of.iter().flat_map(|i| self.groups[*i].names.clone()).collect()
    }

    /// What must be on for the present step. Once the mod is found, everything but that one.
    /// Mods that came since the search began stay as they are.
    pub fn want(&self, r: &Runner, records: &[Record]) -> Result<Set> {
        let off = |i: &usize| match self.step() {
            Step::Try { on, .. } => !on.contains(i),
            Step::Found(x) => *i == x,
            Step::NotThese => true,
        };
        let parked: Vec<&Group> = (0..self.groups.len()).filter(off).map(|i| &self.groups[i]).collect();
        self.with_new(r, records, &parked)
    }

    /// Everything as it was before.
    pub fn back(&self, r: &Runner, records: &[Record]) -> Result<Set> {
        self.with_new(r, records, &[])
    }

    fn with_new(&self, r: &Runner, records: &[Record], parked: &[&Group]) -> Result<Set> {
        let has = |l: &[PathBuf], p: &Path| l.iter().any(|x| same(x, p));
        let mut files: Vec<PathBuf> = self.before.files.iter().filter(|f| !parked.iter().any(|g| has(&g.files, f))).cloned().collect();
        // An update of a mod that is off for this try is off too. It comes back on together with the mod.
        let mine = |f: &Path| records.iter().any(|x| x.owns(f) && self.groups.iter().any(|g| g.ids.contains(&x.id) && !parked.contains(&g)));
        for (f, at) in sets::all(r, records)? {
            if !has(&self.before.files, &at) && (f.enabled || (!has(&self.seen, &at) && mine(&f.path))) {
                files.push(at);
            }
        }
        Ok(Set { files, vise: self.before.vise })
    }

    pub fn rehome(&mut self, old: &Path, new: &Path) {
        for f in self.before.files.iter_mut().chain(self.groups.iter_mut().flat_map(|g| &mut g.files)).chain(&mut self.seen).chain([&mut self.dir, &mut self.exe]) {
            if let Some(to) = crate::relocate::shift(f, old, new) {
                *f = to;
            }
        }
    }
}

/// How many more times the game must be started at most, with this many mods in question.
pub fn tries(suspects: usize) -> u32 {
    suspects.next_power_of_two().trailing_zeros()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn of(n: usize) -> Hunt {
        Hunt { groups: (0..n).map(|i| Group { names: vec![i.to_string()], ..Default::default() }).collect(), ..Default::default() }
    }

    /// Play until there is an answer. `crash` says whether the game crashes with these on.
    fn play(mut h: Hunt, crash: impl Fn(&[usize]) -> bool) -> (Step, usize) {
        loop {
            match h.step() {
                Step::Try { on, suspects } => {
                    let left = if h.answers.is_empty() { 1 + tries(suspects) } else { tries(suspects) };
                    h.answers.push(crash(&on));
                    let next = match h.step() {
                        Step::Try { suspects, .. } => tries(suspects),
                        _ => 0,
                    };
                    assert!(next < left, "it promised at most {left}, and {next} are left after one");
                }
                end => return (end, h.answers.len()),
            }
        }
    }

    #[test]
    fn finds_every_single_mod_and_the_one_that_completes_a_pair() {
        for n in 1..=33 {
            for bad in 0..n {
                let (end, runs) = play(of(n), |on| on.contains(&bad));
                assert_eq!(end, Step::Found(bad), "{bad} of {n}");
                assert!(runs as u32 <= 1 + tries(n), "{runs} runs for {n}");
                for other in 0..bad {
                    let (end, _) = play(of(n), |on| on.contains(&bad) && on.contains(&other));
                    assert!(end == Step::Found(bad) || end == Step::Found(other), "{other} and {bad} of {n}: {end:?}");
                }
            }
        }
        assert_eq!(play(of(5), |_| true), (Step::NotThese, 1));
    }

    #[test]
    fn switches_real_files_and_puts_them_back() {
        let (_t, exe) = runner::tests::fixture();
        let dir = exe.parent().unwrap().to_path_buf();
        for f in ["mods/a.asi", "mods/b.asi", "mods/c.asi", "mods/off.asi.disabled", "plugins/p.asi", "scripts/s.luau"] {
            fs::write(dir.join(f), f).unwrap();
        }
        let look = || runner::inspect(&exe, None, None).unwrap();
        let on = || {
            let mut l: Vec<String> = sets::now(&look(), &[]).unwrap().files.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
            l.sort();
            l
        };
        let all = on();
        assert_eq!(all, ["a.asi", "b.asi", "c.asi", "p.asi", "s.luau"]);
        let mut h = Hunt::start(&look(), &[]).unwrap();
        assert_eq!(h.len(), 5, "one that was off is not in question");
        let go = |h: &Hunt| sets::apply(&look(), &[], &h.want(&look(), &[]).unwrap()).unwrap();
        go(&h);
        assert!(on().is_empty() && look().vise.unwrap().enabled, "the loader stays on");
        // It survives being written down, and a mod that is added meanwhile stays on.
        h = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        fs::write(dir.join("mods/new.asi"), "new").unwrap();
        while let Step::Try { .. } = h.step() {
            go(&h);
            assert!(on().contains(&"new.asi".into()));
            h.answers.push(on().contains(&"c.asi".into()));
        }
        let Step::Found(i) = h.step() else { panic!("{:?}", h.step()) };
        assert_eq!(h.names(&[i]), ["c.asi"]);
        go(&h);
        assert_eq!(on(), ["a.asi", "b.asi", "new.asi", "p.asi", "s.luau"], "all but the one that was found");
        sets::apply(&look(), &[], &h.back(&look(), &[]).unwrap()).unwrap();
        assert_eq!(on(), ["a.asi", "b.asi", "c.asi", "new.asi", "p.asi", "s.luau"]);
        assert!(dir.join("mods/off.asi.disabled").exists(), "what was off stays off");
    }

    #[test]
    fn a_mod_is_tested_with_the_one_it_needs() {
        let (_t, exe) = runner::tests::fixture();
        let dir = exe.parent().unwrap().to_path_buf();
        let rec = |id: &str, file: &str, needs: &[&str]| -> Record {
            let file = dir.join("mods").join(file);
            fs::write(&file, id).unwrap();
            serde_json::from_value(serde_json::json!({
                "id": id, "change": id, "info": crate::sources::ModInfo { uid: format!("gta6mods:{id}"), name: id.into(), ..Default::default() }, "version": null, "asset": "",
                "runnerDir": dir, "installedAt": "", "updatedAt": "", "files": [{ "path": file, "sha256": "", "slot": "native", "backup": null }], "dirs": [],
                "framework": if id == "loader" { Some("vicehook") } else { None }, "manifestId": null, "needs": needs, "builds": null, "seenBuild": null, "adopted": false, "report": null
            }))
            .unwrap()
        };
        let records = [rec("base", "base.asi", &[]), rec("alone", "alone.asi", &[]), rec("addon", "addon.asi", &["mod:base"]), rec("loader", "loader.asi", &[])];
        let h = Hunt::start(&runner::inspect(&exe, None, None).unwrap(), &records).unwrap();
        let mut names: Vec<_> = h.groups.iter().map(|g| { let mut n = g.names.clone(); n.sort(); n.join("+") }).collect();
        names.sort();
        assert_eq!((names, h.fixed.clone()), (vec!["addon+base".to_string(), "alone".into()], vec!["loader".to_string()]));
    }
}
