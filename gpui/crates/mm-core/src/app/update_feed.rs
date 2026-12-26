//! What a release's update feed says, and where the feeds are: the files electron-updater 6 reads
//! in the released 5.x copies (latest.yml, beta.yml, and their -linux twins), read the same way,
//! so one release serves both builds.
//!
//! Nothing here touches the network: [`look`] is handed a function that fetches a text. The
//! addresses are constants ([`Places::released`]), and only a test can make others, so neither a
//! setting nor an environment variable can point an update somewhere else.

use std::cmp::Ordering;

use base64::Engine;

use crate::updater::MIRROR;

/// The repository whose releases are the origin.
pub const OWNER: &str = "dota2modmanager";
pub const REPO: &str = "dota2-mod-manager";
/// GitHub answers for its pages itself and sends a release's file to one of the other two.
const GITHUB_HOSTS: &[&str] =
    &["https://github.com", "https://release-assets.githubusercontent.com", "https://objects.githubusercontent.com"];
const MIRROR_HOSTS: &[&str] = &["https://cdn.dota2modmanager.com"];
/// No build is near this; a feed that says more is not ours.
const LARGEST: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
    Mac,
}

impl Os {
    pub fn here() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        }
    }
}

/// Which of the two feeds is read (updater.rs aims at one or the other).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    Github,
    Mirror,
}

/// The addresses of both feeds and the hosts each may answer from, redirects included.
#[derive(Debug, Clone)]
pub struct Places {
    /// `https://github.com/<owner>/<repo>/releases`
    releases: String,
    mirror: String,
    github_hosts: Vec<String>,
    mirror_hosts: Vec<String>,
}

impl Places {
    /// The only addresses a built app knows.
    pub fn released() -> Places {
        let list = |hosts: &[&str]| hosts.iter().map(|h| h.to_string()).collect();
        Places {
            releases: format!("https://github.com/{OWNER}/{REPO}/releases"),
            mirror: MIRROR.to_string(),
            github_hosts: list(GITHUB_HOSTS),
            mirror_hosts: list(MIRROR_HOSTS),
        }
    }

    /// A test's own server standing in for both, GitHub under /gh and the mirror under /updates.
    #[cfg(test)]
    pub fn on(server: &str) -> Places {
        Places {
            releases: format!("{server}/gh/releases"),
            mirror: format!("{server}/updates/"),
            github_hosts: vec![server.to_string()],
            mirror_hosts: vec![server.to_string()],
        }
    }

    /// `url` as it may be asked for, or None: only https, no login, only the feed's own hosts. The
    /// answer is the address as this parser wrote it, so what was checked is what is requested.
    pub fn allowed(&self, from: From, url: &str) -> Option<url::Url> {
        let u = url::Url::parse(url).ok()?;
        let hosts = match from {
            From::Github => &self.github_hosts,
            From::Mirror => &self.mirror_hosts,
        };
        let plain = u.username().is_empty() && u.password().is_none();
        (plain && hosts.contains(&u.origin().ascii_serialization())).then_some(u)
    }
}

/// One dot-separated part after the hyphen; a number sorts before a word, as semver has it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Ident {
    Number(u64),
    Word(String),
}

/// A semantic version, `6.1.0` or `6.1.0-beta.2`. Build metadata is dropped: it takes no part in
/// the order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    core: [u64; 3],
    pre: Vec<Ident>,
}

impl Version {
    /// None for anything semver does not allow; a leading v is, as a tag has one.
    pub fn parse(text: &str) -> Option<Version> {
        fn number(s: &str) -> Option<u64> {
            let digits = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            (digits && (s.len() == 1 || !s.starts_with('0'))).then(|| s.parse().ok())?
        }
        fn words(s: &str) -> bool {
            s.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        }
        let text = text.strip_prefix('v').unwrap_or(text);
        let (text, build) = text.split_once('+').map_or((text, None), |(t, b)| (t, Some(b)));
        if build.is_some_and(|b| !words(b)) {
            return None;
        }
        let (core, pre) = text.split_once('-').map_or((text, None), |(c, p)| (c, Some(p)));
        let core: Vec<u64> = core.split('.').map(number).collect::<Option<_>>()?;
        let pre = match pre {
            None => Vec::new(),
            Some(p) if !words(p) => return None,
            Some(p) => p
                .split('.')
                .map(|i| match i.bytes().all(|b| b.is_ascii_digit()) {
                    true => number(i).map(Ident::Number),
                    false => Some(Ident::Word(i.to_string())),
                })
                .collect::<Option<_>>()?,
        };
        Some(Version { core: core.try_into().ok()?, pre })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }

