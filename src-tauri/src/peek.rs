//! Looks at the list of files at the end of a ZIP on the web, so a modpack's page can name the programs in
//! its mods before anything is downloaded. Best effort: `prepare_now` looks again at every file.

use std::time::Duration;

use crate::net::Net;

/// Holds the end record and, for most mods, the whole list.
const TAIL: u64 = 128 << 10;
const MOST: u32 = 8 << 20;

/// Every file in the archive with its unpacked size. `None` when the server or the archive does not say.
pub async fn files(net: &Net, url: &str) -> Option<Vec<(String, u64)>> {
    tokio::time::timeout(Duration::from_secs(15), async {
        // GitHub's file store does not answer "the last bytes", so the size comes first.
        let size: u64 = {
            let r = net.client.get(url).header("Range", "bytes=0-0").send().await.ok().filter(|r| r.status().as_u16() == 206)?;
            r.headers().get("content-range")?.to_str().ok()?.rsplit('/').next()?.parse().ok()?
        };
        let tail = part(net, url, &format!("bytes={}-{}", size.saturating_sub(TAIL), size.checked_sub(1)?)).await?;
        let (at, len, end) = list(&tail)?;
        match end.checked_sub(len as usize) {
            Some(from) => names(&tail[from..end]),
            None if len <= MOST => names(&part(net, url, &format!("bytes={at}-{}", at as u64 + len as u64 - 1)).await?),
            None => None,
        }
    })
    .await
    .ok()?
}

/// Whether the server with the file can be reached at all. The error names the one that cannot, if that is known.
pub async fn answers(net: &Net, url: &str) -> Result<(), Option<String>> {
    match tokio::time::timeout(Duration::from_secs(10), net.client.get(url).header("Range", "bytes=0-0").send()).await {
        Ok(Ok(r)) if r.status().is_success() => Ok(()),
        Ok(Err(e)) if e.is_connect() => Err(crate::net::holder(url).await.map(|host| crate::net::friendly(&host, &e).to_string())),
        _ => Err(None),
    }
}

async fn part(net: &Net, url: &str, range: &str) -> Option<Vec<u8>> {
    let r = net.client.get(url).header("Range", range).send().await.ok()?;
    // Any other answer is the whole file, which is not read here.
    if r.status().as_u16() != 206 || r.content_length().is_none_or(|n| n > MOST as u64) {
        return None;
    }
    Some(r.bytes().await.ok()?.to_vec())
}

fn number(b: &[u8], at: usize, bytes: usize) -> Option<u32> {
    Some(b.get(at..at + bytes)?.iter().rev().fold(0, |n, x| n << 8 | *x as u32))
}

/// Where the list starts in the file, its length, and where it ends in `tail`.
fn list(tail: &[u8]) -> Option<(u32, u32, usize)> {
    let end = tail.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let (len, at) = (number(tail, end + 12, 4)?, number(tail, end + 16, 4)?);
    (at != u32::MAX && len != u32::MAX && len > 0).then_some((at, len, end))
}

fn names(mut list: &[u8]) -> Option<Vec<(String, u64)>> {
    let mut out = vec![];
    while list.starts_with(b"PK\x01\x02") {
        let size = |at| number(list, at, 2).map(|n| n as usize);
        let (name, extra, comment) = (size(28)?, size(30)?, size(32)?);
        let text = String::from_utf8_lossy(list.get(46..46 + name)?).into_owned();
        if !text.ends_with('/') {
            out.push((text, number(list, 24, 4)? as u64));
        }
        list = list.get(46 + name + extra + comment..)?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy;

    #[test]
    fn a_program_shows_in_the_list_of_a_zip() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("m.zip");
        let look = |files: &[(&str, &[u8])]| {
            crate::archive::tests::make_zip(&p, files);
            let b = std::fs::read(&p).unwrap();
            let (at, len, end) = list(&b).unwrap();
            assert_eq!(at as usize + len as usize, end);
            names(&b[at as usize..end]).unwrap().into_iter().map(|(f, _)| f).find(|f| policy::is_program(f))
        };
        assert_eq!(look(&[("plugins/a.asi", b"MZ"), ("tool/Setup.EXE", b"MZ"), ("b.txt", b"")]).as_deref(), Some("tool/Setup.EXE"));
        assert_eq!(look(&[("plugins/a.asi", b"MZ"), ("exe.txt", b"PK")]), None);
        assert!(list(b"no archive").is_none() && names(b"PK\x01\x02short").is_none());
        assert_eq!(names(b"PK\x05\x06"), Some(vec![]));
    }

    #[tokio::test]
    async fn a_file_on_a_site_that_cannot_be_reached_names_that_site() {
        let t = tempfile::tempdir().unwrap();
        let net = Net::new(t.path().into(), None).unwrap();
        let away = "HTTP/1.1 302 Found\r\nLocation: http://files.invalid/m.zip\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        // Asked twice: by the check, and to learn where the file is.
        let (host, _seen) = crate::net::tests::stand_in(vec![away.into(), away.into()]);
        let why = answers(&net, &format!("http://{host}/m.zip")).await.unwrap_err().unwrap();
        assert!(why.starts_with("Could not reach files.invalid."), "{why}");
    }

    #[tokio::test]
    #[ignore = "asks GitHub"]
    async fn a_real_mod_with_its_own_installer() {
        let t = tempfile::tempdir().unwrap();
        let net = Net::new(t.path().into(), None).unwrap();
        for (url, own) in [("https://github.com/jojohanse/mandy-total-replace/releases/download/v2.1.0/mandy-total-2.1.0.zip", true), ("https://github.com/zbgc/real-miami-signage/releases/download/v2.3.4/Real-Miami-Signage-v2.3.4.zip", false)] {
            let all: Vec<String> = files(&net, url).await.unwrap().into_iter().map(|(f, _)| f).collect();
            assert_eq!(policy::needs_own_installer(&all), own, "{url}");
        }
    }

    #[tokio::test]
    #[ignore = "asks GitHub"]
    async fn real_releases() {
        let t = tempfile::tempdir().unwrap();
        let net = Net::new(t.path().into(), None).unwrap();
        for repo in ["SlopCityMods/RadioImporterVI", "ThiagoTodeschini/radio-swap-vi", "abyssalcurse/Patchbay", "d1ll3x3/FPVI", "Vausito/extras-menu", "JamesCicada/unlock-doors"] {
            let m = crate::sources::ModInfo { forge: "github".into(), repo: repo.into(), ..Default::default() };
            let all = crate::sources::forge::releases(&net, &m, false).await.unwrap();
            let (_, a) = crate::sources::forge::best(&all).unwrap();
            let at = std::time::Instant::now();
            println!("@@ {repo} {} {} MB -> {:?} in {:.1} s", a.name, a.size >> 20, files(&net, &a.url).await.and_then(|all| all.into_iter().map(|(f, _)| f).find(|f| policy::is_program(f))), at.elapsed().as_secs_f32());
        }
    }
}
