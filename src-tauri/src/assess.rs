//! What Palm itself can tell about the files of a download, without running any of them: who signed
//! a program, what it is for, what it is able to do, and whether it holds a known sign of malware.
//!
//! An unknown program is `Unverified`, never "malicious". `High` needs a sign that no mod has a reason
//! for. Nothing here ever says "safe".

use std::{collections::BTreeMap, fs, path::Path, sync::LazyLock};

use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{fsx, modpacks, policy};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    /// It holds a sign of malware.
    High,
    /// Nothing speaks against it, and nothing says who made it or what for.
    Unverified,
    /// Its purpose or its publisher is known.
    Expected,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assessed {
    pub file: String,
    pub size: u64,
    pub sha256: String,
    pub class: Class,
    /// What its name suggests, and where it lies: see `modpacks::Found`.
    pub kind: &'static str,
    pub place: &'static str,
    /// The mod author's own words about it.
    pub said: Option<String>,
    /// Who signed it, when Windows accepts the signature.
    pub signer: Option<String>,
    /// What it is able to do. Ordinary programs do these things too.
    pub can: Vec<String>,
    /// Signs of malware.
    pub signs: Vec<String>,
}

/// What the contents of a file say. The same contents always say the same, so it is kept by checksum.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Look {
    signer: Option<String>,
    can: Vec<String>,
    signs: Vec<String>,
}

/// Raise this when the rules below change: everything is looked at again.
const RULES: u32 = 1;
const FILE: &str = "assessed.json";
/// More is no mod file, and reading it takes too long.
const MOST: u64 = 64 << 20;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    rules: u32,
    files: BTreeMap<String, Look>,
    /// Downloads Windows Security found nothing in, and its definitions at that time.
    clean: BTreeMap<String, String>,
}

impl Seen {
    pub fn load(data: &Path) -> Self {
        let old: Self = fsx::read_json(&data.join(FILE)).unwrap_or_default();
        // shortcut: starts over past 5000 files, drop the oldest first if that ever slows anyone down.
        if old.rules == RULES && old.files.len() + old.clean.len() < 5000 { old } else { Self { rules: RULES, ..Default::default() } }
    }
    pub fn save(&self, data: &Path) -> Result<()> {
        fsx::write_json(&data.join(FILE), self)
    }
    /// The same contents were scanned with the same definitions.
    pub fn is_clean(&self, sha256: &str, definitions: Option<&str>) -> bool {
        definitions.is_some() && self.clean.get(sha256).map(String::as_str) == definitions
    }
    pub fn note_clean(&mut self, sha256: &str, definitions: String) {
        self.clean.insert(sha256.into(), definitions);
    }
}