    /// `beta` of 6.1.0-beta.2; a prerelease that starts with a number is a channel of nobody's.
    fn channel(&self) -> Option<&str> {
        self.pre.first().map(|i| match i {
            Ident::Word(w) => w.as_str(),
            Ident::Number(_) => "",
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Version) -> Ordering {
        // a prerelease comes before its release
        let released = |v: &Version| v.pre.is_empty();
        self.core
            .cmp(&other.core)
            .then_with(|| released(self).cmp(&released(other)))
            .then_with(|| self.pre.cmp(&other.pre))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Version) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.core[0], self.core[1], self.core[2])?;
        for (i, id) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match id {
                Ident::Number(n) => write!(f, "{n}")?,
                Ident::Word(w) => f.write_str(w)?,
            }
        }
        Ok(())
    }
}

/// One file of a release, as the feed names it.
#[derive(Debug, Clone, PartialEq)]
pub struct FeedFile {
    pub name: String,
    pub size: u64,
    /// the 64 bytes, out of the feed's base64
    pub sha512: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FeedInfo {
    pub version: Version,
    pub files: Vec<FeedFile>,
}

/// A name in the release and never a path, so it can neither leave the address it is joined to
/// nor the folder a file is written into.
fn plain_name(name: &str) -> bool {
    !name.starts_with('.')
        && !name.contains("..")
        && name.contains('.')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// `key: value` of one line, the value unquoted and without a trailing comment.
fn key_value(line: &str) -> Result<(&str, &str), String> {
    let bad = || format!("the feed has a line that is not `key: value`: {}", crate::js::slice_utf16(line, 80));
    let (key, value) = match line.split_once(": ") {
        Some(kv) => kv,
        None => (line.strip_suffix(':').ok_or_else(bad)?, ""),
    };
    let value = value.trim();
    if let Some(q) = value.chars().next().filter(|c| matches!(c, '\'' | '"')) {
        let inner = &value[1..];
        let end = inner.find(q).ok_or_else(bad)?;
        let after = inner[end + 1..].trim_start();
        if !after.is_empty() && !after.starts_with('#') {
            return Err(bad());
        }
        return Ok((key.trim_end(), &inner[..end]));
    }
    let value = if value.starts_with('#') { "" } else { value.split(" #").next().unwrap_or("").trim_end() };
    Ok((key.trim_end(), value))
}

/// A feed as electron-builder writes it (gpui/crates/mm-ci/src/package/release.rs `update_yml`): `version` and a
/// list of `files`, each with `url`, `sha512` and `size`, in any order. Keys it does not know are
/// passed over with whatever is indented under them. Anything missing, repeated or malformed among
/// the ones it does is a feed refused whole.
pub fn parse_feed(text: &str) -> Result<FeedInfo, String> {
    #[derive(Default)]
    struct Raw<'a> {
        url: Option<&'a str>,
        size: Option<&'a str>,
        sha512: Option<&'a str>,
    }
    fn once<'a>(slot: &mut Option<&'a str>, key: &str, value: &'a str) -> Result<(), String> {
        match slot.replace(value) {
            None => Ok(()),
            Some(_) => Err(format!("the feed names {key} twice")),
        }
    }
    let mut version = None;
    let mut files: Vec<Raw> = Vec::new();
    let (mut in_files, mut seen_files) = (false, false);
    // how far the current file's keys are indented; deeper lines belong to a key passed over
    let mut keys_at = 0;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim_end();
        let body = line.trim_start_matches(' ');
        let indent = line.len() - body.len();
        if body.is_empty() || body.starts_with('#') || (indent == 0 && body == "---") {
            continue;
        }
        let item = body == "-" || body.starts_with("- ");
        if indent == 0 && !item {
            let (key, value) = key_value(body)?;
            in_files = key == "files";
            if key == "version" {
                once(&mut version, "version", value)?;
            } else if in_files && (std::mem::replace(&mut seen_files, true) || !value.is_empty()) {
                return Err("the feed's list of files is not one list".into());
            }
            continue;
        }
        if !in_files {
            continue;
        }
        let mut field = body;
        if item && (files.is_empty() || indent < keys_at) {
            files.push(Raw::default());
            field = body[1..].trim_start_matches(' ');
            keys_at = indent + body.len() - field.len();
            if field.is_empty() {
                keys_at = indent + 2;
                continue;
            }
        } else if indent > keys_at {
            continue;
        } else if indent < keys_at || files.is_empty() {
            return Err("the feed's list of files is not indented as one".into());
        }
        let (key, value) = key_value(field)?;
        let Some(file) = files.last_mut() else { continue };
        match key {
            "url" => once(&mut file.url, key, value)?,
            "size" => once(&mut file.size, key, value)?,
            "sha512" => once(&mut file.sha512, key, value)?,
            _ => {}
        }
    }
    let version = version.ok_or("the feed names no version")?;
    let version = Version::parse(version).ok_or("the feed's version is not semver")?;
    if files.is_empty() {
        return Err("the feed names no files".into());
    }
    let files = files.into_iter().map(|raw| {
        let name = raw.url.unwrap_or("");
        if !plain_name(name) {
            return Err("the feed has a bad file name".to_string());
        }
        let size = raw.size.and_then(|s| s.parse().ok()).filter(|n| (1..=LARGEST).contains(n));
        let sha512 = base64::engine::general_purpose::STANDARD.decode(raw.sha512.unwrap_or(""));
        Ok(FeedFile {
            name: name.to_string(),
            size: size.ok_or_else(|| format!("the feed has no size for {name}"))?,
            sha512: sha512
                .ok()
                .filter(|s| s.len() == 64)
                .ok_or_else(|| format!("the feed has no sha512 for {name}"))?,
        })
    });
    Ok(FeedInfo { version, files: files.collect::<Result<_, _>>()? })
}

