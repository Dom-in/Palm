//! The public servers of AmericasM (<https://americasm.tech>), a multiplayer for GTA VI. It is a program of its own:
//! Palm reads the list of servers while the user looks at it, and hands a chosen one to the AmericasM that is already
//! on this PC. Palm neither brings nor downloads it.
//!
//! What a server says about itself is written by whoever runs it: it is shortened, cleaned and shown as plain text.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::Value;
use tauri::State as Tauri;

use crate::app::{App, Res, text};

const LIST: &str = "https://americasm.tech/v1/directory";
/// A longer answer is not the list.
const LIST_MOST: usize = 4 << 20;
const SERVERS_MOST: usize = 500;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Server {
    id: String,
    name: String,
    about: String,
    tags: Vec<String>,
    players: u32,
    places: u32,
    /// Only players its owner let in can join.
    whitelist: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Servers {
    servers: Vec<Server>,
    fetched_at: u64,
    /// The site could not be asked, so this is the list from last time.
    stale: bool,
    /// Whether AmericasM is on this PC.
    installed: bool,
}

/// `cta:` and 32 lowercase hexadecimal digits.
fn is_id(id: &str) -> bool {
    id.strip_prefix("cta:").is_some_and(|hex| hex.len() == 32 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// One line of at most `most` letters, without control characters or those that turn the direction of the text.
fn clean(text: &str, most: usize) -> String {
    let plain: String = text
        .chars()
        .map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { ' ' } else { c })
        .filter(|c| !matches!(c, '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))
        .collect();
    let line = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most {
        return line;
    }
    let cut: String = line.chars().take(most).collect();
    format!("{}…", cut.trim_end())
}

/// The servers of the answer, the fullest first. One that is not well formed is left out.
fn read(answer: &[u8]) -> Result<Vec<Server>> {
    let all: Vec<Value> = serde_json::from_slice(answer).ok().context("The server list of AmericasM could not be read. Try again later.")?;
    let mut seen = HashSet::new();
    let mut servers: Vec<Server> = all
        .iter()
        .filter_map(|s| {
            let id = s["server_id"].as_str().filter(|id| is_id(id))?;
            let name = clean(s["name"].as_str()?, 80);
            if name.is_empty() || !seen.insert(id) {
                return None;
            }
            let count = |key: &str| s[key].as_u64().filter(|n| *n <= 100_000).unwrap_or(0) as u32;
            let tags = s["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|t| clean(t, 24)).filter(|t| !t.is_empty());
            Some(Server {
                id: id.into(),
                name,
                about: clean(s["description"].as_str().unwrap_or_default(), 200),
                tags: tags.take(5).collect(),
                players: count("players"),
                places: count("max_players"),
                whitelist: s["whitelisted"].as_bool().unwrap_or(false),
            })
        })
        .collect();
    servers.sort_by_key(|s| std::cmp::Reverse(s.players));
    servers.truncate(SERVERS_MOST);
    Ok(servers)
}

fn link(id: &str) -> Result<String> {
    ensure!(is_id(id), "This is no server of AmericasM");
    Ok(format!("americasm://connect/{id}"))
}

/// The program in the command Windows keeps for a kind of link: `"C:\...\AmericasM.exe" --connect-uri "%1"`.
fn program_of(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split_once('"')?.0,
        None => command.split_whitespace().next()?,
    };
    (!program.is_empty()).then(|| program.into())
}

/// AmericasM is here when Windows has a program for its links and that program is still in its place.
fn installed() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW};
    let key: Vec<u16> = r"americasm\shell\open\command".encode_utf16().chain([0]).collect();
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    // SAFETY: the name ends in a zero, no value name asks for the default one, and `len` is the size of `buf` in bytes.
    let code = unsafe { RegGetValueW(HKEY_CLASSES_ROOT, key.as_ptr(), std::ptr::null(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
    let command = String::from_utf16_lossy(&buf[..(len as usize / 2).min(buf.len())]);
    code == 0 && program_of(command.trim_end_matches('\0')).as_deref().is_some_and(Path::is_file)
}

/// Asked only while the page is open. The same list serves for a minute, also when refreshed.
#[tauri::command]
pub async fn servers_list(s: Tauri<'_, App>) -> Res<Servers> {
    let got = s.net.get(LIST, 60, LIST_MOST, false).await.map_err(text)?;
    Ok(Servers { servers: read(&got.bytes).map_err(text)?, fetched_at: got.fetched_at, stale: got.stale.is_some(), installed: installed() })
}

/// Opens AmericasM on that server, the way Windows opens any link. It connects and starts the game by itself.
#[tauri::command(async)]
pub fn server_join(id: String) -> Res<()> {
    let link = link(&id).map_err(text)?;
    if !installed() {
        return Err("AmericasM is not installed on this PC.".into());
    }
    std::process::Command::new("rundll32.exe").arg("url.dll,FileProtocolHandler").arg(link).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn id(n: u32) -> String {
        format!("cta:{n:032x}")
    }

    #[test]
    fn the_fullest_server_comes_first() {
        let list = json!([
            { "server_id": id(1), "name": "Empty", "players": 0, "max_players": 64, "tags": ["rp"], "server_version": "6.4.2" },
            { "server_id": id(2), "name": "Busy", "description": "Serious RP", "players": 6, "max_players": 128, "tags": ["rp", 7, "", "eu"], "whitelisted": true },
        ]);
        let servers = read(list.to_string().as_bytes()).unwrap();
        assert_eq!(servers[0], Server { id: id(2), name: "Busy".into(), about: "Serious RP".into(), tags: vec!["rp".into(), "eu".into()], players: 6, places: 128, whitelist: true });
        assert_eq!(servers[1].name, "Empty");
    }

    #[test]
    fn a_malformed_server_does_not_spoil_the_others() {
        let list = json!([
            null, "text", {}, { "server_id": "cta:../../x", "name": "Path" }, { "server_id": id(1) }, { "server_id": id(2), "name": " \u{202e}\n" },
            { "server_id": id(3), "name": "Kept", "players": -4, "max_players": "64", "tags": "rp", "description": 7, "whitelisted": "yes" },
            { "server_id": id(3), "name": "Again" },
        ]);
        let servers = read(list.to_string().as_bytes()).unwrap();
        assert_eq!(servers, [Server { id: id(3), name: "Kept".into(), about: String::new(), tags: vec![], players: 0, places: 0, whitelist: false }]);
        for answer in ["", "{\"error\":1}", "<html>"] {
            assert!(read(answer.as_bytes()).is_err(), "{answer}");
        }
    }

    #[test]
    fn what_a_server_says_is_one_short_plain_line() {
        assert_eq!(clean("a\u{0}b\r\n\t c\u{202e}d\u{200b}", 80), "a b cd");
        assert_eq!(clean("🌴🌴🌴🌴", 3), "🌴🌴🌴…");
        assert_eq!(clean("ab cd", 3), "ab…");
    }

    #[test]
    fn only_a_whole_id_goes_into_the_link() {
        assert_eq!(link(&id(10)).unwrap(), format!("americasm://connect/{}", id(10)));
        for bad in [String::new(), "cta:1".into(), id(10).to_uppercase(), format!("{} ", id(1)), format!("{}&x=1", id(1)), format!("{}\" --x", id(1))] {
            assert!(link(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_program_is_taken_from_the_command_of_the_link() {
        assert_eq!(program_of(r#""C:\A b\AmericasM.exe" --connect-uri "%1""#), Some(r"C:\A b\AmericasM.exe".into()));
        assert_eq!(program_of(r"C:\AmericasM.exe %1"), Some(r"C:\AmericasM.exe".into()));
        for bad in ["", "  ", "\"", "\"\" %1"] {
            assert_eq!(program_of(bad), None, "{bad}");
        }
    }
}