const SCRIPTS: &[&str] = &["bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "hta", "reg"];

fn ext(f: &str) -> String {
    f.trim_end_matches(['.', ' ']).rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

const HIDES: &str = "Its name hides what kind of file it is.";
const DEFENDER: &str = "It holds commands that switch off or weaken Windows Security.";
const BACKUPS: &str = "It holds commands that delete the backups of Windows, as ransomware does.";
const PASSWORDS: &str = "It looks for the passwords saved in several browsers.";
const TOKENS: &str = "It looks for the sign-in of the Discord app.";
const ENCODED: &str = "It runs commands that are hidden by encoding.";

/// Signs in lower-case contents. Each names something no mod has a reason for. Common abilities, such as
/// using the internet, are no signs: see `abilities`.
fn signs(text: &[u8], script: bool) -> Vec<String> {
    let has = |w: &str| find(text, w);
    let mut out = vec![];
    if has("disablerealtimemonitoring") || has("disableantispyware") || has("add-mppreference") && has("-exclusion") {
        out.push(DEFENDER);
    }
    if has("vssadmin delete shadows") || has("vssadmin.exe delete shadows") || has("shadowcopy delete") {
        out.push(BACKUPS);
    }
    let browsers = [r"\google\chrome\user data", r"\microsoft\edge\user data", r"\bravesoftware\brave-browser\user data", r"\opera software\opera"];
    if has("login data") && browsers.iter().filter(|b| has(b)).count() > 1 {
        out.push(PASSWORDS);
    }
    if has(r"discord\local storage\leveldb") {
        out.push(TOKENS);
    }
    static HIDDEN: LazyLock<regex::bytes::Regex> = LazyLock::new(|| regex::bytes::Regex::new(r"(?-u)(?:powershell|pwsh)(?:\.exe)?[^\r\n]{0,200}\s-e(?:nc|ncodedcommand|c)?\s+[a-z0-9+/=]{40}").unwrap());
    if script && HIDDEN.is_match(text) {
        out.push(ENCODED);
    }
    out.into_iter().map(str::to_owned).collect()
}

/// What a program is able to do, by the names it holds. Not what it does.
fn abilities(text: &[u8]) -> Vec<String> {
    let any = |w: &[&str]| w.iter().any(|w| find(text, w));
    [
        (any(&["winhttp.dll", "wininet.dll", "ws2_32.dll", "system.net.http"]), "use the internet"),
        (any(&["createprocessw", "createprocessa", "shellexecute", "system.diagnostics.process"]), "start other programs"),
        (any(&[r"currentversion\run", "schtasks /create", "schtasks.exe /create"]), "start by itself with Windows"),
        (any(&["requireadministrator"]), "ask for administrator rights"),
        (any(&["writeprocessmemory", "createremotethread"]), "change other running programs"),
    ]
    .into_iter()
    .filter(|(yes, _)| *yes)
    .map(|(_, what)| what.to_owned())
    .collect()
}

fn find(text: &[u8], what: &str) -> bool {
    // Much faster than comparing windows of bytes, on files of many megabytes.
    regex::bytes::Regex::new(&regex::escape(what)).is_ok_and(|r| r.is_match(text))
}

fn look(path: &Path, name: &str) -> Look {
    let program = policy::is_program(name);
    let signer = if program { signer(path) } else { None };
    let small = fs::metadata(path).is_ok_and(|m| m.len() <= MOST);
    let Some(mut text) = small.then(|| fs::read(path).ok()).flatten() else { return Look { signer, ..Default::default() } };
    // Without the zeroes, Windows' two-byte texts read like plain ones.
    text.retain(|b| *b != 0);
    text.make_ascii_lowercase();
    Look { signer, can: if program { abilities(&text) } else { vec![] }, signs: signs(&text, SCRIPTS.contains(&ext(name).as_str())) }
}

/// Look at every file of an unpacked download that Windows or the game could run.
pub fn files(stage: &Path, seen: &mut Seen) -> Result<Vec<Assessed>> {
    let all: Vec<(String, u64)> = fsx::walk(stage)?.into_iter().map(|f| { let n = fs::metadata(stage.join(&f)).map_or(0, |m| m.len()); (f, n) }).collect();
    let readme: String = all
        .iter()
        .filter(|(f, size)| *size < 1 << 20 && f.to_ascii_lowercase().rsplit('/').next().is_some_and(|n| n.starts_with("readme")) && ["md", "txt"].contains(&ext(f).as_str()))
        .filter_map(|(f, _)| fs::read(stage.join(f)).ok())
        .map(|b| String::from_utf8_lossy(&b).into_owned() + "\n")
        .collect();
    let mut out = vec![];
    for (f, size) in &all {
        let program = policy::is_program(f);
        if !program && !["asi", "dll", "sys"].contains(&ext(f).as_str()) && !SCRIPTS.contains(&ext(f).as_str()) {
            continue;
        }
        let path = stage.join(f);
        let sha256 = fsx::sha256_file(&path)?;
        // Scripts and programs are read by other rules than libraries, so the kind is part of the key.
        let l = seen.files.entry(format!("{sha256}.{}", ext(f))).or_insert_with(|| look(&path, f)).clone();
        let mut signs = l.signs;
        if modpacks::disguised(f) {
            signs.insert(0, HIDES.into());
        }
        let (kind, said) = if program { (modpacks::kind(f), modpacks::said(&readme, f)) } else { ("unknown", None) };
        let class = if !signs.is_empty() {
            Class::High
        } else if l.signer.is_some() || said.is_some() || kind != "unknown" {
            Class::Expected
        } else {
            Class::Unverified
        };
        out.push(Assessed { file: f.clone(), size: *size, sha256, class, kind, place: modpacks::place(f, &all), said, signer: l.signer, can: l.can, signs });
    }
    Ok(out)
}

/// Marks a program as coming from the internet, as a browser does, so that Windows checks its reputation
/// when somebody starts it. Unpacking loses that mark. Only disks that cannot hold it go without.
pub fn mark(path: &Path) {
    let mut to = path.as_os_str().to_owned();
    to.push(":Zone.Identifier");
    let _ = fs::write(to, "[ZoneTransfer]\r\nZoneId=3\r\n");
}

/// Who signed the program, when Windows accepts the signature. Nothing is asked over the internet, so a
/// certificate withdrawn lately still counts.
pub fn signer(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Security::{
        Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW},
        WinTrust::*,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: plain data, for which all zeroes is a valid value.
    let (mut file, mut data): (WINTRUST_FILE_INFO, WINTRUST_DATA) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    file.cbStruct = size_of::<WINTRUST_FILE_INFO>() as u32;
    file.pcwszFilePath = wide.as_ptr();
    data.cbStruct = size_of::<WINTRUST_DATA>() as u32;
    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    data.Anonymous.pFile = &mut file;
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    data.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL;
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let none = -1isize as _;
    // SAFETY: the path and both structures outlive the calls. What the state points to is only read before it is closed.
    unsafe {
        let trusted = WinVerifyTrust(none, &mut action, (&raw mut data).cast()) == 0;
        let mut name = None;
        if trusted {
            let state = WTHelperProvDataFromStateData(data.hWVTStateData);
            let sgnr = if state.is_null() { std::ptr::null_mut() } else { WTHelperGetProvSignerFromChain(state, 0, 0, 0) };
            let cert = if sgnr.is_null() { std::ptr::null_mut() } else { WTHelperGetProvCertFromChain(sgnr, 0) };
            if !cert.is_null() {
                let mut buf = [0u16; 256];
                let n = CertGetNameStringW((*cert).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), buf.as_mut_ptr(), buf.len() as u32);
                name = Some(String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)])).filter(|n| !n.is_empty());
            }
        }
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(none, &mut action, (&raw mut data).cast());
        name
    }
}

static GENERIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:!ml|!cl|[.!]gen(?:!\w+)?)$").unwrap());
static UNWANTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:PUA\w*|Program|Adware|HackTool|SoftwareBundler|BrowserModifier|MonitoringTool|Misleading|App):").unwrap());

/// How much a name from Windows Security says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Grade {
    /// Potentially unwanted software, not malware.
    Unwanted,
    /// An automatic or generic detection: it resembles malware.
    Guess,
    /// Windows gave no name.
    Unnamed,
    /// A specific, known threat.
    Confirmed,
}

/// The worst of the names, parted by commas.
pub fn grade(threat: Option<&str>) -> Grade {
    let one = |n: &str| {
        if !n.contains(':') {
            Grade::Unnamed
        } else if UNWANTED.is_match(n) {
            Grade::Unwanted
        } else if GENERIC.is_match(n) {
            Grade::Guess
        } else {
            Grade::Confirmed
        }
    };
    threat.map_or(Grade::Unnamed, |t| t.split(',').map(|n| one(n.trim())).max().unwrap_or(Grade::Unnamed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for (f, body) in files {
            let p = t.path().join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, body).unwrap();
        }
        t
    }
    fn class(all: &[Assessed], f: &str) -> Class {
        all.iter().find(|a| a.file == f).unwrap().class
    }

    #[test]
    fn a_detection_is_graded_by_its_name() {
        // As Windows Security named real mods on 2026-12-21 to 2026-12-28.
        for n in ["Trojan:Win32/Wacatac.B!ml", "Behavior:Win32/DefenseEvasion.A!ml", "Trojan:Win32/Posilod.CA!cl", "Trojan:Win32/Bearfoos.A!ml, Trojan:Script/Wacatac.H!ml", "Trojan:Win32/Agent.gen"] {
            assert_eq!(grade(Some(n)), Grade::Guess, "{n}");
        }
        assert_eq!(grade(Some("PUA:Win32/Packunwan")), Grade::Unwanted);
        assert_eq!(grade(Some("Virus:DOS/EICAR_Test_File")), Grade::Confirmed);
        assert_eq!(grade(Some("Trojan:Win32/Wacatac.B!ml, Trojan:Win32/Cloxer")), Grade::Confirmed, "the worst counts");
        assert_eq!((grade(None), grade(Some("a threat"))), (Grade::Unnamed, Grade::Unnamed));
    }

    #[test]
    fn an_unknown_program_is_unverified_and_only_signs_make_it_dangerous() {
        let wide = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let t = stage(&[
            ("mods/a.asi", b"MZ winhttp.dll CreateProcessW"),
            ("mods/a/thing.exe", b"MZ winhttp.dll CreateProcessW"),
            ("mods/a/TexConvert.exe", b"MZ"),
            ("mods/a/helper.exe", b"MZ"),
            ("mods/b.asi", &wide("Set-MpPreference -DisableRealtimeMonitoring $true")),
            ("Readme.txt.exe", b"MZ"),
            ("install.bat", b"copy mods\\a.asi \"%1\"\r\npause"),
            ("evil.cmd", b"vssadmin delete shadows /all /quiet"),
            ("README.md", b"# A\n- `helper.exe` reads the current song from Spotify.\n"),
        ]);
        let all = files(t.path(), &mut Seen::default()).unwrap();
        assert_eq!([class(&all, "mods/a.asi"), class(&all, "mods/a/thing.exe"), class(&all, "install.bat")], [Class::Unverified; 3], "unknown is not dangerous");
        assert_eq!([class(&all, "mods/a/TexConvert.exe"), class(&all, "mods/a/helper.exe")], [Class::Expected; 2]);
        assert_eq!([class(&all, "mods/b.asi"), class(&all, "Readme.txt.exe"), class(&all, "evil.cmd")], [Class::High; 3]);
        assert_eq!(all.iter().find(|a| a.file == "mods/a/thing.exe").unwrap().can, ["use the internet", "start other programs"]);
    }

    #[test]
    fn a_changed_file_is_looked_at_again_and_an_unchanged_one_is_not() {
        let t = stage(&[("mods/a.asi", b"MZ fine")]);
        let mut seen = Seen::load(t.path());
        assert_eq!(class(&files(&t.path().join("mods"), &mut seen).unwrap(), "a.asi"), Class::Unverified);
        // Only a kept answer can say this.
        seen.files.values_mut().for_each(|l| l.signs = vec!["kept".into()]);
        seen.note_clean("ab", "1.2".into());
        seen.save(t.path()).unwrap();
        let mut seen = Seen::load(t.path());
        assert_eq!(files(&t.path().join("mods"), &mut seen).unwrap()[0].signs, ["kept"]);
        fs::write(t.path().join("mods/a.asi"), "MZ DisableRealtimeMonitoring").unwrap();
        assert_eq!(files(&t.path().join("mods"), &mut seen).unwrap()[0].signs, [DEFENDER]);
        assert!(seen.is_clean("ab", Some("1.2")) && !seen.is_clean("ab", Some("1.3")) && !seen.is_clean("ab", None) && !seen.is_clean("cd", Some("1.2")));
    }

    #[test]
    fn a_signature_names_its_publisher_and_a_changed_file_loses_it() {
        // Signed inside the file itself on every Windows with Defender.
        let real = Path::new(&std::env::var_os("ProgramFiles").unwrap()).join(r"Windows Defender\MpCmdRun.exe");
        assert!(signer(&real).is_some_and(|n| n.contains("Microsoft")), "{:?}", signer(&real));
        let t = tempfile::tempdir().unwrap();
        let copy = t.path().join("x.exe");
        let mut b = fs::read(&real).unwrap();
        let at = b.len() / 3;
        b[at] ^= 1;
        fs::write(&copy, b).unwrap();
        assert_eq!(signer(&copy), None);
        fs::write(&copy, "MZ").unwrap();
        assert_eq!(signer(&copy), None);
    }

    #[test]
    fn a_marked_program_keeps_its_contents_and_the_mark_travels_with_a_copy() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a.exe"), t.path().join("b.exe"));
        fs::write(&a, "MZ").unwrap();
        mark(&a);
        fs::copy(&a, &b).unwrap();
        assert_eq!(fs::read(&b).unwrap(), b"MZ");
        assert!(fs::read_to_string(format!("{}:Zone.Identifier", b.display())).unwrap().contains("ZoneId=3"));
    }

    /// `PALM_ARCHIVES`: a folder of real downloads. None may look dangerous.
    #[test]
    #[ignore = "reads real downloads: PALM_ARCHIVES=<folder>"]
    fn real_mods() {
        for e in fs::read_dir(std::env::var("PALM_ARCHIVES").unwrap()).unwrap().flatten().filter(|e| e.path().is_file()) {
            let t = tempfile::tempdir().unwrap();
            let name = e.file_name().to_string_lossy().into_owned();
            if let Err(e) = crate::archive::extract(&e.path(), &t.path().join("s")) {
                println!("@@ {name}: {e:#}");
                continue;
            }
            let at = std::time::Instant::now();
            let all = match files(&t.path().join("s"), &mut Seen::default()) {
                Ok(all) => all,
                Err(e) => {
                    println!("@@ {name}: {}", fsx::explain(&e));
                    continue;
                }
            };
            println!("@@ {name}: {} files, {} high, {:.1} s", all.len(), all.iter().filter(|a| a.class == Class::High).count(), at.elapsed().as_secs_f32());
            for a in all.iter().filter(|a| a.class == Class::High || policy::is_program(&a.file)) {
                println!("@@    {:?} {} | {} {} | signer {:?} | said {:?} | can {:?} | {:?}", a.class, a.file, a.kind, a.place, a.signer, a.said, a.can, a.signs);
            }
        }
    }
}