/// `latest.yml`, `beta-linux.yml`, `latest-linux-arm64.yml`: Windows has no suffix, for
/// electron-updater's historical reasons.
pub fn channel_file(channel: &str, os: Os, arch: &str) -> String {
    let system = match (os, arch) {
        (Os::Linux, "x86_64") => "-linux".to_string(),
        (Os::Linux, "aarch64") => "-linux-arm64".to_string(),
        (Os::Linux, other) => format!("-linux-{other}"),
        // a Mac copy has no feed (`newest_mac`)
        (Os::Windows | Os::Mac, _) => String::new(),
    };
    format!("{channel}{system}.yml")
}

/// The tag a beta copy reads, out of GitHub's releases.atom: electron-updater's choice, the first
/// entry, newest first, that is a release or a beta. An alpha, a tag of another kind (site-12) and
/// a channel nobody has are passed over.
fn newest_tag(atom: &str) -> Option<(String, Version)> {
    atom.split("<entry").skip(1).find_map(|entry| {
        let link = entry.split("<link").nth(1)?.split('>').next()?;
        let href = link.split("href=").nth(1)?;
        let quote = href.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let href = href[1..].split(quote).next()?;
        let (_, tag) = href.rsplit_once("/tag/")?;
        let version = Version::parse(tag)?;
        matches!(version.channel(), None | Some("beta")).then(|| (tag.to_string(), version))
    })
}

/// The newest version whose Mac images are out. They are a release of their own, `mac-v6.4.0`, which
/// comes some time after the one for everybody else (.github/workflows/release.yml, macos-release).
fn newest_mac(atom: &str) -> Option<Version> {
    let versions = atom.split("<entry").skip(1).filter_map(|entry| {
        let (_, rest) = entry.split_once("/releases/tag/mac-")?;
        Version::parse(rest.split(['"', '\'']).next()?)
    });
    versions.filter(|v| !v.is_prerelease()).max()
}

