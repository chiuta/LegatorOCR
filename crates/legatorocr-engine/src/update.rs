//! The update check, only when the user asks for it (`legatorocr --check-update`, or
//! Help > Check for a new version in the window). It is read-only: the list of releases is read from
//! GitHub with the system `curl`, the version numbers are compared and the answer is reported.
//! Nothing is downloaded or installed, and nothing runs at start-up or in the background.

use anyhow::{bail, Context, Result};
use std::cmp::Ordering;
use std::process::Command;

use crate::mcp::{self, J};

/// The only host the check contacts; it sees the user's IP address.
pub const HOST: &str = "api.github.com";
/// Where the user gets a newer version from, by hand.
pub const RELEASES_PAGE: &str = "https://github.com/chiuta/LegatorOCR/releases";
const RELEASES_URL: &str = "https://api.github.com/repos/chiuta/LegatorOCR/releases?per_page=20";
const TAGS_URL: &str = "https://api.github.com/repos/chiuta/LegatorOCR/tags?per_page=30";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// No published version is newer than this one.
    Newest,
    /// A newer version exists (written without the leading `v`).
    Newer(String),
}

/// Ask GitHub whether a version newer than `current` has been released. Refused in sealed mode
/// (`--offline` / `LEGATOROCR_OFFLINE`) before anything is contacted.
pub fn check(current: &str) -> Result<Outcome> {
    crate::offline::refuse("the update check")?;
    check_with(current, curl_get)
}

fn check_with(current: &str, get: impl Fn(&str) -> Result<(u16, String)>) -> Result<Outcome> {
    let mine = parse_version(current).context("this build has no version number")?;
    let ask = |url: &str, field: &str| -> Result<Option<(Version, String)>> {
        let (status, body) = get(url)?;
        match status {
            200 => newest(&body, field),
            403 | 429 => bail!(
                "{HOST} refused the request (HTTP {status}), usually its limit of 60 requests an \
                 hour from one address; try again later"
            ),
            _ => bail!("{HOST} answered HTTP {status}"),
        }
    };
    // a project without releases still has its version tags
    let found = match ask(RELEASES_URL, "tag_name")? {
        Some(f) => Some(f),
        None => ask(TAGS_URL, "name")?,
    };
    let Some((version, name)) = found else {
        bail!("no published version was found on {HOST}");
    };
    Ok(if version > mine {
        Outcome::Newer(name)
    } else {
        Outcome::Newest
    })
}

/// The highest version in a GitHub reply: releases (`field` = `tag_name`; drafts skipped,
/// pre-releases kept) or tags (`name`). Names that are not versions are ignored.
fn newest(json: &str, field: &str) -> Result<Option<(Version, String)>> {
    let Some(J::Arr(items)) = mcp::parse(json) else {
        bail!("{HOST} sent a reply that is not a list");
    };
    let mut best: Option<(Version, String)> = None;
    for item in &items {
        if item.get("draft") == Some(&J::Bool(true)) {
            continue;
        }
        let Some(tag) = item.get(field).and_then(J::str) else {
            continue;
        };
        let Some(v) = parse_version(tag) else {
            continue;
        };
        if best.as_ref().is_none_or(|(b, _)| v > *b) {
            best = Some((v, tag.strip_prefix('v').unwrap_or(tag).to_string()));
        }
    }
    Ok(best)
}

/// One dot-separated part of a pre-release label. The order of the variants is the SemVer rule:
/// numbers come before words, and numbers compare as numbers (`alpha.10` > `alpha.9`).
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Pre {
    Num(u64),
    Word(String),
}