/// What one look is for.
#[derive(Debug, Clone)]
pub struct Look<'a> {
    pub places: &'a Places,
    pub from: From,
    /// `latest` or `beta`
    pub channel: &'a str,
    pub allow_prerelease: bool,
    pub os: Os,
    pub arch: &'a str,
}

/// The newest version a feed has for this copy, and the folder its files lie in.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub version: Version,
    /// empty for a Mac copy, which only learns the version
    pub files: Vec<FeedFile>,
    /// what a file's name is put after
    pub base: String,
}

impl Found {
    /// The file with this extension. electron-updater takes any other file when there is none; a
    /// .deb copy handed an .rpm would only fail later, so here that is an error.
    pub fn file(&self, ext: &str) -> Result<&FeedFile, String> {
        let end = format!(".{}", ext.to_ascii_lowercase());
        self.files
            .iter()
            .find(|f| f.name.to_ascii_lowercase().ends_with(&end))
            .ok_or_else(|| format!("version {} has no .{ext} in its feed", self.version))
    }

    pub fn url(&self, file: &FeedFile) -> String {
        format!("{}{}", self.base, file.name)
    }
}

/// Ask the feed. `get` fetches an address as text, given what to accept.
pub fn look(l: &Look, get: &mut dyn FnMut(&str, &str) -> Result<String, String>) -> Result<Found, String> {
    const ANY: &str = "*/*";
    let releases = &l.places.releases;
    if l.os == Os::Mac {
        // the mirror has no Mac images, and its feed names versions that may have none yet
        if l.from == From::Mirror {
            return Err("the mirror has no versions for a Mac".into());
        }
        let list = get(&format!("{releases}.atom"), "application/atom+xml, application/xml, text/xml, */*")?;
        let version = newest_mac(&list).ok_or("GitHub lists no version for a Mac")?;
        let base = format!("{releases}/download/mac-v{version}/");
        return Ok(Found { version, files: Vec::new(), base });
    }
    let beta = l.allow_prerelease;
    let found = match l.from {
        From::Mirror => {
            let base = l.places.mirror.clone();
            let info = parse_feed(&get(&format!("{base}{}", channel_file(l.channel, l.os, l.arch)), ANY)?)?;
            Found { version: info.version, files: info.files, base }
        }
        From::Github => {
            let tag = if beta {
                newest_tag(&get(&format!("{releases}.atom"), "application/atom+xml, application/xml, text/xml, */*")?)
                    .ok_or("no published versions on GitHub")?
                    .0
            } else {
                // the page GitHub itself keeps off prereleases; the API answers the same and has a limit
                let page = get(&format!("{releases}/latest"), "application/json")?;
                let page: serde_json::Value =
                    serde_json::from_str(&page).map_err(|_| "GitHub's latest release is not JSON")?;
                let tag = page["tag_name"].as_str().unwrap_or("");
                Version::parse(tag).ok_or("GitHub's latest release has no version for a tag")?;
                tag.to_string()
            };
            let base = format!("{releases}/download/{tag}/");
            let mut read = |channel: &str| {
                get(&format!("{base}{}", channel_file(channel, l.os, l.arch)), ANY).and_then(|t| parse_feed(&t))
            };
            let info = match read(l.channel) {
                // a prerelease older than the beta feeds carries only latest.yml
                Err(e) if beta => read("latest").map_err(|again| format!("{e}; {again}"))?,
                r => r?,
            };
            Found { version: info.version, files: info.files, base }
        }
    };
    // a release marked by mistake must not reach everybody
    if !beta && found.version.is_prerelease() {
        return Err(format!("the stable feed offers {}, a prerelease", found.version));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap_or_else(|| panic!("{s}"))
    }

    fn sum(byte: u8) -> String {
        base64::engine::general_purpose::STANDARD.encode([byte; 64])
    }

    /// latest-linux.yml as electron-builder writes it for 5.x, block maps and all.
    fn linux(version: &str) -> String {
        let (a, d, r) = (sum(1), sum(2), sum(3));
        format!(
            "version: {version}\nfiles:\n  - url: Dota-2-Mod-Manager.AppImage\n    sha512: {a}\n    size: 134222001\n    blockMapSize: 140871\n  - url: Dota-2-Mod-Manager-amd64.deb\n    sha512: {d}\n    size: 98000200\n  - url: Dota-2-Mod-Manager-x86_64.rpm\n    sha512: {r}\n    size: 97000300\npath: Dota-2-Mod-Manager.AppImage\nsha512: {a}\nreleaseDate: '2026-12-22T10:00:00.000Z'\n"
        )
    }

    fn windows(version: &str) -> String {
        let s = sum(7);
        format!("version: {version}\nfiles:\n  - url: Dota-2-Mod-Manager-Setup.exe\n    sha512: {s}\n    size: 28\npath: Dota-2-Mod-Manager-Setup.exe\nsha512: {s}\nreleaseDate: '2026-12-22T10:00:00.000Z'\n")
    }

    #[test]
    fn versions_sort_as_semver_has_them() {
        let order = [
            "5.9.9",
            "6.0.0-1",
            "6.0.0-alpha",
            "6.0.0-beta",
            "6.0.0-beta.2",
            "6.0.0-beta.10",
            "6.0.0-beta.x",
            "6.0.0",
            "6.0.1",
            "6.10.0",
            "10.0.0",
        ];
        for pair in order.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} before {}", pair[0], pair[1]);
        }
        assert_eq!(v("v6.0.0+build.7"), v("6.0.0"));
        assert_eq!(v("6.0.0-beta.2").to_string(), "6.0.0-beta.2");
        for bad in ["", "6", "6.0", "6.0.0.0", "06.0.0", "6.0.0-", "6.0.0-beta..1", "6.0.0-01", "6.0.0-../x", "six"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_feed_is_read_whatever_the_order_and_the_extra_keys() {
        let info = parse_feed(&linux("6.1.0")).unwrap();
        assert_eq!(info.version, v("6.1.0"));
        let names: Vec<_> = info.files.iter().map(|f| (f.name.as_str(), f.size, f.sha512[0])).collect();
        assert_eq!(
            names,
            [
                ("Dota-2-Mod-Manager.AppImage", 134222001, 1),
                ("Dota-2-Mod-Manager-amd64.deb", 98000200, 2),
                ("Dota-2-Mod-Manager-x86_64.rpm", 97000300, 3)
            ]
        );
        // the list unindented, CRLF, quotes, comments, a block of notes and an unknown nested key
        let odd = format!(
            "# made by hand\r\nreleaseNotes: |\r\n  - url: ../../evil.exe\r\n  version: 9.9.9\r\nfiles:\r\n- size: 5 # bytes\r\n  extra:\r\n    url: nested.exe\r\n  sha512: \"{}\"\r\n  url: 'a.exe'\r\nstagingPercentage: 10\r\nversion: \"6.2.0-beta.1\"\r\n",
            sum(9)
        );
        let info = parse_feed(&odd).unwrap();
        assert_eq!((info.version, info.files.len()), (v("6.2.0-beta.1"), 1));
        assert_eq!((info.files[0].name.as_str(), info.files[0].size), ("a.exe", 5));
    }

    #[test]
    fn a_feed_with_anything_wrong_is_refused_whole() {
        let good = windows("6.1.0");
        assert!(parse_feed(&good).is_ok());
        for name in
            ["../Setup.exe", "a/b.exe", "a\\b.exe", "..", ".exe", "C:x.exe", "https://evil.example/x.exe", "a b.exe", "a%2fb.exe", "Setup"]
        {
            let bad = good.replacen("url: Dota-2-Mod-Manager-Setup.exe", &format!("url: {name}"), 1);
            assert!(parse_feed(&bad).is_err(), "{name}");
        }
        for (from, to) in [
            ("version: 6.1.0", "version: newest"),
            ("version: 6.1.0", "version: 6.1.0\nversion: 6.2.0"),
            ("    size: 28", "    size: 0"),
            ("    size: 28", "    size: many"),
            ("    size: 28\n", ""),
            ("    sha512: ", "    sha512: AAAA"),
            ("    sha512: ", "    sha256: "),
            ("files:", "filez:"),
        ] {
            assert!(parse_feed(&good.replacen(from, to, 1)).is_err(), "{to:?}");
        }
        assert!(parse_feed("<html>GitHub is down</html>").is_err());
        assert!(parse_feed("").is_err());
    }

    #[test]
    fn each_system_reads_the_file_electron_updater_reads() {
        assert_eq!(channel_file("latest", Os::Windows, "x86_64"), "latest.yml");
        assert_eq!(channel_file("beta", Os::Windows, "x86_64"), "beta.yml");
        assert_eq!(channel_file("latest", Os::Linux, "x86_64"), "latest-linux.yml");
        assert_eq!(channel_file("beta", Os::Linux, "aarch64"), "beta-linux-arm64.yml");
    }

    fn atom(tags: &[&str]) -> String {
        let entries: String = tags
            .iter()
            .map(|t| format!("<entry><id>tag:github.com,2008:Repository/1/{t}</id><updated>2026-12-22T10:00:00Z</updated><link rel=\"alternate\" type=\"text/html\" href=\"https://github.com/dota2modmanager/dota2-mod-manager/releases/tag/{t}\"/><title>{t}</title><content type=\"html\">&lt;a href=&quot;/tag/v99.0.0&quot;&gt;</content></entry>"))
            .collect();
        format!("<?xml version=\"1.0\"?><feed><link rel=\"self\" href=\"https://github.com/x/releases.atom\"/>{entries}</feed>")
    }

    #[test]
    fn a_beta_copy_takes_the_first_release_or_beta_of_the_list() {
        let tag = |tags: &[&str]| newest_tag(&atom(tags)).map(|t| t.0);
        assert_eq!(tag(&["v6.1.0-beta.1", "v6.0.0"]).as_deref(), Some("v6.1.0-beta.1"));
        assert_eq!(tag(&["v6.1.0", "v6.1.0-beta.1"]).as_deref(), Some("v6.1.0"));
        assert_eq!(tag(&["site-12", "v6.2.0-alpha.1", "v6.2.0-nightly.3", "v6.1.0"]).as_deref(), Some("v6.1.0"));
        assert_eq!(tag(&[]), None);
    }

    /// One look over a set of pages; what was asked for comes back with the answer.
    fn ask(
        from: From,
        beta: bool,
        os: Os,
        pages: &[(&str, String)],
    ) -> (Result<Found, String>, Vec<String>) {
        let places = Places::released();
        let mut asked = Vec::new();
        let channel = if beta { "beta" } else { "latest" };
        let l = Look { places: &places, from, channel, allow_prerelease: beta, os, arch: "x86_64" };
        let found = look(&l, &mut |url, _| {
            assert!(places.allowed(from, url).is_some(), "{url}");
            asked.push(url.to_string());
            pages.iter().find(|(end, _)| url.ends_with(end)).map(|(_, t)| t.clone()).ok_or("HTTP 404".to_string())
        });
        (found, asked)
    }

    const DOWNLOAD: &str = "https://github.com/dota2modmanager/dota2-mod-manager/releases/download";

    #[test]
    fn the_stable_channel_asks_for_the_latest_release_and_refuses_a_prerelease() {
        let latest = |tag: &str| ("/releases/latest", format!("{{\"id\":1,\"tag_name\":\"{tag}\"}}"));
        let (found, asked) =
            ask(From::Github, false, Os::Windows, &[latest("v6.1.0"), ("v6.1.0/latest.yml", windows("6.1.0"))]);
        let found = found.unwrap();
        assert_eq!(asked.len(), 2);
        assert_eq!(
            found.url(found.file("exe").unwrap()),
            format!("{DOWNLOAD}/v6.1.0/Dota-2-Mod-Manager-Setup.exe")
        );
        let beta = "6.2.0-beta.1";
        let pages = [latest("v6.2.0-beta.1"), ("latest.yml", windows(beta))];
        assert!(ask(From::Github, false, Os::Windows, &pages).0.is_err());
        assert!(ask(From::Mirror, false, Os::Windows, &pages[1..]).0.is_err());
    }

    #[test]
    fn a_beta_copy_falls_back_to_latest_yml_of_the_same_release() {
        let list = (".atom", atom(&["v6.2.0-beta.1", "v6.1.0"]));
        let (found, asked) =
            ask(From::Github, true, Os::Linux, &[list.clone(), ("v6.2.0-beta.1/latest-linux.yml", linux("6.2.0-beta.1"))]);
        assert_eq!(found.unwrap().version, v("6.2.0-beta.1"));
        assert_eq!(asked[1], format!("{DOWNLOAD}/v6.2.0-beta.1/beta-linux.yml"));
        assert_eq!(asked[2], format!("{DOWNLOAD}/v6.2.0-beta.1/latest-linux.yml"));
        // the stable channel has no second file to try
        let (found, asked) = ask(From::Github, false, Os::Windows, &[("/latest", "{\"tag_name\":\"v6.1.0\"}".into())]);
        assert!(found.is_err());
        assert_eq!(asked.len(), 2);
    }

    #[test]
    fn the_mirror_is_one_folder_and_each_package_finds_its_own_file() {
        let (found, asked) = ask(From::Mirror, true, Os::Linux, &[("beta-linux.yml", linux("6.2.0-beta.1"))]);
        let found = found.unwrap();
        assert_eq!(asked, ["https://cdn.dota2modmanager.com/updates/beta-linux.yml"]);
        for (ext, name) in [
            ("AppImage", "Dota-2-Mod-Manager.AppImage"),
            ("deb", "Dota-2-Mod-Manager-amd64.deb"),
            ("rpm", "Dota-2-Mod-Manager-x86_64.rpm"),
        ] {
            let url = found.url(found.file(ext).unwrap());
            assert_eq!(url, format!("https://cdn.dota2modmanager.com/updates/{name}"));
        }
        assert!(found.file("exe").is_err());
    }

    #[test]
    fn a_mac_copy_hears_of_a_version_once_its_images_are_out() {
        let list = |tags: &[&str]| [(".atom", atom(tags))];
        let (found, asked) = ask(From::Github, true, Os::Mac, &list(&["v6.5.0", "mac-v6.5.0-beta.1", "mac-v6.4.0", "v6.4.0", "mac-v6.3.1"]));
        let found = found.unwrap();
        assert_eq!((found.version, found.files.len()), (v("6.4.0"), 0));
        assert_eq!(found.base, format!("{DOWNLOAD}/mac-v6.4.0/"));
        assert_eq!(asked.len(), 1);
        assert!(ask(From::Github, false, Os::Mac, &list(&["v6.5.0"])).0.is_err());
        assert!(ask(From::Mirror, false, Os::Mac, &[("/latest.yml", windows("6.5.0"))]).0.is_err());
        // and nobody else is offered a Mac's release
        assert_eq!(newest_tag(&atom(&["mac-v6.5.0", "v6.4.0"])).unwrap().1, v("6.4.0"));
    }

    #[test]
    fn only_https_and_only_the_feeds_own_hosts() {
        let p = Places::released();
        for ok in [
            "https://github.com/dota2modmanager/dota2-mod-manager/releases/latest",
            "https://release-assets.githubusercontent.com/github-production-release-asset/1?sig=x",
            "https://objects.githubusercontent.com/x",
        ] {
            assert!(p.allowed(From::Github, ok).is_some(), "{ok}");
            assert!(p.allowed(From::Mirror, ok).is_none(), "{ok} is not the mirror");
        }
        assert!(p.allowed(From::Mirror, "https://cdn.dota2modmanager.com/updates/latest.yml").is_some());
        for bad in [
            "http://github.com/x",
            "https://github.com:8443/x",
            "https://github.com.evil.example/x",
            "https://user@github.com/x",
            "https://evil.example\\@github.com/x",
            "https://raw.githubusercontent.com/x",
            "https://ghproxy.net/https://github.com/x",
            "file:///C:/x.exe",
            "/x",
        ] {
            assert!(p.allowed(From::Github, bad).is_none(), "{bad}");
        }
    }
}