#[derive(Debug, PartialEq, Eq)]
struct Version {
    /// `1.2.0` is kept as `[1, 2]`, so that it equals `1.2`.
    core: Vec<u64>,
    pre: Vec<Pre>,
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core
            .cmp(&other.core)
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                // the final release is newer than any of its pre-releases
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                _ => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn number(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// `v1.2.3`, `1.2.3-pre.4`, `0.2.0-alpha.10+build` → a comparable version; anything else
/// (`engine-v1.0`, `nightly`) → `None`.
fn parse_version(tag: &str) -> Option<Version> {
    let t = tag.strip_prefix('v').unwrap_or(tag);
    let t = t.split('+').next()?;
    let (core, pre) = match t.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (t, None),
    };
    let mut core = core.split('.').map(number).collect::<Option<Vec<_>>>()?;
    while core.len() > 1 && core.last() == Some(&0) {
        core.pop();
    }
    let pre = match pre {
        None => Vec::new(),
        Some(p) => p
            .split('.')
            .map(|part| match number(part) {
                Some(n) => Some(Pre::Num(n)),
                None if part.is_empty() => None,
                None => Some(Pre::Word(part.to_string())),
            })
            .collect::<Option<Vec<_>>>()?,
    };
    Some(Version { core, pre })
}

/// GET with the system `curl` (the program has no HTTP or TLS code of its own): status and body.
fn curl_get(url: &str) -> Result<(u16, String)> {
    let mut c = Command::new("curl");
    c.args([
        "--silent",
        "--show-error",
        "--location",
        "--max-redirs",
        "3",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "15",
        "--max-time",
        "60",
        "--user-agent",
        "LegatorOCR",
        "--header",
        "Accept: application/vnd.github+json",
        "--write-out",
        "\n%{http_code}",
        "--url",
        url,
    ]);
    #[cfg(windows)]
    {
        // A GUI app must not flash a console window.
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = c
        .output()
        .context("cannot run curl (needed for the update check)")?;
    if !out.status.success() {
        bail!(
            "cannot reach {HOST}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    split_reply(&String::from_utf8_lossy(&out.stdout))
}

/// `curl --write-out "\n%{http_code}"` output → (status, body).
fn split_reply(out: &str) -> Result<(u16, String)> {
    let (body, code) = out.rsplit_once('\n').context("curl gave no reply")?;
    let status = code.trim().parse().context("curl gave no HTTP status")?;
    Ok((status, body.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        parse_version(s).unwrap_or_else(|| panic!("not a version: {s}"))
    }

    #[test]
    fn versions_compare_like_semver() {
        let ascending = [
            "0.2.0-alpha",
            "0.2.0-alpha.9",
            "0.2.0-alpha.10",
            "0.2.0-alpha.beta",
            "0.2.0-pre.9",
            "0.2.0-pre.81",
            "v0.2.0",
            "0.2.9",
            "0.3.0",
            "0.3.1-pre.1",
            "0.3.1",
            "0.10.0",
            "1.0.0",
        ];
        for pair in ascending.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
        }
        assert_eq!(v("v1.2"), v("1.2.0"));
        assert_eq!(v("1.2.0+build.7"), v("1.2.0"));
    }

    #[test]
    fn only_tags_that_look_like_versions_count() {
        for bad in [
            "engine-v1.2.0",
            "nightly",
            "",
            "v",
            "vv1.0",
            "1..2",
            "1.2.x",
            "1.0.0-",
            "1.0.0-a..b",
            "-1.0",
        ] {
            assert!(parse_version(bad).is_none(), "{bad:?}");
        }
    }

    // shaped like the GitHub API reply, with what must be skipped
    const RELEASES: &str = r#"[
      {"tag_name":"v0.9.0","draft":true,"prerelease":false,"body":"not published"},
      {"tag_name":"engine-v9.0.0","draft":false,"prerelease":false},
      {"tag_name":"v0.3.2-pre.9","draft":false,"prerelease":true},
      {"tag_name":"v0.3.2-pre.10","draft":false,"prerelease":true,
       "body":"a \"quoted\" word, \u0103 and \ud83d\udce6","assets":[{"name":"x.zip","size":3}]},
      {"tag_name":"v0.3.0","draft":false,"prerelease":false,"author":{"login":"chiuta","id":1}}
    ]"#;

    /// A stand-in for GitHub: what the releases list and the tags list answer.
    fn server(
        releases: (u16, &'static str),
        tags: (u16, &'static str),
    ) -> impl Fn(&str) -> Result<(u16, String)> {
        move |url| {
            let (status, body) = if url == RELEASES_URL {
                releases
            } else {
                assert_eq!(url, TAGS_URL);
                tags
            };
            Ok((status, body.to_string()))
        }
    }

    #[test]
    fn a_newer_pre_release_is_offered_and_drafts_are_not() {
        let s = server((200, RELEASES), (500, ""));
        assert_eq!(
            check_with("0.3.1", &s).unwrap(),
            Outcome::Newer("0.3.2-pre.10".into())
        );
        assert_eq!(check_with("0.3.2", &s).unwrap(), Outcome::Newest);
        assert_eq!(check_with("0.3.2-pre.10", &s).unwrap(), Outcome::Newest);
    }

    #[test]
    fn without_releases_the_tags_are_read() {
        let tags = r#"[{"name":"v0.4.0"},{"name":"engine-v7"},{"name":"v0.5.0"}]"#;
        let s = server((200, "[]"), (200, tags));
        assert_eq!(
            check_with("0.4.0", &s).unwrap(),
            Outcome::Newer("0.5.0".into())
        );
        let none = server((200, "[]"), (200, "[]"));
        let e = check_with("0.4.0", &none).unwrap_err().to_string();
        assert!(e.contains("no published version"), "{e}");
    }

    #[test]
    fn errors_are_reported_not_guessed() {
        for (status, body, expected) in [
            (
                403,
                r#"{"message":"API rate limit exceeded"}"#,
                "60 requests",
            ),
            (500, "", "HTTP 500"),
            (200, r#"{"message":"Not Found"}"#, "not a list"),
            (200, "<html>", "not a list"),
        ] {
            let s = server((status, body), (status, body));
            let e = check_with("0.3.1", &s).unwrap_err().to_string();
            assert!(e.contains(expected), "{status}: {e}");
        }
        let offline = |_: &str| -> Result<(u16, String)> { bail!("cannot reach {HOST}") };
        assert!(check_with("0.3.1", offline).is_err());
    }

    #[test]
    fn the_status_is_the_last_line_of_curl_output() {
        assert_eq!(
            split_reply("[\n{}\n]\n200").unwrap(),
            (200, "[\n{}\n]".to_string())
        );
        assert!(split_reply("").is_err());
        assert!(split_reply("body\nnot-a-number").is_err());
    }
}
