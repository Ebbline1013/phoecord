//! Automatic updates from this repository's GitHub Releases (task 2.4.5, ruling Q4).
//!
//! Three moments, never in the middle of a session:
//!
//! 1. **Check** ([`Updater::check`], at most once an hour, in the background of the installer window
//!    and of `phoecord run`): read the release list, take the newest release that is not a draft,
//!    not marked prerelease and has no `-` in its tag; if it is newer than this build, download the
//!    installer that matches how PhoeCord was installed ([`Kind`]), the release's `SHA256SUMS` and
//!    its minisign signature `SHA256SUMS.minisig`; the signature must verify with the public key
//!    compiled into this build ([`UPDATE_KEY`]) and its trusted comment must name the release's
//!    version ([`trusted_comment`]); the installer is kept in `<data>/updates/` only when its hash
//!    is the one listed. A build without a key, a missing or bad signature, a missing asset, a
//!    missing sums file, a file that is not listed in it or any mismatch is refused.
//! 2. **Apply** ([`Updater::ready`] then [`plan`], at the next start of the window or of
//!    `phoecord run` while no Discord is open, [`apply_at_start`]): the downloaded file is hashed again, then handed to the OS's own installer
//!    (Windows: the NSIS setup, silent; macOS: the `.app` is replaced from the `.dmg`; Linux: `dpkg`
//!    or `rpm` through `pkexec`, from the window only, since `phoecord run` has nobody to ask for the
//!    password).
//! 3. **Tell** ([`Updater::settle`], at every start): once the running build is the pending
//!    version, the update is recorded as applied, its file removed, and the window shows it once.
//!
//! The binaries have no publisher certificate, but `SHA256SUMS` is signed by the owner with an
//! offline minisign key (`scripts/sign-release.ps1`, audit finding A1 of 2.4.6): a compromised
//! GitHub account or release cannot ship an update without that key.
//!
//! Network access goes through [`Fetch`], so tests use a fake and never touch the network.

use crate::apply_lock::{self, ApplyLock};
use crate::system::Os;
use anyhow::{Context, Result, anyhow, bail};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The release list of this repository (`[workspace.package] repository` in `Cargo.toml`).
/// `PHOECORD_UPDATE_URL` replaces it (a local mirror for manual tests; `http://` only to this
/// computer).
pub fn releases_url() -> String {
    if let Some(u) = std::env::var_os("PHOECORD_UPDATE_URL") {
        return u.to_string_lossy().into_owned();
    }
    let repo = env!("CARGO_PKG_REPOSITORY").trim_end_matches('/');
    let path = repo
        .strip_prefix("https://github.com/")
        .unwrap_or("Ebbline1013/phoecord");
    format!("https://api.github.com/repos/{path}/releases?per_page=20")
}

/// The repository's own pages (`https://github.com/<owner>/<repo>`), the fallback when the API
/// refuses the release list (GitHub's 60 requests an hour per IP without a token answer 403, often
/// on a shared or VPN address): `releases/latest/download/…` is not rate-limited. `None` when
/// `PHOECORD_UPDATE_URL` points at a local mirror.
pub fn site_url() -> Option<String> {
    if std::env::var_os("PHOECORD_UPDATE_URL").is_some() {
        return None;
    }
    let repo = env!("CARGO_PKG_REPOSITORY").trim_end_matches('/');
    Some(if repo.starts_with("https://github.com/") {
        repo.to_string()
    } else {
        "https://github.com/Ebbline1013/phoecord".to_string()
    })
}

/// No mirror: phoecord.dev carries the upstream project's releases, and this fork must
/// never offer (or install) an upstream build over itself. Updates come from this
/// repository only, still signature-checked like before.
pub fn mirror_url() -> Option<String> {
    None
}
#[cfg(test)]
const MIRROR: &str = "https://phoecord.dev";

/// The version of this build.
pub fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("the crate version is semver")
}

/// The checksum file every release carries (`release.yml`, job `checksums`).
pub const SUMS: &str = "SHA256SUMS";
/// The owner's minisign signature of [`SUMS`], added to the draft release by
/// `scripts/sign-release.ps1` before it is published.
pub const SUMS_SIG: &str = "SHA256SUMS.minisig";
/// The minisign public key updates are checked with (`minisign.pub` format: a comment line, then
/// the key). A file with no key line makes every update refused ([`Refused::NoKey`]);
/// `release.yml` refuses to build a release from such a tree.
pub const UPDATE_KEY: &str = include_str!("../update-key.pub");
/// A second release key: a release signed with either key is accepted (only for [`UPDATE_KEY`]
/// builds, not for a test key).
pub const UPDATE_KEY_2: &str = include_str!("../update-key-2.pub");
/// The trusted comment the owner signs `SHA256SUMS` of `version` with (`minisign -t`). Tied to the
/// version, so a signed list of one release cannot be reused under another tag.
pub fn trusted_comment(version: &Version) -> String {
    format!("phoecord {version}")
}
/// Folder in the data folder for downloads and [`State`].
pub const DIR: &str = "updates";
const STATE_FILE: &str = "state.json";
/// Seconds between two automatic checks (owner, 2026-12-12: was a day, which let a release
/// miss a restart that came hours after the install). One request an hour per install; the
/// time is written before the request, so a failing network is not asked again on every start,
/// and the API list falls back to the unlimited `releases/latest/download/` files, so the
/// unauthenticated 60-per-hour API limit cannot stop a check.
pub const CHECK_EVERY: u64 = 60 * 60;
/// Size caps: the release list, the sums file, an installer.
const LIST_LIMIT: u64 = 4 << 20;
const SUMS_LIMIT: u64 = 1 << 20;
const SIG_LIMIT: u64 = 4 << 10;
const ASSET_LIMIT: u64 = 400 << 20;

/// A published release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    /// The release page, for "what changed".
    pub page: String,
    pub assets: Vec<Asset>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
}

/// The releases in a GitHub `releases` API answer that may be offered: no drafts, nothing marked
/// prerelease, no tag with `-` (GOVERNANCE.md: such tags are prereleases), only `v<semver>` tags.
pub fn parse_releases(json: &[u8]) -> Result<Vec<Release>> {
    let list: Vec<ApiRelease> =
        serde_json::from_slice(json).context("the release list is not what GitHub sends")?;
    Ok(list
        .into_iter()
        .filter(|r| {
            !r.draft && !r.prerelease && !r.tag_name.contains('-') && !r.tag_name.contains('+')
        })
        .filter_map(|r| {
            let version = Version::parse(r.tag_name.strip_prefix('v')?).ok()?;
            Some(Release {
                version,
                tag: r.tag_name,
                page: r.html_url,
                assets: r
                    .assets
                    .into_iter()
                    .map(|a| Asset {
                        name: a.name,
                        url: a.browser_download_url,
                    })
                    .collect(),
            })
        })
        .collect())
}

/// The newest release newer than `current`, if any.
pub fn newest_after<'a>(releases: &'a [Release], current: &Version) -> Option<&'a Release> {
    releases
        .iter()
        .filter(|r| r.version > *current)
        .max_by(|a, b| a.version.cmp(&b.version))
}

/// Said once in the log when portable mode skips the self-update.
pub const PORTABLE_NOTE: &str =
    "PhoeCord's self-update (updates come from the PhoeCord Portable launcher)";

/// How this copy of PhoeCord was installed, which decides the file an update needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Windows, from the NSIS setup: `uninstall.exe` next to the binaries.
    Nsis,
    /// macOS, the binaries inside `app` (`…/PhoeCord.app`).
    MacApp { app: PathBuf },
    /// Linux, from the `.deb` (dpkg knows the package `phoecord`).
    Deb,
    /// Linux, from the `.rpm` (in `/usr`, not known to dpkg).
    Rpm,
    /// Linux, unpacked by the AppImage `file` into the data folder (`packaging/appimage/AppRun`).
    AppImage { file: PathBuf },
    /// A CLI archive, a build from source or anything else: told about updates, never updated.
    Portable,
}

/// The Debian and RPM package name (`Cargo.toml`, `[package.metadata.packager.deb]` and
/// `[package.metadata.generate-rpm]`).
pub const PACKAGE: &str = "phoecord";

/// Which [`Kind`] the binary at `exe` is. `exists` is the file system (a parameter for tests).
pub fn detect(os: Os, exe: &Path, exists: &dyn Fn(&Path) -> bool) -> Kind {
    let Some(dir) = exe.parent() else {
        return Kind::Portable;
    };
    match os {
        Os::Windows if exists(&dir.join("uninstall.exe")) => Kind::Nsis,
        Os::MacOs => {
            // `<app>/Contents/MacOS/<binary>`
            let app = dir.parent().and_then(Path::parent);
            match app {
                Some(a)
                    if dir.file_name().is_some_and(|n| n == "MacOS")
                        && a.extension().is_some_and(|e| e == "app") =>
                {
                    Kind::MacApp {
                        app: a.to_path_buf(),
                    }
                }
                _ => Kind::Portable,
            }
        }
        Os::Linux if dir == Path::new("/usr/bin") => {
            if exists(Path::new(&format!("/var/lib/dpkg/info/{PACKAGE}.list"))) {
                Kind::Deb
            } else {
                Kind::Rpm
            }
        }
        _ => Kind::Portable,
    }
}

/// The file beside the unpacked programs that names the AppImage they came from.
pub const APPIMAGE_MARKER: &str = "appimage.path";

/// [`Kind::AppImage`] when the binary at `exe` was unpacked by an AppImage that is still there.
/// `read` gives a file's text, `exists` says whether it is there (both for tests).
pub fn appimage(
    exe: &Path,
    read: &dyn Fn(&Path) -> Option<String>,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<Kind> {
    let file = PathBuf::from(read(&exe.parent()?.join(APPIMAGE_MARKER))?);
    exists(&file).then_some(Kind::AppImage { file })
}

/// The release file `kind` updates from (names from `scripts/package/name-files.sh`); `arch` is
/// `std::env::consts::ARCH`. `None`: this kind is not updated automatically.
pub fn asset_name(kind: &Kind, version: &Version, arch: &str) -> Option<String> {
    Some(match kind {
        Kind::Nsis => format!("PhoeCord_{version}_x64-setup.exe"),
        Kind::MacApp { .. } => {
            let a = if arch == "aarch64" { "aarch64" } else { "x64" };
            format!("PhoeCord_{version}_{a}.dmg")
        }
        // Each format's own name of the processor, as `scripts/package/name-files.sh` leaves it.
        Kind::Deb if arch == "aarch64" => format!("PhoeCord_{version}_arm64.deb"),
        Kind::Deb => format!("PhoeCord_{version}_amd64.deb"),
        Kind::Rpm if arch == "aarch64" => format!("PhoeCord_{version}_aarch64.rpm"),
        Kind::Rpm => format!("PhoeCord_{version}_x86_64.rpm"),
        Kind::AppImage { .. } if arch == "aarch64" => {
            format!("PhoeCord_{version}_aarch64.AppImage")
        }
        Kind::AppImage { .. } => format!("PhoeCord_{version}_x86_64.AppImage"),
        Kind::Portable => return None,
    })
}

/// `name → lower-case hex` from a `sha256sum` listing (`<hex>  <name>` or `<hex> *<name>`).
pub fn parse_sums(text: &str) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut contradicted: std::collections::BTreeSet<String> = Default::default();
    for line in text.lines() {
        let Some((hash, name)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let name = name.trim_start().trim_start_matches('*');
        let ok = hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit());
        if !ok || name.is_empty() {
            continue;
        }
        let hash = hash.to_ascii_lowercase();
        match out.get(name) {
            // The same name twice with two hashes: neither may be trusted,
            // whichever line a reader would have taken.
            Some(before) if *before != hash => {
                contradicted.insert(name.to_string());
            }
            Some(_) => {}
            None => {
                out.insert(name.to_string(), hash);
            }
        }
    }
    for name in contradicted {
        out.remove(&name);
    }
    out
}

/// Checks the owner's signature `sig` (a `.minisig` file) of `sums` with `key`, and that its trusted
/// comment is [`trusted_comment`] of `version`. Only prehashed (current minisign) signatures count.
pub fn verify_sums(
    key: &minisign_verify::PublicKey,
    sums: &[u8],
    sig: &[u8],
    version: &Version,
) -> Result<(), Refused> {
    let sig = std::str::from_utf8(sig).map_err(|_| Refused::BadSignature)?;
    let sig = minisign_verify::Signature::decode(sig).map_err(|_| Refused::BadSignature)?;
    key.verify(sums, &sig, false)
        .map_err(|_| Refused::BadSignature)?;
    let comment = sig.trusted_comment().trim_end();
    if comment != trusted_comment(version) {
        return Err(Refused::WrongRelease(comment.to_string()));
    }
    Ok(())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    crate::system::sha256_hex(bytes)
}

/// One HTTP GET of at most `limit` bytes.
pub trait Fetch {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>>;
}

/// The real network: HTTPS only (plain `http://` only to this computer, for a local mirror).
pub struct HttpFetch;

impl Fetch for HttpFetch {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        if limit >= ASSET_LIMIT {
            http_download(url, limit)
        } else {
            http_get(url, limit, std::time::Duration::from_secs(300))
        }
    }
}

/// The network for the check `phoecord launch` makes before the client starts: looking for a
/// release (the list, `SHA256SUMS` and its signature) shares one short budget, so a slow or dead
/// network cannot hold Discord's start; the installer itself is downloaded as by [`HttpFetch`] (it runs on a thread of its own).
pub struct LaunchFetch {
    started: std::time::Instant,
}

impl LaunchFetch {
    /// All the lookups of one check together.
    pub const LOOKUP: std::time::Duration = std::time::Duration::from_secs(5);
    pub fn new() -> Self {
        LaunchFetch {
            started: std::time::Instant::now(),
        }
    }
}

impl Default for LaunchFetch {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetch for LaunchFetch {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        if limit >= ASSET_LIMIT {
            return http_download(url, limit);
        }
        // What is left of the one budget, shared by every lookup of the check: a fresh
        // minimum per request let a slow GitHub, then a slow site, then a slow mirror
        // each take seconds of their own, and the check held on far past the budget.
        let timeout = Self::LOOKUP.saturating_sub(self.started.elapsed());
        if timeout.is_zero() {
            bail!("the update check used its whole budget before {url}");
        }
        http_get(url, limit, timeout)
    }
}

pub(crate) fn http_get(url: &str, limit: u64, timeout: std::time::Duration) -> Result<Vec<u8>> {
    http_get_told(url, limit, timeout, &|_, _| {})
}

/// How long a server has to take the connection, and then to begin its answer.
const CONNECT: std::time::Duration = std::time::Duration::from_secs(15);
const ANSWER: std::time::Duration = std::time::Duration::from_secs(30);
/// Redirects followed by hand, each hop checked against [`update_url_allowed`]: ureq's own
/// following would go wherever a `Location` says, including at this computer or the LAN.
const MAX_REDIRECTS: u32 = 5;

/// Whether `PHOECORD_UPDATE_URL` names a mirror of the user's own: only then may an update
/// request go to plain `http://` on this computer. Without it, loopback is refused like any
/// other address that is not GitHub or PhoeCord's site.
fn env_mirror() -> bool {
    std::env::var_os("PHOECORD_UPDATE_URL").is_some()
}

/// The parts of an `http(s)://` URL the allowlist decides on. `None`: not a URL this code
/// will fetch at all (no scheme, userinfo, a fragment, controls, a bad port, ...).
struct UrlParts {
    scheme: String,
    authority: String,
    host: String,
    port: Option<u16>,
    path: String,
}

fn parse_url(url: &str) -> Option<UrlParts> {
    if url.is_empty()
        || url.len() > 8192
        || url
            .bytes()
            .any(|b| b <= b' ' || b == 0x7f || b == b'\\' || b == b'#')
    {
        return None;
    }
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let (authority, path) = match rest.find(['/', '?']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    // The host exactly, with an optional numeric port: `127.0.0.1.evil.test`,
    // `[::1]evil.test` and `localhost.evil.test` are other people's servers.
    let (host, port) = match authority.strip_prefix('[') {
        Some(rest) => match rest.split_once(']') {
            Some((host, "")) => (host, None),
            Some((host, after)) => (host, Some(after.strip_prefix(':')?)),
            None => return None,
        },
        None => match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        },
    };
    let port = match port {
        Some(p) => {
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            Some(p.parse::<u16>().ok().filter(|p| *p != 0)?)
        }
        None => None,
    };
    if host.is_empty() || host.ends_with('.') || host.contains("..") {
        return None;
    }
    Some(UrlParts {
        scheme,
        authority: authority.to_string(),
        host: host.to_ascii_lowercase(),
        port,
        path: path.to_string(),
    })
}

/// Hosts an update may come from: GitHub only (the API, the release pages, and the
/// `*.githubusercontent.com` hosts its download redirects land on). The upstream
/// project's site is deliberately not one: its signed releases are not this fork's.
/// Nothing else, and no IP literal at all: a release list or a redirect naming a private,
/// loopback or link-local address (or any other server) is refused before a connection.
fn host_allowed(host: &str) -> bool {
    ["github.com", "githubusercontent.com"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// Whether an update request may go to `url`. `allow_loopback` is [`env_mirror`]: the user's
/// own local mirror over plain http, and only to this computer exactly
/// ([`is_loopback_http`]).
fn update_url_allowed(url: &str, allow_loopback: bool) -> bool {
    let Some(parts) = parse_url(url) else {
        return false;
    };
    match parts.scheme.as_str() {
        "https" => host_allowed(&parts.host) && parts.port.is_none_or(|p| p == 443),
        "http" => allow_loopback && is_loopback_http(url),
        _ => false,
    }
}

/// Whether a resolved address may be connected to. An allowlisted name that resolves to a
/// private, loopback or link-local address (a hostile or broken DNS answer) is refused at
/// the resolver, before any connection; the local mirror may resolve to loopback only.
fn ip_allowed(ip: std::net::IpAddr, allow_loopback: bool) -> bool {
    use std::net::IpAddr;
    if ip.is_loopback() {
        return allow_loopback;
    }
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.is_documentation()
                // 100.64.0.0/10, shared address space (carrier-grade NAT).
                || (o[0] == 100 && (64..128).contains(&o[1]))
                // 192.0.0.0/24 and 198.18.0.0/15, special-purpose ranges.
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || o[0] == 0
                || o[0] >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return ip_allowed(IpAddr::V4(v4), allow_loopback);
            }
            let s = v6.segments();
            !(v6.is_unspecified()
                || v6.is_multicast()
                // fc00::/7 unique local, fe80::/10 link local, fec0::/10 site
                // local (deprecated, still routed locally by some stacks),
                // 2001:db8::/32 documentation.
                || s[0] & 0xfe00 == 0xfc00
                || s[0] & 0xffc0 == 0xfe80
                || s[0] & 0xffc0 == 0xfec0
                || (s[0] == 0x2001 && s[1] == 0x0db8)
                // Transition mechanisms that embed an IPv4 address a relay
                // would connect to in our place: Teredo 2001::/32, 6to4
                // 2002::/16, NAT64 64:ff9b::/96, IPv4-compatible ::/96.
                || (s[0] == 0x2001 && s[1] == 0)
                || s[0] == 0x2002
                || (s[0] == 0x0064 && s[1] == 0xff9b)
                || s[..6].iter().all(|seg| *seg == 0))
        }
    }
}

/// ureq's resolver with [`ip_allowed`] over its answers. This is ureq's unversioned API
/// (no semver promise); it is the only place a DNS answer can be refused before connecting.
#[derive(Debug)]
struct GuardedResolver {
    allow_loopback: bool,
}

impl ureq::unversioned::resolver::Resolver for GuardedResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let addrs = ureq::unversioned::resolver::DefaultResolver::default()
            .resolve(uri, config, timeout)?;
        // Loopback answers are for the local mirror only: an allowlisted
        // name resolving to this computer is refused even on an agent that
        // may fetch the mirror, so one agent never widens the other.
        let host_loopback = uri
            .host()
            .is_some_and(|h| h == "127.0.0.1" || h == "::1" || h == "[::1]" || h == "localhost");
        let mut kept = self.empty();
        for addr in addrs.iter() {
            if ip_allowed(addr.ip(), self.allow_loopback && host_loopback) {
                kept.push(*addr);
            }
        }
        if kept.is_empty() {
            return Err(ureq::Error::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "the update host resolves to a private or local address",
            )));
        }
        Ok(kept)
    }
}

/// TLS for every request PhoeCord itself makes (updates, Discord's manifest and package):
/// the operating system's verifier and trust store, the same roots the browser and Phoenix
/// use, instead of ureq's bundled Mozilla roots. A machine whose traffic is inspected by
/// something it trusts locally (an antivirus, a company proxy, an older PhoeCord's CA while
/// it was still trusted) presents certificates those bundled roots have never heard of, so
/// every fetch died with `UnknownIssuer` on a machine where everything else worked.
/// Verification itself is unchanged: a certificate the OS does not trust is still refused.
pub(crate) fn tls_config() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build()
}

/// An agent for update requests: no proxy from the environment (it would resolve and
/// connect in our place, past every check here), no redirect following of its own, and
/// HTTP error statuses handed back so a 416 can be told from a failure.
fn update_agent(loopback: bool, config: ureq::config::Config) -> ureq::Agent {
    ureq::Agent::with_parts(
        config,
        ureq::unversioned::transport::DefaultConnector::default(),
        GuardedResolver {
            allow_loopback: loopback,
        },
    )
}

fn small_agent(url: &str, timeout: std::time::Duration) -> Result<ureq::Agent> {
    let loopback = is_loopback_http(url);
    if !update_url_allowed(url, env_mirror()) {
        bail!("not an update link PhoeCord will fetch: {url}");
    }
    let config = ureq::Agent::config_builder()
        .https_only(!loopback)
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .tls_config(tls_config())
        .timeout_global(Some(timeout))
        // A blocked GitHub does not answer at all: found out soon, not after all of `timeout`.
        .timeout_resolve(Some(timeout.min(CONNECT)))
        .timeout_connect(Some(timeout.min(CONNECT)))
        .timeout_recv_response(Some(timeout.min(ANSWER)))
        .user_agent(concat!("PhoeCord/", env!("CARGO_PKG_VERSION")))
        .build();
    Ok(update_agent(loopback, config))
}

/// Where a redirect's `Location` goes from `current`: absolute, scheme-relative,
/// root-relative or relative to the current folder. `None`: not a place to follow to.
fn resolve_redirect(current: &str, location: &str) -> Option<String> {
    if location.is_empty()
        || location
            .bytes()
            .any(|b| b <= b' ' || b == 0x7f || b == b'\\' || b == b'#')
    {
        return None;
    }
    let lower = location.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Some(location.to_string());
    }
    // Anything else with a scheme (`javascript:`, `file:`, ...) is not a relative
    // reference to fold into the current folder.
    if location
        .split(['/', '?'])
        .next()
        .is_some_and(|first| first.contains(':'))
    {
        return None;
    }
    let parts = parse_url(current)?;
    if let Some(rest) = location.strip_prefix("//") {
        return Some(format!("{}://{rest}", parts.scheme));
    }
    if location.starts_with('/') {
        return Some(format!("{}://{}{location}", parts.scheme, parts.authority));
    }
    // A query-only reference (`?page=2`) keeps the whole current path.
    if let Some(query) = location.strip_prefix('?') {
        let path = parts.path.split('?').next().unwrap_or("/");
        return Some(format!(
            "{}://{}{path}?{query}",
            parts.scheme, parts.authority
        ));
    }
    // Relative to the folder of the current path, `.` and `..` folded without ever
    // climbing past the root.
    let path = parts.path.split('?').next().unwrap_or("/");
    let mut segs: Vec<&str> = path
        .rsplit_once('/')
        .map(|(dir, _)| dir.split('/').filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let (rel, query) = match location.split_once('?') {
        Some((r, q)) => (r, Some(q)),
        None => (location, None),
    };
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s),
        }
    }
    let mut out = format!("{}://{}/{}", parts.scheme, parts.authority, segs.join("/"));
    if let Some(q) = query {
        out.push('?');
        out.push_str(q);
    }
    Some(out)
}

/// One GET (or HEAD) of `url`, following redirects by hand: every hop, the first URL
/// included, must pass [`update_url_allowed`] before it is asked for. `range_from` asks
/// for the bytes from there on, on every hop.
fn send_following(
    agent: &ureq::Agent,
    head: bool,
    url: &str,
    accept: &str,
    range_from: Option<u64>,
    allow_loopback: bool,
) -> Result<ureq::http::Response<ureq::Body>, String> {
    let mut current = url.to_string();
    let mut head = head;
    for hop in 0..=MAX_REDIRECTS {
        if !update_url_allowed(&current, allow_loopback) {
            return Err(format!("not an update link PhoeCord will fetch: {current}"));
        }
        let mut req = if head {
            agent.head(&current)
        } else {
            agent.get(&current)
        }
        .header("Accept", accept);
        if let Some(from) = range_from.filter(|f| *f > 0) {
            req = req.header("Range", format!("bytes={from}-"));
        }
        let resp = req.call().map_err(|e| describe(&e))?;
        let status = resp.status().as_u16();
        if ![301, 302, 303, 307, 308].contains(&status) {
            return Ok(resp);
        }
        if hop == MAX_REDIRECTS {
            return Err(format!("too many redirects from {url}"));
        }
        let location = resp
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| format!("http status: {status}"))?;
        current = resolve_redirect(&current, location)
            .ok_or_else(|| format!("a redirect PhoeCord will not follow: {location}"))?;
        if status == 303 {
            head = false;
        }
    }
    Err(format!("too many redirects from {url}"))
}

/// [`http_get`] that tells how many bytes are there, and of how many if the server says.
pub(crate) fn http_get_told(
    url: &str,
    limit: u64,
    timeout: std::time::Duration,
    told: &dyn Fn(u64, Option<u64>),
) -> Result<Vec<u8>> {
    use std::io::Read as _;
    let resp = send_following(
        &small_agent(url, timeout)?,
        false,
        url,
        "application/vnd.github+json",
        None,
        env_mirror(),
    )
    .map_err(|e| anyhow!("{url}: {e}"))?;
    if resp.status().as_u16() != 200 {
        bail!("{url}: http status: {}", resp.status().as_u16());
    }
    let total = resp.body().content_length();
    if total.is_some_and(|t| t > limit) {
        bail!(
            "{url}: {} bytes, over the {limit} byte limit",
            total.unwrap()
        );
    }
    // One byte past the limit is read too, so a body over it is refused rather than
    // silently cut to a prefix that then fails to parse (or worse, parses).
    let mut from = resp
        .into_body()
        .into_with_config()
        .limit(limit.saturating_add(1))
        .reader();
    let (mut bytes, mut buf) = (Vec::new(), vec![0; 32 << 10]);
    loop {
        match from.read(&mut buf) {
            Ok(0) => {
                if bytes.len() as u64 > limit {
                    bail!("{url}: over the {limit} byte limit");
                }
                return Ok(bytes);
            }
            Ok(n) => bytes.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(anyhow!("{url}: {e}")),
        }
        told(bytes.len() as u64, total);
    }
}

/// No byte for this long fails a big download (it is then tried once more, from where it was).
pub const STALL: std::time::Duration = std::time::Duration::from_secs(30);
/// Requests made for one big download.
const DOWNLOAD_ATTEMPTS: u32 = 2;

/// Text for a failed request: a timeout says which one, other errors say themselves.
pub(crate) fn describe(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(ureq::Timeout::Connect | ureq::Timeout::Resolve) => {
            "timed out connecting (no answer from the server)".into()
        }
        ureq::Error::Timeout(ureq::Timeout::RecvResponse) => {
            "timed out waiting for the server's answer".into()
        }
        ureq::Error::Timeout(ureq::Timeout::Global | ureq::Timeout::PerCall) => {
            "timed out (the transfer was too slow)".into()
        }
        ureq::Error::Timeout(t) => format!("timed out: {t}"),
        // The certificate chains to an issuer this computer does not trust: something
        // between here and the server is answering TLS in its place (an old proxy left
        // running, a filtering program), or the OS trust store is missing the root.
        // Saying only `UnknownIssuer` leaves nothing to act on.
        ureq::Error::Io(e) if e.to_string().contains("UnknownIssuer") => format!(
            "{e} (the certificate is not trusted by this computer: a proxy or filtering \
             program may be intercepting the connection, or an old PhoeCord proxy is \
             still running)"
        ),
        other => other.to_string(),
    }
}

/// A big file (the installer): no whole-request timeout. The connection and the answer have
/// their own short limits, then the body may take as long as bytes keep coming (no byte for
/// [`STALL`] fails it), with one more try that continues from the bytes already received.
fn http_download(url: &str, limit: u64) -> Result<Vec<u8>> {
    http_download_with(
        url,
        limit,
        STALL,
        std::time::Duration::from_secs(2),
        env_mirror(),
    )
}

/// `Content-Range: bytes <start>-<end>/<total>` (or `bytes */<total>` on a 416): the start
/// and the whole body's size, either of which the server may leave unsaid (`*`).
fn content_range(value: &str) -> (Option<u64>, Option<u64>) {
    let Some(rest) = value.trim().strip_prefix("bytes ") else {
        return (None, None);
    };
    let Some((range, total)) = rest.split_once('/') else {
        return (None, None);
    };
    let start = range
        .split_once('-')
        .and_then(|(s, _)| s.trim().parse().ok());
    (start, total.trim().parse().ok())
}

fn http_download_with(
    url: &str,
    limit: u64,
    stall: std::time::Duration,
    pause: std::time::Duration,
    allow_loopback: bool,
) -> Result<Vec<u8>> {
    use phoecord_core::stall::{self, Opened};
    if !update_url_allowed(url, allow_loopback) {
        bail!("not an update link PhoeCord will fetch: {url}");
    }
    let loopback = is_loopback_http(url);
    let config = ureq::Agent::config_builder()
        .https_only(!loopback)
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .tls_config(tls_config())
        .timeout_resolve(Some(std::time::Duration::from_secs(10)))
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
        // Only so a connection left behind by a stall ends some day.
        .timeout_global(Some(std::time::Duration::from_secs(2 * 60 * 60)))
        .user_agent(concat!("PhoeCord/", env!("CARGO_PKG_VERSION")))
        .build();
    let agent = update_agent(loopback, config);
    let mut bytes = Vec::new();
    stall::download(
        |from| {
            let resp = send_following(
                &agent,
                false,
                url,
                "application/octet-stream",
                Some(from),
                allow_loopback,
            )?;
            let status = resp.status().as_u16();
            let (range_start, range_total) = resp
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .map(content_range)
                .unwrap_or_default();
            // Asked to continue past the end: what is already held is the whole body,
            // which `stall` checks against the total the server named, if it named one.
            if status == 416 && from > 0 {
                let mut opened = Opened::body(Box::new(std::io::empty()), true);
                opened.total = range_total;
                opened.already_complete = true;
                return Ok(opened);
            }
            if status != 200 && status != 206 {
                return Err(format!("http status: {status}"));
            }
            let resumed = status == 206;
            // A 206 that does not say where it starts cannot be spliced onto
            // the bytes already held: it may start anywhere.
            if resumed && range_start != Some(from) {
                return Err(format!(
                    "the server continued at byte {}, not {from}",
                    range_start.map_or_else(|| "an unsaid place".into(), |s| s.to_string())
                ));
            }
            // The whole body's size: `Content-Range`'s total, else `Content-Length`
            // (of the rest, when resumed; of the whole body, when not).
            let length = resp.body().content_length();
            let total = range_total
                .or_else(|| length.map(|n| if resumed { from.saturating_add(n) } else { n }));
            // One byte past what may be taken, so a longer body is seen to be longer
            // instead of being cut to a prefix that looks whole.
            let read_limit = if resumed {
                limit.saturating_sub(from).saturating_add(1)
            } else {
                limit.saturating_add(1)
            };
            let mut opened = Opened::body(
                Box::new(
                    resp.into_body()
                        .into_with_config()
                        .limit(read_limit)
                        .reader(),
                ),
                resumed,
            );
            opened.total = total;
            Ok(opened)
        },
        limit,
        stall,
        DOWNLOAD_ATTEMPTS,
        |_| std::thread::sleep(pause),
        |chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        },
    )
    .map_err(|e| anyhow!("{url}: {e}"))?;
    Ok(bytes)
}

/// Plain http to this computer exactly: the host is `127.0.0.1`, `[::1]` or `localhost`
/// as the whole host, with an optional port in range. `127.0.0.1.evil.test`,
/// `[::1]evil.test`, `localhost.evil.test`, `127.1` and `0x7f000001` are not this
/// computer, whatever a resolver might make of them.
fn is_loopback_http(url: &str) -> bool {
    let Some(parts) = parse_url(url) else {
        return false;
    };
    parts.scheme == "http"
        && (parts.host == "127.0.0.1" || parts.host == "::1" || parts.host == "localhost")
}

/// What [`Updater`] remembers between runs (`<data>/updates/state.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// Unix seconds of the last check that reached GitHub (or tried to).
    #[serde(default)]
    pub last_check: Option<u64>,
    /// A verified installer waiting for the next start.
    #[serde(default)]
    pub pending: Option<Pending>,
    /// The last update that was installed; `shown` once the window told the user.
    #[serde(default)]
    pub applied: Option<Applied>,
    /// Why the last check or install failed, for the window and `phoecord upgrade`.
    #[serde(default)]
    pub error: Option<String>,
    /// The pending version Discord's "ready, installs at the next start" toast was shown for
    /// (the loader writes it, once per version).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_toast: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub version: String,
    /// The version that downloaded it.
    #[serde(default)]
    pub from: String,
    /// File name inside `<data>/updates/`.
    pub file: String,
    pub sha256: String,
    pub page: String,
    /// Starts that tried to install it. After [`MAX_ATTEMPTS`] it is no longer tried on its own,
    /// so a setup that keeps failing cannot keep the window from opening; `phoecord upgrade`
    /// resets it.
    #[serde(default)]
    pub attempts: u32,
}

/// How often one downloaded update is tried before it waits for `phoecord upgrade`.
pub const MAX_ATTEMPTS: u32 = 2;

/// An unguessable name piece for staging files and folders: two fresh `RandomState`
/// keys (seeded by the OS per instance) hashed with a counter, the process and the
/// clock, so a name another local process could plant a link at cannot be predicted.
/// A predictable staging name is a link waiting to be followed.
fn random_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher as _, Hasher as _};
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut out = String::with_capacity(32);
    for _ in 0..2 {
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut h = RandomState::new().build_hasher();
        h.write_u64(n);
        h.write_u32(std::process::id());
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default(),
        );
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Whether `name` is one of [`execute`]'s private staging folders (`.apply-<token>`),
/// the only folders the sweep removes.
fn is_staging_dir(name: &str) -> bool {
    name.strip_prefix(".apply-")
        .is_some_and(|t| t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Writes `bytes` to `dir/name` whole or not at all: staged under a random name created
/// exclusively (`create_new`, owner-only on Unix), then renamed over `name`. A link
/// planted at `name` is removed first, so the rename replaces the link itself and never
/// writes through it to wherever it pointed.
fn write_random_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    use std::io::Write as _;
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let dest = dir.join(name);
    for _ in 0..64 {
        let tmp = dir.join(format!(".tmp-{}", random_token()));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut file = match opts.open(&tmp) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("writing {}", tmp.display())),
        };
        let written = file
            .write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(anyhow::Error::from)
            .and_then(|()| {
                drop(file);
                if std::fs::symlink_metadata(&dest).is_ok_and(|m| m.file_type().is_symlink()) {
                    std::fs::remove_file(&dest)?;
                }
                crate::discord_build::rename_held(&tmp, &dest).map_err(anyhow::Error::from)
            });
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        return written.with_context(|| format!("writing {}", dest.display()));
    }
    bail!("cannot stage a file in {}", dir.display())
}

/// A whole small file, at most `limit` bytes; `None` when it is missing, not a regular
/// file (a fifo would hang the open, a device would not end) or over the limit.
fn read_limited(path: &Path, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read as _;
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !m.file_type().is_symlink()) {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// [`verify_sums`] with this build's key set: `key`, and the second release key too when
/// `key` is the compiled-in one.
fn verify_sums_with_keys(
    key: &str,
    sums: &[u8],
    sig: &[u8],
    version: &Version,
) -> Result<(), Refused> {
    let first = minisign_verify::PublicKey::decode(key).map_err(|_| Refused::NoKey)?;
    match verify_sums(&first, sums, sig, version) {
        Err(Refused::BadSignature) if key == UPDATE_KEY => {
            let second =
                minisign_verify::PublicKey::decode(UPDATE_KEY_2).map_err(|_| Refused::NoKey)?;
            verify_sums(&second, sums, sig, version)
        }
        other => other,
    }
}

/// The version a pending record names, when it is written the one way a download writes
/// it: plain `x.y.z`, no prerelease or build part, no leading zeros or `v`.
fn pending_version(p: &Pending) -> Option<Version> {
    let v = Version::parse(&p.version).ok()?;
    (v.pre.is_empty() && v.build.is_empty() && v.to_string() == p.version).then_some(v)
}

fn sha256_written(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether a pending record is one a download could have written for this install:
/// the file is exactly [`asset_name`] of its version for this kind and processor, the
/// version and hash are written canonically, and nothing in it is oversized or carries
/// controls. `state.json` is a plain file in the data folder; a record edited by hand
/// (or by another program) must not name a file to run or to delete, so anything else
/// is neither run nor removed, only refused and, on the next check, downloaded afresh.
fn pending_is_valid(p: &Pending, kind: &Kind, arch: &str) -> bool {
    let Some(version) = pending_version(p) else {
        return false;
    };
    asset_name(kind, &version, arch).is_some_and(|name| name == p.file)
        && sha256_written(&p.sha256)
        && (p.from.is_empty()
            || Version::parse(&p.from)
                .is_ok_and(|v| v.pre.is_empty() && v.build.is_empty() && v.to_string() == p.from))
        && p.page.len() <= 2048
        && !p.page.bytes().any(|b| b <= b' ' || b == 0x7f)
        // The page is handed to the browser: only a web page, never a
        // `file:` or other scheme a hand-edited record could name.
        && (!p.page.contains(':')
            || p.page.starts_with("https://")
            || p.page.starts_with("http://"))
}

/// [`pending_is_valid`] without knowing the install kind ([`execute`] is handed actions,
/// not the updater): the file must be the asset name of its version for some kind and
/// processor this build could be.
fn pending_is_canonical(p: &Pending) -> bool {
    let kinds = [
        Kind::Nsis,
        Kind::MacApp {
            app: PathBuf::new(),
        },
        Kind::Deb,
        Kind::Rpm,
        Kind::AppImage {
            file: PathBuf::new(),
        },
    ];
    kinds.iter().any(|k| {
        ["x86_64", "aarch64"]
            .iter()
            .any(|a| pending_is_valid(p, k, a))
    })
}

/// The signed checksum list kept beside a download, checked again just before it is
/// applied: the signature must still verify, its trusted comment must name the pending
/// version, and its line for the pending file must be the pending hash. A download from
/// a build that kept no list (or a list since edited, swapped or removed) is refused
/// here and downloaded again by the next check, never applied on `state.json`'s word.
fn saved_sums_ok(dir: &Path, key: &str, p: &Pending) -> bool {
    let Some(version) = pending_version(p) else {
        return false;
    };
    let (Some(sums), Some(sig)) = (
        read_limited(&dir.join(SUMS), SUMS_LIMIT),
        read_limited(&dir.join(SUMS_SIG), SIG_LIMIT),
    ) else {
        return false;
    };
    verify_sums_with_keys(key, &sums, &sig, &version).is_ok()
        && parse_sums(&String::from_utf8_lossy(&sums))
            .get(&p.file)
            .is_some_and(|hash| hash == &p.sha256)
}

/// The SHA-256 of a file, streamed (the installer is hundreds of MB).
fn hash_file(path: &Path) -> Option<String> {
    use sha2::Digest as _;
    use std::io::Read as _;
    // A link is not hashed through, and nothing past the asset limit is
    // read: a planted huge file (or device) must not be hashed whole on
    // every start.
    if !std::fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink() && m.len() <= ASSET_LIMIT)
    {
        return None;
    }
    let mut f = std::fs::File::open(path).ok()?.take(ASSET_LIMIT + 1);
    let mut read = 0u64;
    let mut hash = sha2::Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                read += n as u64;
                if read > ASSET_LIMIT {
                    return None;
                }
                hash.update(&buf[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    Some(crate::system::hex_of(&hash.finalize()))
}

/// The state file's lock, held while one updater merges and writes it: the same OS
/// lock as the apply lock, on its own file, waited for briefly (a save is short).
/// Giving up is an error rather than a write that races another updater's.
fn state_lock(dir: &Path) -> Result<std::fs::File> {
    let start = std::time::Instant::now();
    loop {
        match apply_lock::open(&dir.join("state.lock"))? {
            Some(file) => return Ok(file),
            None if start.elapsed() < std::time::Duration::from_secs(5) => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            None => bail!("another PhoeCord process is writing the update state"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub from: String,
    pub to: String,
    pub page: String,
    #[serde(default)]
    pub shown: bool,
    /// Discord's "PhoeCord updated" toast was shown (the loader writes it); apart from `shown`,
    /// which is the window's.
    #[serde(default)]
    pub toast_shown: bool,
}

/// The result of [`Updater::check`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    /// Checked less than [`CHECK_EVERY`] ago.
    NotDue,
    UpToDate,
    /// Downloaded and verified; installed at the next start.
    Ready(Pending),
    /// Portable mode: PhoeCord never updates itself (and asks nobody); the PhoeCord Portable
    /// launcher does ([`PORTABLE_NOTE`]).
    Portable,
    /// A newer release exists, but this kind of install is not updated automatically.
    Manual {
        version: String,
        page: String,
    },
}

/// Why a release was refused. Kept apart from network errors so the text can say "refused".
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// This build carries no usable [`UPDATE_KEY`].
    NoKey,
    NoAsset(String),
    /// An Intel Mac and the release has no `_x64.dmg`: releases since 0.10.1 are Apple Silicon only.
    NoIntelMac,
    NoSums,
    NoSignature,
    /// The signature is malformed, made with another key, or does not match `SHA256SUMS`.
    BadSignature,
    /// The signature is valid but its trusted comment names another release.
    WrongRelease(String),
    NotListed(String),
    Mismatch(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NoKey => write!(f, "this build has no update signing key"),
            Refused::NoSignature => write!(f, "the release has no {SUMS_SIG}"),
            Refused::BadSignature => write!(f, "{SUMS_SIG} does not verify with PhoeCord's key"),
            Refused::WrongRelease(c) => {
                write!(f, "{SUMS_SIG} was made for another release ({c:?})")
            }
            Refused::NoAsset(n) => write!(f, "the release has no {n}"),
            Refused::NoIntelMac => write!(
                f,
                "macOS Intel builds are no longer published (Apple Silicon only); \
                 build PhoeCord from source to keep up to date"
            ),
            Refused::NoSums => write!(f, "the release has no {SUMS}"),
            Refused::NotListed(n) => write!(f, "{n} is not listed in {SUMS}"),
            Refused::Mismatch(n) => write!(f, "{n} does not match its line in {SUMS}"),
        }
    }
}

impl std::error::Error for Refused {}

/// Checks, downloads and remembers updates for one install.
pub struct Updater<'a> {
    /// `<data>/updates`.
    pub dir: PathBuf,
    pub current: Version,
    pub kind: Kind,
    /// `std::env::consts::ARCH`.
    pub arch: String,
    pub url: String,
    /// [`site_url`]: where to find the latest release when the API list fails.
    pub site: Option<String>,
    /// [`mirror_url`]: where to look when GitHub cannot be reached.
    pub mirror: Option<String>,
    /// `minisign.pub` text; [`UPDATE_KEY`] outside tests.
    pub key: String,
    pub fetch: &'a dyn Fetch,
    /// Portable mode (`phoecord_core::portable`): never asks for, downloads or runs a setup.
    pub portable: bool,
}

impl<'a> Updater<'a> {
    /// The updater of this build, with its data in `data_dir`.
    pub fn system(data_dir: &Path, exe: &Path, fetch: &'a dyn Fetch) -> Updater<'a> {
        Updater {
            dir: data_dir.join(DIR),
            current: current_version(),
            kind: appimage(
                exe,
                &|p| read_limited(p, 64 << 10).and_then(|b| String::from_utf8(b).ok()),
                &|p| p.is_file(),
            )
            .filter(|_| Os::current() == Os::Linux)
            .unwrap_or_else(|| detect(Os::current(), exe, &|p| p.exists())),
            arch: std::env::consts::ARCH.to_string(),
            url: releases_url(),
            site: site_url(),
            mirror: mirror_url(),
            key: UPDATE_KEY.to_string(),
            fetch,
            portable: phoecord_core::portable::current().is_some(),
        }
    }

    pub fn state(&self) -> State {
        read_limited(&self.dir.join(STATE_FILE), 1 << 20)
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save(&self, s: &State) -> Result<()> {
        std::fs::create_dir_all(&self.dir)
            .with_context(|| format!("creating {}", self.dir.display()))?;
        // One updater writes the state at a time: two starts saving together each
        // merged against the file the other was about to replace, and one write
        // silently undid the other (a counted try, a recorded error). The lock is the
        // OS's, like the apply lock, so a crash leaves nobody locked out. (The loader
        // still writes its toast marks without it; the merge below keeps those.)
        let _guard = state_lock(&self.dir)?;
        // The loader writes `ready_toast` (and an applied update's `toast_shown`) into
        // the same file while a check here holds an older copy: saving that copy whole
        // used to erase what the loader had just recorded, and the toast came again.
        let mut s = s.clone();
        let now = self.state();
        if s.ready_toast.is_none() {
            s.ready_toast = now.ready_toast;
        }
        if let (Some(a), Some(b)) = (&mut s.applied, &now.applied)
            && a.to == b.to
            && b.toast_shown
        {
            a.toast_shown = true;
        }
        // Whole or not at all, staged under a random name created exclusively: two
        // processes saving at once staged into one fixed `.tmp` and renamed each
        // other's half, and a link planted at `state.json` was written through.
        write_random_atomic(&self.dir, STATE_FILE, &serde_json::to_vec_pretty(&s)?)
    }

    /// Look for a newer release and download it. `now` is Unix seconds; `force` ignores
    /// [`CHECK_EVERY`]. The error text is also kept in [`State::error`].
    pub fn check(&self, now: u64, force: bool) -> Result<Checked> {
        if self.skip_portable() {
            return Ok(Checked::Portable);
        }
        let mut s = self.state();
        if !force && s.last_check.is_some_and(|t| !check_is_old(t, now)) {
            return Ok(match s.pending {
                Some(p)
                    if self.is_newer(&p.version)
                        && pending_is_valid(&p, &self.kind, &self.arch) =>
                {
                    Checked::Ready(p)
                }
                _ => Checked::NotDue,
            });
        }
        if force
            && let Some(p) = &mut s.pending
            && pending_is_valid(p, &self.kind, &self.arch)
        {
            // Asked for by hand: a download that failed to install gets its tries back.
            p.attempts = 0;
        }
        // Recorded before the request, so a failing network is not asked again on every start.
        s.last_check = Some(now);
        self.save(&s)?;
        let r = self.check_now(&mut s);
        s.error = match &r {
            Err(e) => Some(format!("{e:#}")),
            // "did not install after N tries" stays until `phoecord upgrade` resets the tries.
            Ok(_)
                if s.pending
                    .as_ref()
                    .is_some_and(|p| p.attempts >= MAX_ATTEMPTS) =>
            {
                s.error.take()
            }
            Ok(_) => None,
        };
        self.save(&s)?;
        r
    }

    /// Portable mode: `true`, and the skip said once in the log. No request, no download, no setup.
    pub fn skip_portable(&self) -> bool {
        if self.portable
            && let Some(line) = phoecord_core::portable::note_skipped(PORTABLE_NOTE)
        {
            tracing::info!("{line}");
        }
        self.portable
    }

    /// Asks GitHub, and [`Self::mirror`] when GitHub cannot be reached, for the list or for a file.
    /// What was refused (a wrong signature or hash, a missing file) is not asked for elsewhere.
    fn check_now(&self, s: &mut State) -> Result<Checked> {
        let github = match self.check_github(s) {
            Err(e) if e.downcast_ref::<Refused>().is_none() => e,
            done => return done,
        };
        let Some(mirror) = &self.mirror else {
            return Err(github);
        };
        self.latest_from_site(mirror)
            .and_then(|mut release| {
                // The site has the files, not a page for every release.
                release.page = format!("{mirror}/download");
                self.take(s, &[release])
            })
            .map_err(|e| match e.downcast_ref::<Refused>() {
                Some(_) => e,
                None => anyhow!("{github:#}; {mirror}: {e:#}"),
            })
    }

    fn check_github(&self, s: &mut State) -> Result<Checked> {
        let releases = match self.release_list() {
            Ok(r) => r,
            Err(api) => match &self.site {
                Some(site) => vec![
                    self.latest_from_site(site)
                        .map_err(|e| anyhow!("{api:#}; the releases page: {e:#}"))?,
                ],
                None => return Err(api),
            },
        };
        self.take(s, &releases)
    }

    /// The release list, page by page: one page of 20 that is all drafts and
    /// prereleases used to hide the newest stable release behind it, and the check
    /// said "up to date". Pages are followed while a full page brought no release
    /// newer than this build, up to a bound; a list that is not GitHub's paging
    /// (a local mirror's file) is read once, as before.
    fn release_list(&self) -> Result<Vec<Release>> {
        const PER_PAGE: usize = 20;
        const PAGES: u32 = 5;
        let mut releases = Vec::new();
        for page in 1..=PAGES {
            let url = if page == 1 {
                self.url.clone()
            } else if self.url.contains('?') {
                format!("{}&page={page}", self.url)
            } else {
                format!("{}?page={page}", self.url)
            };
            let list = self.fetch.get(&url, LIST_LIMIT)?;
            let raw = serde_json::from_slice::<Vec<serde_json::Value>>(&list)
                .map(|v| v.len())
                .unwrap_or(0);
            releases.extend(parse_releases(&list)?);
            if raw < PER_PAGE || newest_after(&releases, &self.current).is_some() {
                break;
            }
        }
        Ok(releases)
    }

    /// Downloads and checks the newest of `releases`, if this build is older.
    fn take(&self, s: &mut State, releases: &[Release]) -> Result<Checked> {
        let Some(rel) = newest_after(releases, &self.current) else {
            return Ok(Checked::UpToDate);
        };
        let version = rel.version.to_string();
        let Some(name) = asset_name(&self.kind, &rel.version, &self.arch) else {
            return Ok(Checked::Manual {
                version,
                page: rel.page.clone(),
            });
        };
        if let Some(p) = &s.pending
            && p.version == version
            && pending_is_valid(p, &self.kind, &self.arch)
            // One that failed to install is not downloaded again on its own, whatever became of
            // its file: only a newer release replaces it. One that may still install is
            // kept only while its saved signed list and its file still check out; a
            // record that fails either is downloaded afresh, never applied as it stands.
            && (p.attempts >= MAX_ATTEMPTS
                || (saved_sums_ok(&self.dir, &self.key, p) && self.file_ok(p)))
        {
            return Ok(Checked::Ready(p.clone()));
        }
        let Some(asset) = rel.assets.iter().find(|a| a.name == name) else {
            let intel_mac = matches!(self.kind, Kind::MacApp { .. }) && self.arch != "aarch64";
            return Err(if intel_mac {
                Refused::NoIntelMac
            } else {
                Refused::NoAsset(name.clone())
            }
            .into());
        };
        let sums = rel
            .assets
            .iter()
            .find(|a| a.name == SUMS)
            .ok_or(Refused::NoSums)?;
        let sig = rel
            .assets
            .iter()
            .find(|a| a.name == SUMS_SIG)
            .ok_or(Refused::NoSignature)?;
        let sums = self.fetch.get(&sums.url, SUMS_LIMIT)?;
        let sig = self.fetch.get(&sig.url, SIG_LIMIT)?;
        verify_sums_with_keys(&self.key, &sums, &sig, &rel.version)?;
        let expected = parse_sums(&String::from_utf8_lossy(&sums))
            .remove(&name)
            .ok_or_else(|| Refused::NotListed(name.clone()))?;
        let bytes = self.fetch.get(&asset.url, ASSET_LIMIT)?;
        if sha256_hex(&bytes) != expected {
            return Err(Refused::Mismatch(name).into());
        }
        // The new download is in place before the older one goes: a write that fails
        // must not leave the state pointing at a file that was just deleted. The signed
        // list and its signature are kept beside it, so applying it later re-checks
        // them instead of trusting `state.json` ([`saved_sums_ok`]). All three are
        // staged under random names created exclusively: the old fixed `.part-<pid>`
        // name could be a link planted at whatever it pointed to.
        write_random_atomic(&self.dir, &name, &bytes)?;
        write_random_atomic(&self.dir, SUMS, &sums)?;
        write_random_atomic(&self.dir, SUMS_SIG, &sig)?;
        if let Some(old) = s.pending.take()
            && old.file != name
            // Only a record a download could have written names a file to delete:
            // an edited record must not turn the next check into deleting that path.
            && pending_is_valid(&old, &self.kind, &self.arch)
        {
            let _ = std::fs::remove_file(self.dir.join(&old.file));
        }
        let p = Pending {
            version,
            from: self.current.to_string(),
            file: name,
            sha256: expected,
            page: rel.page.clone(),
            attempts: 0,
        };
        s.pending = Some(p.clone());
        Ok(Checked::Ready(p))
    }

    /// The latest published release, read from the repository's pages instead of the API: its
    /// version is the trusted comment of `releases/latest/download/SHA256SUMS.minisig`, and the
    /// files are named from it. Nothing here is trusted yet: [`Self::check_now`] checks the
    /// signature (and that its comment is this version) before any file is used, as for the API.
    fn latest_from_site(&self, site: &str) -> Result<Release> {
        let sig = self.fetch.get(
            &format!("{site}/releases/latest/download/{SUMS_SIG}"),
            SIG_LIMIT,
        )?;
        let sig = std::str::from_utf8(&sig).map_err(|_| Refused::BadSignature)?;
        let sig = minisign_verify::Signature::decode(sig).map_err(|_| Refused::BadSignature)?;
        let comment = sig.trusted_comment().trim_end();
        let version = comment
            .strip_prefix("phoecord ")
            .filter(|v| !v.contains('-') && !v.contains('+'))
            .and_then(|v| Version::parse(v).ok())
            .ok_or_else(|| Refused::WrongRelease(comment.to_string()))?;
        let tag = format!("v{version}");
        let file = |name: &str| Asset {
            name: name.to_string(),
            url: format!("{site}/releases/download/{tag}/{name}"),
        };
        let mut assets = vec![file(SUMS), file(SUMS_SIG)];
        if let Some(name) = asset_name(&self.kind, &version, &self.arch) {
            assets.push(file(&name));
        }
        Ok(Release {
            page: format!("{site}/releases/tag/{tag}"),
            tag,
            version,
            assets,
        })
    }

    fn is_newer(&self, version: &str) -> bool {
        Version::parse(version).is_ok_and(|v| v > self.current)
    }

    fn file_ok(&self, p: &Pending) -> bool {
        hash_file(&self.dir.join(&p.file)).is_some_and(|hash| hash == p.sha256)
    }

    /// Keep `why` as the state's error, once: the same refusal at every start must not
    /// rewrite the state (or re-show itself) each time.
    fn note_error(&self, s: &mut State, why: String) -> Result<()> {
        if s.error.as_deref() != Some(why.as_str()) {
            s.error = Some(why);
            self.save(s)?;
        }
        Ok(())
    }

    /// The downloaded installer to apply now: its record must be one a download could
    /// have written, its saved signed list must still verify for its version and name
    /// its hash, and the file is hashed again. A record that fails the first two is
    /// refused and left exactly as it is (nothing run, nothing deleted; the next check
    /// downloads afresh); a file that changed on disk is deleted and forgotten.
    pub fn ready(&self) -> Result<Option<(Pending, PathBuf)>> {
        if self.skip_portable() {
            return Ok(None);
        }
        let mut s = self.state();
        let Some(p) = s.pending.clone() else {
            return Ok(None);
        };
        if !self.is_newer(&p.version) || p.attempts >= MAX_ATTEMPTS {
            return Ok(None); // settled by [`Self::settle`], or waiting for `phoecord upgrade`
        }
        if !pending_is_valid(&p, &self.kind, &self.arch) {
            self.note_error(
                &mut s,
                concat!(
                    "the waiting update's record is not one PhoeCord wrote; ",
                    "run `phoecord upgrade` to download it again"
                )
                .into(),
            )?;
            return Ok(None);
        }
        if !saved_sums_ok(&self.dir, &self.key, &p) {
            self.note_error(
                &mut s,
                format!(
                    concat!(
                        "the waiting update's {} does not verify for {}; ",
                        "run `phoecord upgrade` to download it again"
                    ),
                    SUMS_SIG, p.version
                ),
            )?;
            return Ok(None);
        }
        if self.file_ok(&p) {
            let path = self.dir.join(&p.file);
            return Ok(Some((p, path)));
        }
        let _ = std::fs::remove_file(self.dir.join(&p.file));
        s.pending = None;
        s.error = Some(Refused::Mismatch(p.file).to_string());
        self.save(&s)?;
        Ok(None)
    }

    /// At every start: when this build is (at least) the pending version, the update went in:
    /// remember it as applied and remove the installer. Returns an applied update not yet shown.
    pub fn settle(&self) -> Result<Option<Applied>> {
        let mut s = self.state();
        // A record no download wrote settles nothing and sweeps nothing: its file
        // field must not name a path to delete, and the sweep must not take the
        // installers around it either while the record is in doubt.
        if s.pending
            .as_ref()
            .is_some_and(|p| !pending_is_valid(p, &self.kind, &self.arch))
        {
            return Ok(s.applied.filter(|a| !a.shown));
        }
        if let Some(p) = s.pending.clone()
            && !self.is_newer(&p.version)
        {
            let _ = std::fs::remove_file(self.dir.join(&p.file));
            s.pending = None;
            s.error = None;
            // A newer one put in by hand goes past the download that waited.
            let to = self.current.to_string();
            s.applied = Some(Applied {
                from: p.from,
                page: p.page.replace(&p.version, &to),
                to,
                shown: false,
                toast_shown: false,
            });
            self.save(&s)?;
        }
        self.sweep(s.pending.as_ref().map(|p| p.file.as_str()));
        Ok(s.applied.filter(|a| !a.shown))
    }

    /// Deletes the installers an earlier update left in `<data>/updates/` (`PhoeCord_*` setups,
    /// disk images, packages and their `.part` files), except `keep`, the download still waiting
    /// to be applied, and the private staging folders an apply left behind (a setup that
    /// was spawned from one keeps it until it is done; once no apply holds the lock,
    /// what is left is a leftover). `state.json`, the signed list and the relaunch file
    /// stay. Best effort.
    pub fn sweep(&self, keep: Option<&str>) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let applying = ApplyLock::is_held(&self.dir);
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("PhoeCord_") && Some(name.as_str()) != keep && e.path().is_file() {
                let _ = std::fs::remove_file(e.path());
            } else if !applying
                && is_staging_dir(&name)
                && e.file_type().is_ok_and(|kind| kind.is_dir())
            {
                // `file_type` does not follow links: a link wearing a staging
                // name loses only itself, never the tree it points at.
                let _ = std::fs::remove_dir_all(e.path());
            } else if !applying
                && is_staging_dir(&name)
                && e.file_type().is_ok_and(|kind| kind.is_symlink())
            {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    /// The lock to install `p`, the download [`Self::ready`] gave; `None` when another process is
    /// installing it, or did so since. Hand it to [`execute`].
    pub fn lock(&self, p: &Pending) -> Option<ApplyLock> {
        let lock = ApplyLock::take(&self.dir)
            .inspect_err(|e| tracing::warn!("cannot lock the update: {e}"))
            .ok()
            .flatten()?;
        // Decided again inside the lock, all of it: what `ready` saw may have been
        // installed, replaced or used up its tries while this process waited.
        let now = self.state();
        (now.pending.as_ref() == Some(p)
            && pending_is_valid(p, &self.kind, &self.arch)
            && self.is_newer(&p.version)
            && p.attempts < MAX_ATTEMPTS
            && saved_sums_ok(&self.dir, &self.key, p)
            && self.file_ok(p))
        .then_some(lock)
    }

    /// Whether another process is installing a newer PhoeCord than this one right now. The new
    /// build, started by the setup while it still runs, is not newer than itself: `false`.
    pub fn being_applied(&self) -> bool {
        !self.portable
            && self.state().pending.is_some_and(|p| {
                self.is_newer(&p.version) && pending_is_valid(&p, &self.kind, &self.arch)
            })
            && ApplyLock::is_held(&self.dir)
    }

    /// Waits for that install, at most [`apply_lock::WAIT`]. `false`: it still runs.
    pub fn wait_applied(&self) -> bool {
        ApplyLock::wait(&self.dir, apply_lock::WAIT)
    }

    /// Count one try to install the pending update; call it right before [`execute`].
    pub fn begin_apply(&self) -> Result<()> {
        let mut s = self.state();
        if let Some(p) = &mut s.pending
            && pending_is_valid(p, &self.kind, &self.arch)
            && self.is_newer(&p.version)
            && p.attempts < MAX_ATTEMPTS
        {
            // Saturating and capped, whatever a record held: a count that wrapped
            // would hand a failing (or edited) download its tries back forever.
            p.attempts = p.attempts.saturating_add(1).min(MAX_ATTEMPTS);
            if p.attempts >= MAX_ATTEMPTS {
                s.error = Some(format!(
                    "PhoeCord {} did not install after {} tries; run `phoecord upgrade` to try again, or install it by hand",
                    p.version, p.attempts
                ));
            }
        }
        self.save(&s)
    }

    /// The window told the user about the applied update.
    pub fn mark_shown(&self) -> Result<()> {
        let mut s = self.state();
        if let Some(a) = &mut s.applied {
            a.shown = true;
        }
        self.save(&s)
    }

    /// Keep why an install did not go through, for the window and `phoecord upgrade`.
    pub fn record_error(&self, why: &str) -> Result<()> {
        let mut s = self.state();
        s.error = Some(why.to_string());
        self.save(&s)
    }
}

/// Who applies the update: the installer window, or `phoecord launch` (the "Discord Phoenix
/// (PhoeCord)" shortcut) before it starts the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Window,
    /// The new build then starts the client the click asked for ([`NSIS_RUN_CLIENT`],
    /// [`save_relaunch`]).
    Launch,
}

/// One step of applying an update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Start `program` and let it run on after this process exits; the caller exits next.
    Spawn { program: PathBuf, args: Vec<String> },
    /// Run `program` and wait; a non-zero exit fails the update.
    Run { program: PathBuf, args: Vec<String> },
    /// macOS: replace the bundle `app` by the one in `dmg`.
    ReplaceApp { dmg: PathBuf, app: PathBuf },
    /// Linux: put the downloaded AppImage `new` in place of `file`.
    ReplaceFile { new: PathBuf, file: PathBuf },
    /// Start this window again (the new build) and exit.
    Relaunch { program: PathBuf },
}

/// The NSIS switches PhoeCord's template understands (`assets/installer/nsis/installer.nsi`):
/// `/S` silent, `/R` start the window afterwards (no flag of its own may start with `P`, `R` or
/// `S`: NSIS `GetOptions` matches prefixes).
pub const NSIS_SILENT: &str = "/S";
pub const NSIS_RELAUNCH: &str = "/R";
/// Start `phoecord resume-launch` afterwards (and after a failed install too): the launch that
/// handed over to the setup, with the arguments [`save_relaunch`] kept.
pub const NSIS_RUN_CLIENT: &str = "/LAUNCHCLIENT";
/// Install nothing: unpack this setup's `phoecord.exe` into a temporary folder and run its
/// `warm-client` ([`crate::warm`]). Every later setup must know it, since the release before
/// starts the setup it downloaded with it while Discord runs.
pub const NSIS_WARM: &str = "/WARMCLIENT";
/// Do not create the desktop shortcut (#1137): an update never puts back one the user removed.
pub const NSIS_NO_DESKTOP: &str = "/NODESKTOP";

/// `packaging/appimage/AppRun`'s argument that only copies the programs out.
pub const APPIMAGE_UNPACK: &str = "--unpack";

/// The `/D=<folder>` switch of the setup: the folder of the running install, which `window` (the
/// installer window binary) sits in, next to `phoecord`. `None` when it has no folder.
pub fn nsis_install_dir(window: &Path) -> Option<String> {
    let dir = window.parent().filter(|d| !d.as_os_str().is_empty())?;
    Some(format!("/D={}", dir.display()))
}

/// How to install `file` from `who`. `window` is the installer window binary. `None`: this
/// install cannot be updated from here, the window does it.
/// A system tool by absolute path, never by `PATH` lookup: what runs as root through
/// `pkexec`, or mounts a disk image, must not be whatever a writable `PATH` entry
/// holds. The first candidate that is there wins (NixOS keeps its setuid `pkexec`
/// wrapper apart); when none is, the usual place is named and the run fails there
/// rather than falling back to a search.
fn system_tool(candidates: &[&str], usual: &str) -> PathBuf {
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(usual))
}

pub fn plan(kind: &Kind, file: &Path, who: Who, window: &Path) -> Option<Vec<Action>> {
    // NSIS `/D=` must be the last argument and is not quoted ([`add_args`]). It pins the setup to the folder
    // of the running install: without it the setup takes the folder from the registry, and a
    // stale entry (an install that was moved or removed) sends the update to the wrong place.
    let spawn = |args: &[&str]| Action::Spawn {
        program: file.to_path_buf(),
        args: args
            .iter()
            .map(|a| a.to_string())
            .chain(std::iter::once(NSIS_NO_DESKTOP.to_string()))
            .chain(nsis_install_dir(window))
            .collect(),
    };
    Some(match (kind, who) {
        // The setup stops PhoeCord's processes (`phoecord stop`) and the window before it copies
        // anything: the files of a running program are locked on Windows.
        (Kind::Nsis, Who::Window) => vec![spawn(&[NSIS_SILENT, NSIS_RELAUNCH])],
        (Kind::Nsis, Who::Launch) => vec![spawn(&[NSIS_SILENT, NSIS_RUN_CLIENT])],
        // macOS and Linux replace the files of a running program without trouble.
        (Kind::MacApp { app }, Who::Window) => vec![
            Action::ReplaceApp {
                dmg: file.to_path_buf(),
                app: app.clone(),
            },
            Action::Relaunch {
                program: window.to_path_buf(),
            },
        ],
        (Kind::Deb | Kind::Rpm, Who::Window) => {
            let file = file.display().to_string();
            // `--` before the package: a file name must never be read as an option by
            // the tool that runs as root, whatever the download was called.
            let args = if *kind == Kind::Deb {
                let dpkg = system_tool(
                    &["/usr/bin/dpkg", "/bin/dpkg", "/usr/sbin/dpkg", "/sbin/dpkg"],
                    "/usr/bin/dpkg",
                );
                vec![dpkg.display().to_string(), "-i".into(), "--".into(), file]
            } else {
                // Releases before 1.6.12 have no OpenPGP signature, and rpm 6 refuses such a
                // package by default. The file was checked against the signed `SHA256SUMS` just
                // before this; rpm still checks the package's own digests.
                let rpm = system_tool(
                    &["/usr/bin/rpm", "/bin/rpm", "/usr/sbin/rpm", "/sbin/rpm"],
                    "/usr/bin/rpm",
                );
                vec![
                    rpm.display().to_string(),
                    "-U".into(),
                    "--replacepkgs".into(),
                    "--nosignature".into(),
                    "--".into(),
                    file,
                ]
            };
            vec![
                Action::Run {
                    program: system_tool(
                        &[
                            "/run/wrappers/bin/pkexec",
                            "/usr/bin/pkexec",
                            "/bin/pkexec",
                            "/usr/local/bin/pkexec",
                        ],
                        "/usr/bin/pkexec",
                    ),
                    args,
                },
                Action::Relaunch {
                    program: window.to_path_buf(),
                },
            ]
        }
        // The new file in place of the old one, then its programs out into the data folder, where
        // the window runs from. No password: the file is the user's.
        (Kind::AppImage { file: old }, Who::Window) => vec![
            Action::ReplaceFile {
                new: file.to_path_buf(),
                file: old.clone(),
            },
            Action::Run {
                program: old.clone(),
                args: vec![APPIMAGE_UNPACK.to_string()],
            },
            Action::Relaunch {
                program: window.to_path_buf(),
            },
        ],
        // A launch on macOS and Linux leaves it to the window: the client starts at once instead.
        (Kind::Deb | Kind::Rpm | Kind::MacApp { .. } | Kind::AppImage { .. }, Who::Launch)
        | (Kind::Portable, _) => return None,
    })
}

/// Adds `args` to `cmd`, `/D=<folder>` as it stands. NSIS takes that switch only right after a space
/// and reads it to the end of the line, "must not contain any quotes, even if the path contains
/// spaces" (its manual, 3.2.1; `exehead/Main.c`); `Command::args` puts an argument with a space in
/// quotes, and the setup then went to the folder in the registry instead.
fn add_args(cmd: &mut Command, args: &[String]) {
    for a in args {
        #[cfg(windows)]
        if a.starts_with("/D=") {
            std::os::windows::process::CommandExt::raw_arg(cmd, a);
            continue;
        }
        cmd.arg(a);
    }
}

/// Drops the loader-injection variables from a child: nothing an update starts (a setup,
/// `pkexec`, a macOS tool, the new window) may load a library named by the environment
/// this process happened to inherit.
fn scrub_env(cmd: &mut Command) -> &mut Command {
    for name in [
        "LD_PRELOAD",
        "LD_LIBRARY_PATH",
        "LD_AUDIT",
        "DYLD_INSERT_LIBRARIES",
        "DYLD_LIBRARY_PATH",
        "DYLD_FRAMEWORK_PATH",
        "DYLD_FALLBACK_LIBRARY_PATH",
        "DYLD_FALLBACK_FRAMEWORK_PATH",
    ] {
        cmd.env_remove(name);
    }
    cmd
}

/// The downloaded file a plan applies: the spawned setup, the disk image, the new
/// AppImage, or the package named to `pkexec` (the argument with the update state
/// beside it).
fn payload_of(actions: &[Action]) -> Option<PathBuf> {
    for a in actions {
        match a {
            Action::Spawn { program, .. } => return Some(program.clone()),
            Action::ReplaceApp { dmg, .. } => return Some(dmg.clone()),
            Action::ReplaceFile { new, .. } => return Some(new.clone()),
            Action::Run { args, .. } => {
                for arg in args {
                    let path = PathBuf::from(arg);
                    if path.parent().is_some_and(|d| d.join(STATE_FILE).is_file()) {
                        return Some(path);
                    }
                }
            }
            Action::Relaunch { .. } => {}
        }
    }
    None
}

/// A private copy of the download, made by [`stage_payload`]: removed when dropped,
/// unless a spawned setup is still running from it (`keep`), in which case the next
/// start's sweep takes it once no apply holds the lock.
struct Staged {
    dir: PathBuf,
    sha256: String,
    keep: bool,
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

/// Checks the plan's download once more, immediately before it is applied, and copies
/// it into a private folder of its own to be applied from there. Between [`Updater::ready`]
/// hashing the file in `<data>/updates/` and the OS installer opening it, anything with
/// write access to that folder could have swapped it; the record, the saved signed
/// list and the hash are therefore all decided again here, the copy is hashed after
/// copying, and the folder it sits in is random-named, created exclusively and
/// owner-only on Unix, so the file the installer opens is the file that was checked.
/// Every action that named the download is pointed at the copy: the Windows setup,
/// `pkexec` with the package, the macOS disk image and the new AppImage alike.
fn stage_payload(actions: &[Action], key: &str) -> Result<(Vec<Action>, Staged)> {
    let payload = payload_of(actions)
        .context("this update plan names no downloaded file; refusing to apply it")?;
    let dir = payload
        .parent()
        .context("the downloaded update has no folder; refusing to apply it")?;
    let dir = if dir.is_absolute() {
        dir.to_path_buf()
    } else {
        std::env::current_dir()
            .context("finding the current folder")?
            .join(dir)
    };
    let state: State = read_limited(&dir.join(STATE_FILE), 1 << 20)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .context("the update state cannot be read; refusing to apply the download")?;
    let pending = state
        .pending
        .context("no update is waiting in the state; refusing to apply the download")?;
    if !pending_is_canonical(&pending)
        || payload
            .file_name()
            .is_none_or(|n| n != pending.file.as_str())
    {
        bail!("the waiting update's record is not one PhoeCord wrote; refusing to apply it");
    }
    if !saved_sums_ok(&dir, key, &pending) {
        bail!(
            "the waiting update's {SUMS_SIG} does not verify for {}; refusing to apply it",
            pending.version
        );
    }
    if hash_file(&payload).is_none_or(|hash| hash != pending.sha256) {
        bail!("{}", Refused::Mismatch(pending.file.clone()));
    }
    // The private folder, beside the download (same filesystem, the user's own data
    // folder): random name, created exclusively, owner-only where modes exist.
    let mut staging = None;
    for _ in 0..64 {
        let candidate = dir.join(format!(".apply-{}", random_token()));
        #[allow(unused_mut)] // mutated only on Unix, for the mode
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        match builder.create(&candidate) {
            Ok(()) => {
                staging = Some(candidate);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(e).with_context(|| format!("creating {}", candidate.display()));
            }
        }
    }
    let staging = staging.context("cannot make a private folder for the update")?;
    let staged = Staged {
        dir: staging,
        sha256: pending.sha256.clone(),
        keep: false,
    };
    let copy = staged.dir.join(&pending.file);
    let copied = (|| -> Result<()> {
        let mut from = std::fs::File::open(&payload)
            .with_context(|| format!("reading {}", payload.display()))?;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o700);
        }
        let mut to = opts
            .open(&copy)
            .with_context(|| format!("writing {}", copy.display()))?;
        std::io::copy(&mut from, &mut to).with_context(|| format!("writing {}", copy.display()))?;
        to.sync_all()
            .with_context(|| format!("writing {}", copy.display()))?;
        drop(to);
        Ok(())
    })();
    copied?;
    // The copy, hashed as it now stands: a source swapped mid-copy is caught here,
    // and after this the private folder is what keeps the checked bytes checked.
    if hash_file(&copy).is_none_or(|hash| hash != pending.sha256) {
        bail!("{}", Refused::Mismatch(pending.file.clone()));
    }
    let payload_text = payload.display().to_string();
    let copy_text = copy.display().to_string();
    let actions = actions
        .iter()
        .map(|a| match a {
            Action::Spawn { program, args } => Action::Spawn {
                program: if *program == payload {
                    copy.clone()
                } else {
                    program.clone()
                },
                args: args.clone(),
            },
            Action::Run { program, args } => Action::Run {
                program: if *program == payload {
                    copy.clone()
                } else {
                    program.clone()
                },
                args: args
                    .iter()
                    .map(|arg| {
                        if *arg == payload_text {
                            copy_text.clone()
                        } else {
                            arg.clone()
                        }
                    })
                    .collect(),
            },
            Action::ReplaceApp { dmg, app } => Action::ReplaceApp {
                dmg: if *dmg == payload {
                    copy.clone()
                } else {
                    dmg.clone()
                },
                app: app.clone(),
            },
            Action::ReplaceFile { new, file } => Action::ReplaceFile {
                new: if *new == payload {
                    copy.clone()
                } else {
                    new.clone()
                },
                file: file.clone(),
            },
            Action::Relaunch { program } => Action::Relaunch {
                program: program.clone(),
            },
        })
        .collect();
    Ok((actions, staged))
}

/// Whether `program` names a file rather than something to search `PATH` for.
fn names_a_file(program: &Path) -> bool {
    program.parent().is_some_and(|d| !d.as_os_str().is_empty())
}

/// Carry out [`plan`]'s actions, holding `lock` ([`Updater::lock`]); a spawned setup keeps it
/// until it is done. The download is re-checked and copied to a private folder first
/// ([`stage_payload`]) and applied from there. Returns `true` when the caller must exit
/// now (a spawned installer or a relaunched window takes over).
pub fn execute(actions: &[Action], lock: ApplyLock) -> Result<bool> {
    let (actions, mut staged) = stage_payload(actions, UPDATE_KEY)?;
    // Decided before anything runs: a plan naming a bare program would search `PATH`
    // for it, and finding that out halfway (after the AppImage was replaced, say)
    // would leave the update half applied.
    for a in &actions {
        let program = match a {
            Action::Spawn { program, .. }
            | Action::Run { program, .. }
            | Action::Relaunch { program } => Some(program),
            Action::ReplaceApp { .. } | Action::ReplaceFile { .. } => None,
        };
        if let Some(program) = program
            && !names_a_file(program)
        {
            bail!("refusing to run {} from a PATH search", program.display());
        }
    }
    let mut exit = false;
    let mut lock = Some(lock);
    for a in &actions {
        match a {
            Action::Spawn { program, args } => {
                if !names_a_file(program) {
                    bail!("refusing to start {} from a PATH search", program.display());
                }
                // The setup must not inherit the "this is the copy without a window" mark of a
                // `phoecord launch` that started it: what it starts has to decide for itself
                // (`phoecord-cli`'s `detach`).
                let mut setup = Command::new(program);
                add_args(&mut setup, args);
                #[cfg(windows)]
                if let Some(lock) = lock.take() {
                    setup.stdin(lock.into_stdin());
                }
                scrub_env(&mut setup)
                    .env_remove("PHOECORD_DETACHED")
                    .spawn()
                    .with_context(|| format!("starting {}", program.display()))?;
                // The setup runs on from the private copy; the next start sweeps it.
                staged.keep = true;
                exit = true;
            }
            Action::Run { program, args } => {
                if !names_a_file(program) {
                    bail!("refusing to run {} from a PATH search", program.display());
                }
                let mut cmd = Command::new(program);
                cmd.args(args);
                let st = scrub_env(&mut cmd)
                    .status()
                    .with_context(|| format!("starting {}", program.display()))?;
                if !st.success() {
                    bail!("{} {} failed: {st}", program.display(), args.join(" "));
                }
            }
            Action::ReplaceApp { dmg, app } => replace_app(dmg, app)?,
            Action::ReplaceFile { new, file } => replace_file(new, file, Some(&staged.sha256))?,
            Action::Relaunch { program } => {
                if !names_a_file(program) {
                    bail!("refusing to start {} from a PATH search", program.display());
                }
                lock = None;
                let mut cmd = Command::new(program);
                scrub_env(&mut cmd)
                    .spawn()
                    .with_context(|| format!("starting {}", program.display()))?;
                exit = true;
            }
        }
    }
    drop(lock);
    Ok(exit)
}

/// Starts the downloaded setup at `setup` for [`crate::warm`] (`/S /WARMCLIENT`: it
/// unpacks its `phoecord.exe`, searches the client ahead of its first start and
/// installs nothing), from a private copy exactly as [`execute`] applies one:
/// [`stage_payload`] decides the record, the signed list and the hash again and
/// copies the setup into a random-named folder of its own, so a file swapped into
/// `<data>/updates/` after [`Updater::ready`] hashed it is never the file that
/// runs. The copy is kept for the setup that runs from it; the next start's sweep
/// ([`Updater::sweep`]) takes what is left. Not waited for, at idle priority, with
/// nothing of this process's window state or preload environment handed on.
pub(crate) fn spawn_warm_setup(setup: &Path) -> Result<()> {
    let actions = [Action::Spawn {
        program: setup.to_path_buf(),
        args: vec![NSIS_SILENT.to_string(), NSIS_WARM.to_string()],
    }];
    let (actions, mut staged) = stage_payload(&actions, UPDATE_KEY)?;
    let Some(Action::Spawn { program, args }) = actions.into_iter().next() else {
        bail!("the staged warm setup is not a setup to start");
    };
    if !names_a_file(&program) {
        bail!("refusing to start {} from a PATH search", program.display());
    }
    let mut cmd = Command::new(&program);
    add_args(&mut cmd, &args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// What it starts gets the same priority.
        const IDLE_PRIORITY_CLASS: u32 = 0x40;
        cmd.creation_flags(IDLE_PRIORITY_CLASS);
    }
    scrub_env(&mut cmd)
        .env_remove("PHOECORD_DETACHED")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .with_context(|| format!("starting {}", program.display()))?;
    // The setup runs on from the private copy; the next start sweeps it.
    staged.keep = true;
    Ok(())
}

/// Copy `new` beside `file` as an executable and rename it over `file`: a running AppImage keeps
/// its old file, and a copy cut short leaves `file` as it was. The staging name beside
/// `file` is random and created exclusively (the old fixed `.new` could be a link
/// planted at another file, written through and then renamed over the AppImage), and
/// the copy is hashed against `expected` before it takes `file`'s place.
fn replace_file(new: &Path, file: &Path, expected: Option<&str>) -> Result<()> {
    let name = file.file_name().context("the file has no name")?;
    let beside = file.with_file_name(format!(
        ".{}.new-{}",
        name.to_string_lossy(),
        random_token()
    ));
    let copied = (|| -> Result<()> {
        let mut from =
            std::fs::File::open(new).with_context(|| format!("reading {}", new.display()))?;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut to = opts
            .open(&beside)
            .with_context(|| format!("writing {}", beside.display()))?;
        std::io::copy(&mut from, &mut to)
            .with_context(|| format!("writing {}", beside.display()))?;
        to.sync_all()
            .with_context(|| format!("writing {}", beside.display()))?;
        drop(to);
        if let Some(expected) = expected
            && hash_file(&beside).is_none_or(|hash| hash != expected)
        {
            bail!("the copied update does not match its signed hash");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&beside, std::fs::Permissions::from_mode(0o755))?;
        }
        crate::discord_build::rename_held(&beside, file)
            .with_context(|| format!("putting the new {} in place", file.display()))
    })();
    if copied.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    copied
}

/// macOS: mount `dmg` read-only, copy its `.app` next to `app`, swap the two, unmount.
/// The tools are the system's own by absolute path, and every staging name is random:
/// a predictable mount point or `.new` bundle could be planted beforehand (a link to
/// somewhere else) and then mounted over, copied through or deleted.
fn replace_app(dmg: &Path, app: &Path) -> Result<()> {
    let parent = app.parent().context("the app has no parent folder")?;
    let name = app.file_name().context("the app has no name")?;
    let token = random_token();
    let mount = std::env::temp_dir().join(format!("phoecord-update-{token}"));
    let new = parent.join(format!("{}.new-{token}", name.to_string_lossy()));
    let old = parent.join(format!("{}.old-{token}", name.to_string_lossy()));
    for staging in [&mount, &new, &old] {
        if std::fs::symlink_metadata(staging).is_ok() {
            bail!("{} is already there; refusing to use it", staging.display());
        }
    }
    let ok = |c: &mut Command| -> Result<()> {
        let st = scrub_env(c).status().context("running a macOS tool")?;
        if !st.success() {
            bail!("{c:?} failed: {st}");
        }
        Ok(())
    };
    let cleanup = |mount: &Path, new: &Path| {
        let _ = std::fs::remove_dir_all(new);
        let _ = std::fs::remove_dir(mount);
    };
    #[allow(unused_mut)] // mutated only on Unix, for the mode
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder
        .create(&mount)
        .with_context(|| format!("creating {}", mount.display()))?;
    if let Err(e) = ok(Command::new("/usr/bin/hdiutil")
        .args([
            "attach",
            "-nobrowse",
            "-readonly",
            "-noautoopen",
            "-mountpoint",
        ])
        .arg(&mount)
        .arg(dmg))
    {
        cleanup(&mount, &new);
        return Err(e);
    }
    // The bundle in the image must be a real folder, and the installed app
    // must not be a link: swapping a link would move it aside and delete
    // what it points at as the "old" copy.
    if std::fs::symlink_metadata(app).is_ok_and(|m| m.file_type().is_symlink()) {
        cleanup(&mount, &new);
        bail!(
            "{} is a symbolic link, not the installed app",
            app.display()
        );
    }
    if !std::fs::symlink_metadata(mount.join(name))
        .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
    {
        let _ = ok(Command::new("/usr/bin/hdiutil")
            .args(["detach", "-force", "-quiet"])
            .arg(&mount));
        cleanup(&mount, &new);
        bail!(
            "the update image holds no {} bundle",
            name.to_string_lossy()
        );
    }
    let copied = ok(Command::new("/usr/bin/ditto")
        .arg(mount.join(name))
        .arg(&new));
    // Detached whatever the copy did, and a detach that fails is retried once: a
    // mount left behind keeps the disk image busy and the folder undeletable.
    let detached = ok(Command::new("/usr/bin/hdiutil")
        .args(["detach", "-quiet"])
        .arg(&mount))
    .or_else(|_| {
        ok(Command::new("/usr/bin/hdiutil")
            .args(["detach", "-force", "-quiet"])
            .arg(&mount))
    });
    if let Err(e) = copied.and(detached) {
        cleanup(&mount, &new);
        return Err(e);
    }
    let _ = std::fs::remove_dir(&mount);
    if let Err(e) = std::fs::rename(app, &old) {
        let _ = std::fs::remove_dir_all(&new);
        return Err(e).with_context(|| format!("moving {} aside", app.display()));
    }
    if let Err(e) = std::fs::rename(&new, app) {
        let _ = std::fs::rename(&old, app);
        let _ = std::fs::remove_dir_all(&new);
        return Err(e).with_context(|| format!("putting the new {} in place", app.display()));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

/// Is automatic updating on? `[update] auto` in `config.toml`, default on (ruling Q5).
pub fn auto_enabled(extra: &toml::Table) -> bool {
    extra
        .get("update")
        .and_then(|u| u.get("auto"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(true)
}

/// Set `[update] auto` in the config's extra keys.
pub fn set_auto(extra: &mut toml::Table, on: bool) {
    // A hand-edited `update = "yes"` is replaced by the table, not silently
    // left while the setting appears to have been saved.
    let t = extra
        .entry("update")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if t.as_table().is_none() {
        *t = toml::Value::Table(toml::Table::new());
    }
    if let Some(t) = t.as_table_mut() {
        t.insert("auto".into(), on.into());
    }
}

/// Unix seconds now.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// How often a running `phoecord run` looks again (owner, 2026-12-12: every hour, like
/// [`CHECK_EVERY`]): a found download is installed if no Discord runs.
pub const RECHECK_EVERY: u64 = CHECK_EVERY;

/// Whether `phoecord launch` looks for a release before it starts the client (owner,
/// 2026-12-12): automatic updates on, no download waiting to be installed (that is done by
/// [`apply_at_launch`] without a lookup; one that failed [`MAX_ATTEMPTS`] times is not waiting,
/// and a newer release may be out), and the last check at least [`CHECK_EVERY`] ago or
/// never. `now` and `State::last_check` are Unix seconds.
pub fn launch_check_due(auto: bool, state: &State, now: u64) -> bool {
    auto && state.pending.as_ref().is_none_or(|p| {
        // A record no download wrote is not a download waiting: looking again is
        // what replaces it with a verified one.
        p.attempts >= MAX_ATTEMPTS || !pending_is_canonical(p)
    }) && state.last_check.is_none_or(|t| check_is_old(t, now))
}

/// Whether the check at `last` is [`CHECK_EVERY`] away from `now`, in either direction: a check
/// far in the future was made while the clock was wrong, and would stop every later one until
/// the clock gets there.
fn check_is_old(last: u64, now: u64) -> bool {
    now.abs_diff(last) >= CHECK_EVERY
}

/// The file in `<data>/updates/` with the arguments of the launch that handed over to the setup.
pub const RELAUNCH_FILE: &str = "relaunch.json";
/// A [`RELAUNCH_FILE`] older than this is not followed: that click is long forgotten.
pub const RELAUNCH_MAX_AGE: u64 = 15 * 60;

/// What [`save_relaunch`] keeps: the arguments of `phoecord launch` (after the program) and the
/// environment that picked its client.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relaunch {
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    /// Unix seconds when it was written.
    pub at: u64,
}

/// A value with nothing in it a command line or environment should not carry.
fn plain_value(v: &str, max: usize) -> bool {
    !v.is_empty() && v.len() <= max && !v.bytes().any(|b| b <= 0x1f || b == 0x7f)
}

/// `--build` / `PHOECORD_BUILD`: `latest`, `installed`, or a version kept beside the
/// install, never a path.
fn build_value_ok(v: &str) -> bool {
    v == "latest"
        || v == "installed"
        || (plain_value(v, 64)
            && v.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
            && !v.contains(".."))
}

/// A folder or file a launch option names: a plain path, not another option in
/// disguise.
fn path_value_ok(v: &str) -> bool {
    plain_value(v, 4096) && !v.starts_with('-')
}

/// Whether a relaunch record is one a launch could have kept, checked before the new
/// build starts anything from it. `relaunch.json` is a plain file in the data folder,
/// and what it names is started with the user's rights after an update: the first
/// argument must be `launch` itself (not another command with `launch` somewhere in
/// it), every option must be one `phoecord launch` really takes, with a value of the
/// shape that option takes, and the environment may carry only the two variables
/// that pick the client and its build. `LD_PRELOAD`, `DYLD_*`,
/// `PHOECORD_UPDATE_URL` and everything else an edited file might smuggle in is
/// refused, as is a record dated in the future (a wrong clock would keep it fresh)
/// or older than [`RELAUNCH_MAX_AGE`].
/// Records a single-use option, `false` when it was already there.
fn mark(seen: &mut Vec<String>, name: &str) -> bool {
    if seen.iter().any(|s| s == name) {
        false
    } else {
        seen.push(name.to_string());
        true
    }
}

pub fn relaunch_is_valid(r: &Relaunch, now: u64) -> bool {
    if r.at > now || now - r.at > RELAUNCH_MAX_AGE {
        return false;
    }
    if r.args.is_empty() || r.args.len() > 64 || r.args[0] != "launch" {
        return false;
    }
    if !r.args.iter().all(|a| plain_value(a, 4096)) {
        return false;
    }
    let mut seen: Vec<String> = Vec::new();
    let mut injects = 0;
    let mut i = 1;
    while i < r.args.len() {
        let arg = &r.args[i];
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v)),
            _ => (arg.as_str(), None),
        };
        // One value, from `=value` or the next argument; never another option.
        let value = |i: &mut usize| -> Option<&str> {
            if let Some(v) = inline {
                return Some(v);
            }
            *i += 1;
            r.args.get(*i).map(String::as_str)
        };
        let ok = match name {
            "--gate-only" | "--full" | "--dry-run" | "--minimized" => {
                inline.is_none() && mark(&mut seen, name)
            }
            "--channel" => mark(&mut seen, name) && value(&mut i) == Some("phoenix"),
            "--release" => {
                mark(&mut seen, name) && matches!(value(&mut i), Some("stable" | "canary"))
            }
            "--build" => mark(&mut seen, name) && value(&mut i).is_some_and(build_value_ok),
            "--lang" => {
                mark(&mut seen, name)
                    && value(&mut i).is_some_and(|v| {
                        plain_value(v, 35)
                            && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    })
            }
            "--profile" => {
                mark(&mut seen, name)
                    && value(&mut i).is_some_and(|v| {
                        plain_value(v, 128)
                            && !v.contains(['/', '\\'])
                            && v != "."
                            && v != ".."
                            && !v.starts_with(['-', '.'])
                    })
            }
            "--client" => mark(&mut seen, name) && value(&mut i).is_some_and(path_value_ok),
            "--also-inject" => {
                injects += 1;
                injects <= 16
                    && value(&mut i).is_some_and(|v| {
                        path_value_ok(v)
                            && Path::new(v).extension().is_some_and(|e| {
                                e.eq_ignore_ascii_case("dll")
                                    || e.eq_ignore_ascii_case("dylib")
                                    || e.eq_ignore_ascii_case("so")
                            })
                    })
            }
            // `--after-exit` included: it was waited for before the update, and a
            // kept one would wait on a process number that may be another program's.
            _ => false,
        };
        if !ok {
            return false;
        }
        i += 1;
    }
    let has = |name: &str| seen.iter().any(|s| s == name);
    if (has("--gate-only") && has("--full")) || (has("--profile") && has("--client")) {
        return false;
    }
    if r.env.len() > 2 {
        return false;
    }
    let mut env_seen: Vec<&str> = Vec::new();
    r.env.iter().all(|(name, value)| {
        if env_seen.contains(&name.as_str()) {
            return false;
        }
        env_seen.push(name);
        match name.as_str() {
            "PHOECORD_BUILD" => build_value_ok(value),
            "PHOECORD_CLIENT" => path_value_ok(value),
            _ => false,
        }
    })
}

/// Keep how to start the client again after the setup ([`NSIS_RUN_CLIENT`]). A launch
/// whose arguments or environment [`relaunch_is_valid`] would refuse is not kept, and
/// the update is not taken up at that launch either: the client starts with this
/// build instead of handing over to a setup that could not start it again.
pub fn save_relaunch(data_dir: &Path, r: &Relaunch) -> Result<()> {
    let dir = data_dir.join(DIR);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut r = r.clone();
    // `--after-exit <pid>` was already waited for before the update was taken up;
    // keeping it would wait on that number again after the setup, by when it may
    // belong to a different process entirely.
    let mut args = Vec::with_capacity(r.args.len());
    let mut it = r.args.into_iter();
    while let Some(a) = it.next() {
        if a == "--after-exit" {
            it.next();
        } else if !a.starts_with("--after-exit=") {
            args.push(a);
        }
    }
    r.args = args;
    // What picked the client and its build comes back with the launch: the caller
    // passes the folder, and the build (`PHOECORD_BUILD`, a restart's choice) is
    // taken from this process when the caller did not name it.
    for key in ["PHOECORD_BUILD", "PHOECORD_CLIENT"] {
        if !r.env.iter().any(|(n, _)| n == key)
            && let Ok(v) = std::env::var(key)
        {
            r.env.push((key.to_string(), v));
        }
    }
    if !relaunch_is_valid(&r, r.at) {
        bail!("this launch's arguments cannot be kept for after the update");
    }
    write_random_atomic(&dir, RELAUNCH_FILE, &serde_json::to_vec_pretty(&r)?)
}

/// The launch to start again, read once: `None` when there is none, it cannot be
/// read, it is not one [`relaunch_is_valid`] accepts, or it is older than
/// [`RELAUNCH_MAX_AGE`] at `now`. The file is claimed by renaming it to a random
/// name first, so two `resume-launch` starts cannot both read and follow it.
pub fn take_relaunch(data_dir: &Path, now: u64) -> Option<Relaunch> {
    let dir = data_dir.join(DIR);
    let claimed = dir.join(format!(".relaunch-{}", random_token()));
    if std::fs::symlink_metadata(&claimed).is_ok()
        || std::fs::rename(dir.join(RELAUNCH_FILE), &claimed).is_err()
    {
        return None;
    }
    let bytes = read_limited(&claimed, 64 << 10);
    let _ = std::fs::remove_file(&claimed);
    let r: Relaunch = serde_json::from_slice(&bytes?).ok()?;
    relaunch_is_valid(&r, now).then_some(r)
}

/// Why `phoecord launch` does not install the downloaded update before it starts the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchSkip {
    /// `[update] auto = false`.
    AutoOff,
    /// No verified download waits ([`Updater::ready`] said none).
    NothingReady,
    /// A Discord client already runs: the setup would replace files under it, and the click
    /// only brings that client forward.
    ClientRunning,
}

/// Whether `phoecord launch` installs the update before it starts the client (owner,
/// 2026-12-11): only with automatic updates on, a verified download, and no Discord running.
pub fn apply_at_launch(auto: bool, ready: bool, client_running: bool) -> Result<(), LaunchSkip> {
    if !auto {
        Err(LaunchSkip::AutoOff)
    } else if !ready {
        Err(LaunchSkip::NothingReady)
    } else if client_running {
        Err(LaunchSkip::ClientRunning)
    } else {
        Ok(())
    }
}

/// Whether the window installs a waiting update as it starts: not under a running Discord. Then
/// it waits for the next start. `by_hand`: the user pressed "Update to X".
pub fn apply_at_start(by_hand: bool, client_running: impl FnOnce() -> bool) -> bool {
    by_hand || !client_running()
}

/// Whether the process names in `listing` include a Discord client: one name per line, as
/// `tasklist /FO CSV /NH` (first field, quoted) or `ps -A -o comm=` (a path or a name) prints it.
pub fn discord_in(listing: &str) -> bool {
    listing.lines().any(|line| {
        let first = match line.trim().strip_prefix('"') {
            Some(rest) => rest.split('"').next().unwrap_or_default(),
            None => line.trim(),
        };
        let name = first.rsplit(['/', '\\']).next().unwrap_or_default();
        let name = name.to_ascii_lowercase();
        // macOS names the others with a space: `Discord Canary`.
        let name = name.strip_suffix(".exe").unwrap_or(&name).replace(' ', "");
        matches!(
            name.as_str(),
            "discord" | "discordptb" | "discordcanary" | "discorddevelopment"
        )
    })
}

/// `tasklist.exe` in the Windows folder, by absolute path: a `tasklist` found through
/// `PATH` (the current folder first, on Windows) could answer whatever keeps an
/// update from applying, or the opposite.
fn tasklist_path() -> PathBuf {
    // The system folder from the operating system itself, never from an
    // environment variable a parent process could point at a planted
    // `tasklist.exe`.
    #[cfg(windows)]
    {
        crate::system::windows_system32()
            .map(|dir| dir.join("tasklist.exe"))
            .unwrap_or_else(|_| PathBuf::from(r"C:\Windows\System32\tasklist.exe"))
    }
    #[cfg(not(windows))]
    PathBuf::from(r"C:\Windows\System32\tasklist.exe")
}

/// Whether a Discord client runs on this computer now. A listing that fails says yes: when in
/// doubt, nothing is installed under a client.
pub fn discord_running() -> bool {
    let mut cmd = if cfg!(windows) {
        let mut cmd = crate::process::command(tasklist_path());
        cmd.args(["/FO", "CSV", "/NH"]);
        cmd
    } else {
        let mut cmd = crate::process::command(system_tool(
            &["/bin/ps", "/usr/bin/ps", "/run/current-system/sw/bin/ps"],
            "/bin/ps",
        ));
        cmd.args(["-A", "-o", "comm="]);
        cmd
    };
    match scrub_env(&mut cmd).output() {
        Ok(o) if o.status.success() => discord_in(&String::from_utf8_lossy(&o.stdout)),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    /// One local server: `parts` of `body` with `pause` between them, then `tail` of silence.
    /// A request with `Range: bytes=N-` gets the rest as a 206. Returns the URL.
    fn serve(
        body: Vec<u8>,
        parts: usize,
        pause: std::time::Duration,
        tail: std::time::Duration,
        first_only: bool,
    ) -> String {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a.zip", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut n = 0;
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                n += 1;
                let mut head = Vec::new();
                let mut buf = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    let Ok(k) = stream.read(&mut buf) else { break };
                    if k == 0 {
                        break;
                    }
                    head.extend_from_slice(&buf[..k]);
                }
                let head = String::from_utf8_lossy(&head).to_lowercase();
                let from = head
                    .split("range: bytes=")
                    .nth(1)
                    .and_then(|r| r.split('-').next())
                    .and_then(|r| r.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                let rest = &body[from..];
                let status = if from > 0 {
                    "206 Partial Content"
                } else {
                    "200 OK"
                };
                // A real 206 names where it starts in `Content-Range`.
                let range = if from > 0 {
                    format!(
                        "Content-Range: bytes {}-{}/{}\r\n",
                        from,
                        body.len() - 1,
                        body.len()
                    )
                } else {
                    String::new()
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{range}Connection: close\r\n\r\n",
                    rest.len()
                );
                // The first request of a flaky server stops half way and hangs.
                let cut = if first_only && n == 1 {
                    rest.len() / 2
                } else {
                    rest.len()
                };
                for piece in rest[..cut].chunks(rest.len().div_ceil(parts).max(1)) {
                    std::thread::sleep(pause);
                    if stream.write_all(piece).is_err() {
                        break;
                    }
                }
                std::thread::sleep(tail);
            }
        });
        url
    }

    #[test]
    fn a_slow_download_that_keeps_moving_is_never_cut_by_the_clock() {
        let body: Vec<u8> = (0..600_000u32).map(|i| (i % 251) as u8).collect();
        // Eight pauses of 200 ms outlast the 1 s a whole-request limit would have given.
        let url = serve(
            body.clone(),
            8,
            std::time::Duration::from_millis(200),
            std::time::Duration::ZERO,
            false,
        );
        let got = http_download_with(
            &url,
            1 << 20,
            std::time::Duration::from_millis(900),
            std::time::Duration::ZERO,
            true,
        )
        .unwrap();
        assert_eq!(got, body);
    }

    #[test]
    fn a_download_that_hangs_half_way_continues_from_there() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let url = serve(
            body.clone(),
            4,
            std::time::Duration::ZERO,
            std::time::Duration::from_secs(3),
            true,
        );
        let got = http_download_with(
            &url,
            1 << 20,
            std::time::Duration::from_millis(400),
            std::time::Duration::ZERO,
            true,
        )
        .unwrap();
        assert_eq!(got, body);
    }

    #[test]
    fn a_dead_server_says_stalled_not_timeout_global() {
        let url = serve(
            vec![1; 1000],
            1,
            std::time::Duration::from_secs(5),
            std::time::Duration::ZERO,
            false,
        );
        let e = http_download_with(
            &url,
            1 << 20,
            std::time::Duration::from_millis(300),
            std::time::Duration::ZERO,
            true,
        )
        .unwrap_err();
        let text = format!("{e:#}");
        assert!(text.contains("stalled: no data for"), "{text}");
        assert!(!text.contains("global"), "{text}");
    }

    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[test]
    fn tls_is_verified_against_the_os_trust_store_not_bundled_roots() {
        // Bundled Mozilla roots know nothing of a locally trusted interceptor, which
        // made every fetch fail with `UnknownIssuer` on such a machine.
        assert!(matches!(
            tls_config().root_certs(),
            ureq::tls::RootCerts::PlatformVerifier
        ));
        let agent = small_agent(
            "https://api.github.com/repos/Ebbline1013/phoecord/releases",
            std::time::Duration::from_secs(5),
        )
        .unwrap();
        assert!(agent.config().proxy().is_none());
        assert!(matches!(
            agent.config().tls_config().root_certs(),
            ureq::tls::RootCerts::PlatformVerifier
        ));
    }

    #[test]
    fn an_untrusted_issuer_is_explained_not_just_named() {
        let e = ureq::Error::Io(std::io::Error::other(
            "invalid peer certificate: UnknownIssuer",
        ));
        let text = describe(&e);
        assert!(text.contains("UnknownIssuer"), "{text}");
        assert!(text.contains("not trusted by this computer"), "{text}");
        assert!(text.contains("old PhoeCord proxy"), "{text}");
    }

    /// Answers from a map of URL → body; records every URL asked for.
    #[derive(Default)]
    struct FakeFetch {
        bodies: HashMap<String, Vec<u8>>,
        asked: RefCell<Vec<String>>,
    }

    impl Fetch for FakeFetch {
        fn get(&self, url: &str, _limit: u64) -> Result<Vec<u8>> {
            self.asked.borrow_mut().push(url.to_string());
            self.bodies
                .get(url)
                .cloned()
                .ok_or_else(|| anyhow!("no route to {url}"))
        }
    }

    const LIST: &str = "https://api.test/releases";

    fn release(tag: &str, draft: bool, pre: bool, assets: &[&str]) -> serde_json::Value {
        serde_json::json!({
            "tag_name": tag,
            "draft": draft,
            "prerelease": pre,
            "html_url": format!("https://example.test/releases/{tag}"),
            "assets": assets.iter().map(|a| serde_json::json!({
                "name": a,
                "browser_download_url": format!("https://dl.test/{tag}/{a}"),
            })).collect::<Vec<_>>(),
        })
    }

    /// A minisign key made the way `minisign -G` makes one, from a fixed seed.
    struct TestKey {
        sk: ed25519_dalek::SigningKey,
        id: [u8; 8],
    }

    impl TestKey {
        fn new(seed: u8) -> TestKey {
            TestKey {
                sk: ed25519_dalek::SigningKey::from_bytes(&[seed; 32]),
                id: [seed; 8],
            }
        }

        fn b64(bytes: &[u8]) -> String {
            use base64::Engine as _;
            base64::engine::general_purpose::STANDARD.encode(bytes)
        }

        /// `minisign.pub`.
        fn public(&self) -> String {
            let mut bin = b"Ed".to_vec();
            bin.extend_from_slice(&self.id);
            bin.extend_from_slice(self.sk.verifying_key().as_bytes());
            format!(
                "untrusted comment: minisign public key\n{}\n",
                Self::b64(&bin)
            )
        }

        /// `minisign -S -m <file> -t <comment>`: a prehashed signature (BLAKE2b-512 of the file).
        fn sign(&self, data: &[u8], comment: &str) -> Vec<u8> {
            use blake2::Digest as _;
            use ed25519_dalek::Signer as _;
            let hash = blake2::Blake2b512::digest(data);
            let sig = self.sk.sign(&hash).to_bytes();
            let mut bin = b"ED".to_vec();
            bin.extend_from_slice(&self.id);
            bin.extend_from_slice(&sig);
            let mut global = sig.to_vec();
            global.extend_from_slice(comment.as_bytes());
            let global = self.sk.sign(&global).to_bytes();
            format!(
                "untrusted comment: signature from minisign secret key\n{}\ntrusted comment: {comment}\n{}\n",
                Self::b64(&bin),
                Self::b64(&global)
            )
            .into_bytes()
        }
    }

    /// The key the fake releases are signed with.
    fn owner() -> TestKey {
        TestKey::new(7)
    }

    /// Puts `text` as release 0.6.0's SHA256SUMS, signed by `owner()` for 0.6.0.
    fn put_sums(f: &mut FakeFetch, text: &str) {
        let sig = owner().sign(text.as_bytes(), "phoecord 0.6.0");
        f.bodies
            .insert(format!("https://dl.test/v0.6.0/{SUMS}"), text.into());
        f.bodies
            .insert(format!("https://dl.test/v0.6.0/{SUMS_SIG}"), sig);
    }

    /// A fake GitHub with release 0.6.0 carrying the Windows setup, SHA256SUMS and its signature.
    fn github(setup: &[u8], listed: Option<&[u8]>) -> FakeFetch {
        let name = "PhoeCord_0.6.0_x64-setup.exe";
        let list = serde_json::json!([
            release("v0.7.0-rc.1", false, true, &[name]),
            release("v0.6.0", false, false, &[name, SUMS, SUMS_SIG]),
            release("v0.5.0", false, false, &[]),
        ]);
        let mut f = FakeFetch::default();
        f.bodies.insert(LIST.into(), list.to_string().into_bytes());
        f.bodies
            .insert(format!("https://dl.test/v0.6.0/{name}"), setup.to_vec());
        let sums = format!(
            "{}  {name}\n{}  PhoeCord_0.6.0_amd64.deb\n",
            sha256_hex(listed.unwrap_or(setup)),
            "0".repeat(64)
        );
        put_sums(&mut f, &sums);
        f
    }

    fn updater<'a>(dir: &Path, kind: Kind, fetch: &'a FakeFetch) -> Updater<'a> {
        Updater {
            dir: dir.join(DIR),
            current: Version::new(0, 5, 0),
            kind,
            arch: "x86_64".into(),
            url: LIST.into(),
            site: None,
            mirror: None,
            key: owner().public(),
            fetch,
            portable: false,
        }
    }

    fn refused(e: anyhow::Error) -> Refused {
        e.downcast::<Refused>().expect("a refusal")
    }

    #[test]
    fn only_a_release_signed_with_the_compiled_key_is_downloaded() {
        let t = tempfile::tempdir().unwrap();
        let setup_url = "https://dl.test/v0.6.0/PhoeCord_0.6.0_x64-setup.exe";

        // No signature file in the release.
        let mut f = github(b"setup", None);
        let name = "PhoeCord_0.6.0_x64-setup.exe";
        let list = serde_json::json!([release("v0.6.0", false, false, &[name, SUMS])]);
        f.bodies.insert(LIST.into(), list.to_string().into_bytes());
        let e = updater(t.path(), Kind::Nsis, &f)
            .check(1, true)
            .unwrap_err();
        assert_eq!(refused(e), Refused::NoSignature);

        // Signed with another key (a stolen GitHub account with its own key).
        let mut f = github(b"setup", None);
        let sums = f.bodies[&format!("https://dl.test/v0.6.0/{SUMS}")].clone();
        f.bodies.insert(
            format!("https://dl.test/v0.6.0/{SUMS_SIG}"),
            TestKey::new(9).sign(&sums, "phoecord 0.6.0"),
        );
        let e = updater(t.path(), Kind::Nsis, &f)
            .check(1, true)
            .unwrap_err();
        assert_eq!(refused(e), Refused::BadSignature);
        assert!(!f.asked.borrow().iter().any(|u| u == setup_url));

        // SHA256SUMS changed after signing (an installer swapped together with its line).
        let mut f = github(b"evil", None);
        let good = format!("{}  {name}\n", sha256_hex(b"setup"));
        let sig = owner().sign(good.as_bytes(), "phoecord 0.6.0");
        f.bodies
            .insert(format!("https://dl.test/v0.6.0/{SUMS_SIG}"), sig);
        let e = updater(t.path(), Kind::Nsis, &f)
            .check(1, true)
            .unwrap_err();
        assert_eq!(refused(e), Refused::BadSignature);

        // A valid signature of another release's list.
        let mut f = github(b"setup", None);
        let sums = f.bodies[&format!("https://dl.test/v0.6.0/{SUMS}")].clone();
        f.bodies.insert(
            format!("https://dl.test/v0.6.0/{SUMS_SIG}"),
            owner().sign(&sums, "phoecord 0.5.0"),
        );
        let e = updater(t.path(), Kind::Nsis, &f)
            .check(1, true)
            .unwrap_err();
        assert_eq!(refused(e), Refused::WrongRelease("phoecord 0.5.0".into()));

        // Garbage in place of the signature.
        let mut f = github(b"setup", None);
        f.bodies.insert(
            format!("https://dl.test/v0.6.0/{SUMS_SIG}"),
            b"not a signature".to_vec(),
        );
        let e = updater(t.path(), Kind::Nsis, &f)
            .check(1, true)
            .unwrap_err();
        assert_eq!(refused(e), Refused::BadSignature);

        // A build without a key refuses every update.
        let f = github(b"setup", None);
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.key = UPDATE_KEY.lines().next().unwrap_or_default().to_string();
        let e = u.check(1, true).unwrap_err();
        assert_eq!(refused(e), Refused::NoKey);

        // Nothing was kept by any of them.
        assert!(updater(t.path(), Kind::Nsis, &f).state().pending.is_none());
        assert!(!t.path().join(DIR).join(name).exists());

        // The owner's signature for this release passes.
        let f = github(b"setup", None);
        assert!(matches!(
            updater(t.path(), Kind::Nsis, &f).check(1, true).unwrap(),
            Checked::Ready(_)
        ));
    }

    #[test]
    fn the_second_release_key_is_a_valid_minisign_key_and_not_the_first() {
        let second = minisign_verify::PublicKey::decode(UPDATE_KEY_2).unwrap();
        let first = minisign_verify::PublicKey::decode(UPDATE_KEY).unwrap();
        assert_ne!(
            UPDATE_KEY_2.lines().nth(1),
            UPDATE_KEY.lines().nth(1),
            "two different keys"
        );
        drop((first, second));
    }

    #[test]
    fn a_signature_made_by_the_minisign_tool_verifies() {
        // Made with minisign 0.12 and a throwaway key (`minisign -S -t "phoecord 0.6.0"`), so the
        // updater reads what scripts/sign-release.ps1 produces.
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/minisign/");
        let read = |n: &str| std::fs::read(format!("{dir}{n}")).unwrap();
        let key = minisign_verify::PublicKey::decode(&String::from_utf8(read("test.pub")).unwrap())
            .unwrap();
        let sums = read("SHA256SUMS");
        let sig = read("SHA256SUMS.minisig");
        verify_sums(&key, &sums, &sig, &Version::new(0, 6, 0)).unwrap();
        assert_eq!(
            verify_sums(&key, &sums, &sig, &Version::new(0, 6, 1)),
            Err(Refused::WrongRelease("phoecord 0.6.0".into()))
        );
        let mut changed = sums.clone();
        changed[0] = b'b';
        assert_eq!(
            verify_sums(&key, &changed, &sig, &Version::new(0, 6, 0)),
            Err(Refused::BadSignature)
        );
        // The release key does not accept the throwaway key's signature.
        let release = minisign_verify::PublicKey::decode(UPDATE_KEY).unwrap();
        assert_eq!(
            verify_sums(&release, &sums, &sig, &Version::new(0, 6, 0)),
            Err(Refused::BadSignature)
        );
    }

    #[test]
    fn the_compiled_key_file_is_a_key_or_a_comment_only() {
        // `release.yml` refuses to release with the comment-only file; until then it must parse
        // as "no key", not panic.
        let mut lines = UPDATE_KEY.lines().filter(|l| !l.trim().is_empty());
        assert!(lines.next().unwrap().starts_with("untrusted comment:"));
        if lines.next().is_some() {
            minisign_verify::PublicKey::decode(UPDATE_KEY)
                .expect("update-key.pub is a minisign key");
        }
    }

    const SITE: &str = "https://gh.test/o/r";

    /// GitHub's pages without its API: release 0.6.0 signed with `key` under `comment`.
    fn pages_only(key: &TestKey, comment: &str) -> FakeFetch {
        let name = "PhoeCord_0.6.0_x64-setup.exe";
        let sums = format!("{}  {name}\n", sha256_hex(b"setup"));
        let sig = key.sign(sums.as_bytes(), comment);
        let mut f = FakeFetch::default();
        f.bodies.insert(
            format!("{SITE}/releases/latest/download/{SUMS_SIG}"),
            sig.clone(),
        );
        let dl = format!("{SITE}/releases/download/v0.6.0");
        f.bodies.insert(format!("{dl}/{SUMS}"), sums.into_bytes());
        f.bodies.insert(format!("{dl}/{SUMS_SIG}"), sig);
        f.bodies.insert(format!("{dl}/{name}"), b"setup".to_vec());
        f
    }

    #[test]
    fn a_refused_release_list_falls_back_to_the_releases_page() {
        let t = tempfile::tempdir().unwrap();
        let f = pages_only(&owner(), "phoecord 0.6.0");
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.site = Some(SITE.into());
        match u.check(1, true).unwrap() {
            Checked::Ready(p) => {
                assert_eq!(p.version, "0.6.0");
                assert_eq!(p.file, "PhoeCord_0.6.0_x64-setup.exe");
                assert_eq!(p.page, format!("{SITE}/releases/tag/v0.6.0"));
            }
            other => panic!("expected a download, got {other:?}"),
        }
        assert_eq!(f.asked.borrow()[0], LIST, "the API is still asked first");
        assert!(u.state().error.is_none());
    }

    #[test]
    fn the_releases_page_is_checked_like_the_api() {
        let t = tempfile::tempdir().unwrap();
        // Signed with another key: refused before the setup is downloaded.
        let f = pages_only(&TestKey::new(9), "phoecord 0.6.0");
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.site = Some(SITE.into());
        assert_eq!(
            refused(u.check(1, true).unwrap_err()),
            Refused::BadSignature
        );
        assert!(!f.asked.borrow().iter().any(|a| a.ends_with(".exe")));

        // A prerelease is never taken from the page either.
        let f = pages_only(&owner(), "phoecord 0.7.0-rc.1");
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.site = Some(SITE.into());
        let e = format!("{:#}", u.check(1, true).unwrap_err());
        assert!(e.contains("no route to https://api.test/releases"), "{e}");
        assert!(e.contains("the releases page"), "{e}");

        // An older release on the page is no update.
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.site = Some(SITE.into());
        u.current = Version::new(0, 6, 0);
        let f = pages_only(&owner(), "phoecord 0.6.0");
        u.fetch = &f;
        assert!(matches!(u.check(1, true).unwrap(), Checked::UpToDate));

        // With no page to fall back on (a local mirror), the API's error is the answer.
        let f = FakeFetch::default();
        let e = updater(t.path(), Kind::Nsis, &f)
            .check(1, true)
            .unwrap_err();
        assert_eq!(format!("{e:#}"), "no route to https://api.test/releases");
    }

    /// Everything `f` answers under [`SITE`] is on PhoeCord's own site instead.
    fn on_the_mirror(f: FakeFetch) -> FakeFetch {
        FakeFetch {
            bodies: f
                .bodies
                .into_iter()
                .map(|(url, body)| (url.replace(SITE, MIRROR), body))
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_blocked_github_falls_back_to_the_site() {
        let t = tempfile::tempdir().unwrap();
        let f = on_the_mirror(pages_only(&owner(), "phoecord 0.6.0"));
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.site = Some(SITE.into());
        u.mirror = Some(MIRROR.into());
        match u.check(1, true).unwrap() {
            Checked::Ready(p) => {
                assert_eq!(p.version, "0.6.0");
                assert_eq!(p.page, "https://phoecord.dev/download");
            }
            other => panic!("expected a download, got {other:?}"),
        }
        let asked = f.asked.borrow().clone();
        assert!(asked[0] == LIST && asked[1].starts_with(SITE), "{asked:?}");
        assert!(u.state().error.is_none());

        // The list came through, the installer did not: the file comes from the site.
        let t = tempfile::tempdir().unwrap();
        let mut f = on_the_mirror(pages_only(&owner(), "phoecord 0.6.0"));
        let gh = github(b"setup", None);
        f.bodies.extend(
            gh.bodies
                .into_iter()
                .filter(|(url, _)| !url.ends_with(".exe")),
        );
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.mirror = Some(MIRROR.into());
        assert!(matches!(u.check(1, true).unwrap(), Checked::Ready(_)));

        // Neither answers: both are named.
        let f = FakeFetch::default();
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.dir = t.path().join("other");
        u.mirror = Some(MIRROR.into());
        let e = format!("{:#}", u.check(1, true).unwrap_err());
        assert!(e.contains(LIST) && e.contains(MIRROR), "{e}");
    }

    #[test]
    fn the_site_is_checked_like_github_and_never_overrules_it() {
        let t = tempfile::tempdir().unwrap();
        let f = on_the_mirror(pages_only(&TestKey::new(9), "phoecord 0.6.0"));
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.mirror = Some(MIRROR.into());
        assert_eq!(
            refused(u.check(1, true).unwrap_err()),
            Refused::BadSignature
        );
        assert!(!f.asked.borrow().iter().any(|a| a.ends_with(".exe")));

        // GitHub answered with a file that is not the signed one: refused, the site is not asked.
        let f = github(b"setup", Some(b"another"));
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.mirror = Some(MIRROR.into());
        assert!(matches!(
            refused(u.check(1, true).unwrap_err()),
            Refused::Mismatch(_)
        ));
        assert!(!f.asked.borrow().iter().any(|a| a.starts_with(MIRROR)));
    }

    #[test]
    fn drafts_prereleases_and_dash_tags_are_never_offered() {
        let list = serde_json::json!([
            release("v9.0.0", true, false, &[]),
            release("v8.0.0", false, true, &[]),
            release("v7.0.0-beta", false, false, &[]),
            release("not-a-version", false, false, &[]),
            release("v0.6.0", false, false, &[]),
        ]);
        let r = parse_releases(list.to_string().as_bytes()).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].version, Version::new(0, 6, 0));
        assert_eq!(
            newest_after(&r, &Version::new(0, 5, 0)).unwrap().tag,
            "v0.6.0"
        );
        assert!(newest_after(&r, &Version::new(0, 6, 0)).is_none());
    }

    #[test]
    fn the_install_kind_follows_where_the_binary_is() {
        let none = |_: &Path| false;
        let all = |_: &Path| true;
        let w = Path::new(r"C:\Users\u\AppData\Local\PhoeCord\phoecord.exe");
        assert_eq!(detect(Os::Windows, w, &all), Kind::Nsis);
        assert_eq!(detect(Os::Windows, w, &none), Kind::Portable);
        let m = Path::new("/Applications/PhoeCord.app/Contents/MacOS/phoecord");
        assert_eq!(
            detect(Os::MacOs, m, &none),
            Kind::MacApp {
                app: PathBuf::from("/Applications/PhoeCord.app")
            }
        );
        assert_eq!(
            detect(Os::MacOs, Path::new("/usr/local/bin/phoecord"), &none),
            Kind::Portable
        );
        let l = Path::new("/usr/bin/phoecord");
        let dpkg = |p: &Path| p == Path::new("/var/lib/dpkg/info/phoecord.list");
        assert_eq!(detect(Os::Linux, l, &dpkg), Kind::Deb);
        assert_eq!(detect(Os::Linux, l, &none), Kind::Rpm);
        assert_eq!(
            detect(Os::Linux, Path::new("/home/u/phoecord/phoecord"), &all),
            Kind::Portable
        );
    }

    #[test]
    fn asset_names_match_the_release_files() {
        let v = Version::new(1, 0, 0);
        let app = Kind::MacApp {
            app: PathBuf::from("/Applications/PhoeCord.app"),
        };
        assert_eq!(
            asset_name(&Kind::Nsis, &v, "x86_64").unwrap(),
            "PhoeCord_1.0.0_x64-setup.exe"
        );
        assert_eq!(
            asset_name(&app, &v, "aarch64").unwrap(),
            "PhoeCord_1.0.0_aarch64.dmg"
        );
        assert_eq!(
            asset_name(&app, &v, "x86_64").unwrap(),
            "PhoeCord_1.0.0_x64.dmg"
        );
        assert_eq!(
            asset_name(&Kind::Deb, &v, "x86_64").unwrap(),
            "PhoeCord_1.0.0_amd64.deb"
        );
        assert_eq!(
            asset_name(&Kind::Rpm, &v, "x86_64").unwrap(),
            "PhoeCord_1.0.0_x86_64.rpm"
        );
        assert_eq!(
            asset_name(&Kind::Deb, &v, "aarch64").unwrap(),
            "PhoeCord_1.0.0_arm64.deb"
        );
        assert_eq!(
            asset_name(&Kind::Rpm, &v, "aarch64").unwrap(),
            "PhoeCord_1.0.0_aarch64.rpm"
        );
        assert_eq!(asset_name(&Kind::Portable, &v, "x86_64"), None);
        let image = Kind::AppImage {
            file: "/home/a/PhoeCord.AppImage".into(),
        };
        assert_eq!(
            asset_name(&image, &v, "x86_64").unwrap(),
            "PhoeCord_1.0.0_x86_64.AppImage"
        );
        assert_eq!(
            asset_name(&image, &v, "aarch64").unwrap(),
            "PhoeCord_1.0.0_aarch64.AppImage"
        );
    }

    #[test]
    fn a_copy_unpacked_by_an_appimage_updates_that_file() {
        let exe = Path::new("/home/a/.local/share/phoecord/appimage/phoecord-installer");
        let marker = |p: &Path| {
            (p == exe.with_file_name(APPIMAGE_MARKER)).then(|| "/home/a/P.AppImage".to_string())
        };
        let file = PathBuf::from("/home/a/P.AppImage");
        assert_eq!(
            appimage(exe, &marker, &|p| p == file),
            Some(Kind::AppImage { file: file.clone() })
        );
        // Deleted or moved since: nothing to replace.
        assert_eq!(appimage(exe, &marker, &|_| false), None);
        assert_eq!(appimage(exe, &|_| None, &|_| true), None);

        let kind = Kind::AppImage { file: file.clone() };
        let new = Path::new("/d/PhoeCord_2.0.0_x86_64.AppImage");
        let steps = plan(&kind, new, Who::Window, exe).unwrap();
        assert_eq!(
            steps[..2],
            [
                Action::ReplaceFile {
                    new: new.into(),
                    file: file.clone()
                },
                Action::Run {
                    program: file,
                    args: vec![APPIMAGE_UNPACK.into()]
                },
            ]
        );
        assert_eq!(plan(&kind, new, Who::Launch, exe), None);
    }

    #[test]
    fn a_replaced_file_has_the_new_bytes() {
        let t = tempfile::tempdir().unwrap();
        let (new, file) = (t.path().join("new"), t.path().join("P.AppImage"));
        std::fs::write(&new, b"new").unwrap();
        std::fs::write(&file, b"old").unwrap();
        replace_file(&new, &file, Some(&sha256_hex(b"new"))).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert!(!t.path().join("P.AppImage.new").exists());
    }

    #[test]
    fn sums_are_read_in_both_sha256sum_styles() {
        let h = "A".repeat(64);
        let s = parse_sums(&format!(
            "{h}  one.exe\n{h} *two.dmg\nbroken line\nabc  short\n"
        ));
        assert_eq!(s.len(), 2);
        assert_eq!(s["one.exe"], "a".repeat(64));
        assert!(s.contains_key("two.dmg"));
    }

    #[test]
    fn a_verified_download_is_kept_and_offered_at_the_next_start() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"new setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        let Checked::Ready(p) = u.check(1_000, false).unwrap() else {
            panic!("expected a ready update")
        };
        assert_eq!(p.version, "0.6.0");
        let (again, path) = u.ready().unwrap().unwrap();
        assert_eq!(again, p);
        assert_eq!(std::fs::read(path).unwrap(), b"new setup");
        // The prerelease 0.7.0-rc.1 was never downloaded.
        assert!(f.asked.borrow().iter().all(|u| !u.contains("rc")));
    }

    #[test]
    fn settling_sweeps_old_installers_but_keeps_state_and_the_pending_one() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"new setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        u.check(1_000, false).unwrap();
        let dir = t.path().join(DIR);
        for old in [
            "PhoeCord_0.4.0_x64-setup.exe",
            "PhoeCord_0.4.1_x64-setup.exe.part",
            "PhoeCord_0.4.2_aarch64.dmg",
        ] {
            std::fs::write(dir.join(old), b"old").unwrap();
        }
        u.settle().unwrap();
        assert!(
            dir.join("PhoeCord_0.6.0_x64-setup.exe").exists(),
            "pending kept"
        );
        assert!(dir.join(STATE_FILE).exists());
        assert!(!dir.join("PhoeCord_0.4.0_x64-setup.exe").exists());
        assert!(!dir.join("PhoeCord_0.4.1_x64-setup.exe.part").exists());
        assert!(!dir.join("PhoeCord_0.4.2_aarch64.dmg").exists());
    }

    #[test]
    fn a_mismatch_is_refused_and_nothing_is_kept() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"tampered", Some(b"what was published"));
        let u = updater(t.path(), Kind::Nsis, &f);
        let e = u.check(1_000, false).unwrap_err();
        assert_eq!(
            e.downcast_ref::<Refused>(),
            Some(&Refused::Mismatch("PhoeCord_0.6.0_x64-setup.exe".into()))
        );
        assert!(u.ready().unwrap().is_none());
        assert!(
            !t.path()
                .join(DIR)
                .join("PhoeCord_0.6.0_x64-setup.exe")
                .exists()
        );
        assert!(u.state().error.unwrap().contains("does not match"));
    }

    #[test]
    fn a_release_without_the_asset_or_the_sums_is_refused() {
        let t = tempfile::tempdir().unwrap();
        // The .dmg is not in the release.
        let f = github(b"x", None);
        let mac = Kind::MacApp {
            app: PathBuf::from("/Applications/PhoeCord.app"),
        };
        let mut u = updater(t.path(), mac, &f);
        u.arch = "aarch64".into();
        let e = u.check(1, true).unwrap_err();
        assert!(matches!(
            e.downcast_ref::<Refused>(),
            Some(Refused::NoAsset(_))
        ));
        // The .deb is listed in SHA256SUMS but not attached.
        let e = updater(t.path(), Kind::Deb, &f).check(1, true).unwrap_err();
        assert!(matches!(
            e.downcast_ref::<Refused>(),
            Some(Refused::NoAsset(_))
        ));

        // No SHA256SUMS at all.
        let mut f = github(b"x", None);
        let list = serde_json::json!([release(
            "v0.6.0",
            false,
            false,
            &["PhoeCord_0.6.0_x64-setup.exe"]
        )]);
        f.bodies.insert(LIST.into(), list.to_string().into_bytes());
        let e = updater(t.path(), Kind::Nsis, &f)
            .check(1, true)
            .unwrap_err();
        assert_eq!(e.downcast_ref::<Refused>(), Some(&Refused::NoSums));

        // SHA256SUMS that does not list the file.
        let mut f = github(b"x", None);
        put_sums(&mut f, &format!("{}  other.exe\n", "0".repeat(64)));
        let e = updater(t.path(), Kind::Nsis, &f)
            .check(1, true)
            .unwrap_err();
        assert!(matches!(
            e.downcast_ref::<Refused>(),
            Some(Refused::NotListed(_))
        ));
    }

    #[test]
    fn an_intel_mac_is_told_that_intel_builds_stopped() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"x", None);
        let mac = Kind::MacApp {
            app: PathBuf::from("/Applications/PhoeCord.app"),
        };
        let mut u = updater(t.path(), mac, &f);
        u.arch = "x86_64".into();
        let e = u.check(1, true).unwrap_err();
        assert_eq!(e.downcast_ref::<Refused>(), Some(&Refused::NoIntelMac));
        let text = format!("{e:#}");
        assert!(text.contains("Intel") && text.contains("from source"));
        // Kept for the Settings line, and not asked again before the next hourly check.
        assert_eq!(u.state().error.as_deref(), Some(text.as_str()));
        assert!(matches!(u.check(2, false), Ok(Checked::NotDue)));
    }

    #[test]
    fn checks_run_once_an_hour_unless_forced() {
        let t = tempfile::tempdir().unwrap();
        let f = FakeFetch::default(); // every request fails
        let u = updater(t.path(), Kind::Nsis, &f);
        assert!(u.check(10_000, false).is_err());
        assert_eq!(
            u.check(10_000 + CHECK_EVERY - 1, false).unwrap(),
            Checked::NotDue
        );
        assert_eq!(f.asked.borrow().len(), 1);
        assert!(u.check(10_000 + CHECK_EVERY, false).is_err());
        assert!(u.check(10_000 + CHECK_EVERY, true).is_err());
        assert_eq!(f.asked.borrow().len(), 3);
    }

    fn state_at(last_check: Option<u64>, pending: bool) -> State {
        State {
            last_check,
            pending: pending.then(|| Pending {
                version: "1.0.0".into(),
                from: "0.9.0".into(),
                file: "PhoeCord_1.0.0_x64-setup.exe".into(),
                sha256: "0".repeat(64),
                page: "p".into(),
                attempts: 0,
            }),
            ..State::default()
        }
    }

    #[test]
    fn launch_looks_for_a_release_when_the_last_check_is_old() {
        let now = 1_000_000;
        // Never checked, or an hour ago: look.
        assert!(launch_check_due(true, &state_at(None, false), now));
        assert!(launch_check_due(
            true,
            &state_at(Some(now - CHECK_EVERY), false),
            now
        ));
        // The five hours of the owner's report.
        assert!(launch_check_due(
            true,
            &state_at(Some(now - 5 * 3600), false),
            now
        ));
        // Checked a moment ago: not again (also what keeps the GitHub API calls to one an hour).
        assert!(!launch_check_due(
            true,
            &state_at(Some(now - CHECK_EVERY + 1), false),
            now
        ));
        // A clock that went back is not "old".
        assert!(!launch_check_due(
            true,
            &state_at(Some(now + 100), false),
            now
        ));
        // One that was a year ahead at the last check does not stop updates for a year.
        let ahead = now + 365 * 86400;
        assert!(launch_check_due(true, &state_at(Some(ahead), false), now));
    }

    #[test]
    fn a_check_made_while_the_clock_was_ahead_does_not_stop_the_next_ones() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        let now = 1_000_000;
        u.save(&state_at(Some(now + 365 * 86400), false)).unwrap();
        assert!(matches!(u.check(now, false), Ok(Checked::Ready(_))));
        assert_eq!(u.state().last_check, Some(now));
    }

    #[test]
    fn launch_does_not_look_with_auto_off_or_a_download_waiting() {
        let now = 1_000_000;
        assert!(!launch_check_due(false, &state_at(None, false), now));
        assert!(!launch_check_due(
            false,
            &state_at(Some(now - 10 * 3600), false),
            now
        ));
        // A download waits: `apply_at_launch` installs it, no lookup first.
        assert!(!launch_check_due(
            true,
            &state_at(Some(now - 10 * 3600), true),
            now
        ));
        assert!(!launch_check_due(true, &state_at(None, true), now));
    }

    #[test]
    fn a_launch_looks_again_after_an_update_that_kept_failing() {
        let now = 1_000_000;
        let failed = |last_check, attempts| {
            let mut s = state_at(Some(last_check), true);
            s.pending.as_mut().unwrap().attempts = attempts;
            s
        };
        let old = now - CHECK_EVERY;
        assert!(launch_check_due(true, &failed(old, MAX_ATTEMPTS), now));
        assert!(!launch_check_due(true, &failed(old, MAX_ATTEMPTS - 1), now));
        assert!(!launch_check_due(true, &failed(old + 1, MAX_ATTEMPTS), now));
        assert!(!launch_check_due(false, &failed(old, MAX_ATTEMPTS), now));
    }

    #[test]
    fn a_version_that_kept_failing_is_not_downloaded_again_but_a_newer_one_is() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        u.check(1, false).unwrap();
        for _ in 0..MAX_ATTEMPTS {
            u.begin_apply().unwrap();
        }
        // Even with its file gone (an antivirus took it): only the list is asked for.
        let file = t.path().join(DIR).join("PhoeCord_0.6.0_x64-setup.exe");
        std::fs::remove_file(&file).unwrap();
        let before = f.asked.borrow().len();
        u.check(1 + CHECK_EVERY, false).unwrap();
        assert_eq!(f.asked.borrow().len(), before + 1);
        assert!(!file.exists());
        assert!(u.ready().unwrap().is_none(), "not offered again");
        assert!(u.state().error.unwrap().contains("phoecord upgrade"));
        // The failed one is an older version now: 0.6.0 is the newer one, with fresh tries.
        let mut s = u.state();
        s.pending.as_mut().unwrap().version = "0.5.1".into();
        u.save(&s).unwrap();
        u.check(1 + 2 * CHECK_EVERY, false).unwrap();
        let (p, _) = u.ready().unwrap().expect("the newer release installs");
        assert_eq!((p.version.as_str(), p.attempts), ("0.6.0", 0));
        assert_eq!(u.state().error, None);
        // `phoecord upgrade` downloads a failed one again when its file is gone.
        for _ in 0..MAX_ATTEMPTS {
            u.begin_apply().unwrap();
        }
        std::fs::remove_file(&file).unwrap();
        u.check(2 + 2 * CHECK_EVERY, true).unwrap();
        assert!(u.ready().unwrap().is_some());
    }

    #[test]
    fn a_launch_check_downloads_so_the_same_start_can_install() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"x", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        // Checked 5 hours ago, nothing pending: due, and the check leaves a verified download.
        let now = 1_000_000;
        u.save(&state_at(Some(now - 5 * 3600), false)).unwrap();
        assert!(launch_check_due(true, &u.state(), now));
        assert!(matches!(u.check(now, false).unwrap(), Checked::Ready(_)));
        let (p, _) = u.ready().unwrap().expect("ready at the same start");
        assert!(!p.version.is_empty());
        assert!(!launch_check_due(true, &u.state(), now + 1));
    }

    #[test]
    fn up_to_date_and_manual_installs() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"x", None);
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.current = Version::new(0, 6, 0);
        assert_eq!(u.check(1, true).unwrap(), Checked::UpToDate);
        let u = updater(t.path(), Kind::Portable, &f);
        assert_eq!(
            u.check(1, true).unwrap(),
            Checked::Manual {
                version: "0.6.0".into(),
                page: "https://example.test/releases/v0.6.0".into()
            }
        );
        // Nothing but the list was fetched for a portable copy.
        assert_eq!(f.asked.borrow().len(), 2);
    }

    #[test]
    fn portable_mode_never_asks_downloads_or_applies() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.portable = true;
        assert_eq!(u.check(1, true).unwrap(), Checked::Portable);
        assert_eq!(u.check(2, false).unwrap(), Checked::Portable);
        assert!(u.ready().unwrap().is_none());
        // No request, no state, no download in the data folder.
        assert!(f.asked.borrow().is_empty());
        assert!(!t.path().join(DIR).exists());
    }

    #[test]
    fn a_file_changed_on_disk_is_not_applied() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        u.check(1, false).unwrap();
        std::fs::write(
            t.path().join(DIR).join("PhoeCord_0.6.0_x64-setup.exe"),
            b"evil",
        )
        .unwrap();
        assert!(u.ready().unwrap().is_none());
        assert!(u.state().pending.is_none());
        assert!(
            !t.path()
                .join(DIR)
                .join("PhoeCord_0.6.0_x64-setup.exe")
                .exists()
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_install_folder_reaches_the_setup_without_quotes() {
        // `echo` prints the rest of its command line as it is.
        let line = |dir: &str| {
            let mut c = Command::new("cmd");
            let args = ["/C", "echo", NSIS_SILENT, NSIS_NO_DESKTOP].map(String::from);
            add_args(&mut c, &args);
            add_args(&mut c, &[format!("/D={dir}")]);
            let out = c.output().unwrap();
            String::from_utf8_lossy(&out.stdout).trim_end().to_string()
        };
        let spaced = r"C:\Users\John Smith\AppData\Local\PhoeCord";
        assert_eq!(line(spaced), format!("/S /NODESKTOP /D={spaced}"));
        let plain = r"C:\Users\john\AppData\Local\PhoeCord";
        assert_eq!(line(plain), format!("/S /NODESKTOP /D={plain}"));
    }

    #[test]
    fn a_second_start_sees_the_install_and_does_not_start_another() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let first = updater(t.path(), Kind::Nsis, &f);
        first.check(1, false).unwrap();
        let second = updater(t.path(), Kind::Nsis, &f);
        // Both found the download ready.
        let (p, _) = first.ready().unwrap().unwrap();
        let (q, _) = second.ready().unwrap().unwrap();
        assert!(!second.being_applied());
        let lock = first.lock(&p).unwrap();
        first.begin_apply().unwrap();
        assert!(second.being_applied());
        assert!(second.lock(&q).is_none());
        // What the setup starts is the new build: nothing to wait for.
        let mut new = updater(t.path(), Kind::Nsis, &f);
        new.current = Version::new(0, 6, 0);
        assert!(!new.being_applied());
        // Over, and it did not go in: what was ready before that try is not installed blindly.
        drop(lock);
        assert!(second.lock(&q).is_none(), "a try was counted since");
        let (q, _) = second.ready().unwrap().unwrap();
        assert!(second.lock(&q).is_some());
    }

    #[test]
    fn a_failing_install_is_tried_twice_then_waits_for_upgrade() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        u.check(1, false).unwrap();
        for _ in 0..MAX_ATTEMPTS {
            assert!(u.ready().unwrap().is_some());
            u.begin_apply().unwrap(); // ...and the setup did not install it
        }
        assert!(u.ready().unwrap().is_none(), "the window must open");
        assert!(u.state().error.unwrap().contains("phoecord upgrade"));
        // `phoecord upgrade` (a forced check) gives it its tries back, without a new download.
        assert!(matches!(u.check(2, true).unwrap(), Checked::Ready(_)));
        assert!(u.ready().unwrap().is_some());
    }

    #[test]
    fn after_the_update_the_user_is_told_once() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        u.check(1, false).unwrap();
        assert_eq!(
            u.settle().unwrap(),
            None,
            "0.5.0 still runs: nothing applied yet"
        );
        // The next start runs 0.6.0.
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.current = Version::new(0, 6, 0);
        assert!(u.ready().unwrap().is_none());
        let a = u.settle().unwrap().unwrap();
        assert_eq!((a.from.as_str(), a.to.as_str()), ("0.5.0", "0.6.0"));
        assert!(
            !t.path()
                .join(DIR)
                .join("PhoeCord_0.6.0_x64-setup.exe")
                .exists()
        );
        assert_eq!(u.settle().unwrap(), Some(a), "still unshown");
        u.mark_shown().unwrap();
        assert_eq!(u.settle().unwrap(), None);
    }

    #[test]
    fn a_newer_one_put_in_by_hand_is_told_as_itself() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.check(1, false).unwrap(); // 0.6.0 waits
        u.current = Version::new(0, 7, 1);
        let a = u.settle().unwrap().unwrap();
        assert_eq!((a.from.as_str(), a.to.as_str()), ("0.5.0", "0.7.1"));
        assert_eq!(a.page, "https://example.test/releases/v0.7.1");
        assert_eq!(u.state().pending, None);
    }

    #[test]
    fn plans_per_os_and_caller() {
        let file = Path::new("/d/updates/f");
        let win = Path::new("/app/phoecord-installer");
        let args = |a: &[Action]| match &a[0] {
            Action::Spawn { args, .. } => args.clone(),
            other => panic!("{other:?}"),
        };
        let w = plan(&Kind::Nsis, file, Who::Window, win).unwrap();
        assert_eq!(args(&w), ["/S", "/R", "/NODESKTOP", "/D=/app"]);

        let app = Kind::MacApp {
            app: PathBuf::from("/Applications/PhoeCord.app"),
        };
        let m = plan(&app, file, Who::Window, win).unwrap();
        assert!(matches!(m[0], Action::ReplaceApp { .. }));
        assert!(matches!(m[1], Action::Relaunch { .. }));

        // System tools by absolute path, `--` before the package: never a `PATH`
        // lookup, never the file name read as an option by the tool running as root.
        // These are Linux paths, so absoluteness is the leading `/`:
        // `Path::is_absolute` judges by the host running the test, and on
        // Windows `/usr/bin/pkexec` has no drive prefix and reads as relative.
        let unix_absolute = |p: &Path| p.to_str().is_some_and(|s| s.starts_with('/'));
        let d = plan(&Kind::Deb, file, Who::Window, win).unwrap();
        let Action::Run {
            program,
            args: run_args,
        } = &d[0]
        else {
            panic!("{:?}", d[0])
        };
        assert!(unix_absolute(program), "{program:?}");
        assert!(program.ends_with("pkexec"), "{program:?}");
        assert!(unix_absolute(Path::new(&run_args[0])), "{run_args:?}");
        assert!(run_args[0].ends_with("dpkg"), "{run_args:?}");
        assert_eq!(run_args[1..], ["-i", "--", &file.display().to_string()]);
        let r = plan(&Kind::Rpm, file, Who::Window, win).unwrap();
        let file_arg = file.display().to_string();
        assert!(matches!(
            &r[0],
            Action::Run { program, args }
                if unix_absolute(program)
                    && unix_absolute(Path::new(&args[0]))
                    && args[0].ends_with("rpm")
                    && args[1..] == ["-U", "--replacepkgs", "--nosignature", "--", &file_arg]
        ));
        assert_eq!(plan(&Kind::Portable, file, Who::Window, win), None);

        // A launch: the setup starts the client again afterwards.
        let l = plan(&Kind::Nsis, file, Who::Launch, win).unwrap();
        assert_eq!(args(&l), ["/S", "/LAUNCHCLIENT", "/NODESKTOP", "/D=/app"]);
        // /D= is last, and the folder is not quoted (a space stays inside the one argument).
        let spaced = Path::new("/My Apps/PhoeCord/phoecord-installer");
        let l = plan(&Kind::Nsis, file, Who::Launch, spaced).unwrap();
        assert_eq!(args(&l).last().unwrap(), "/D=/My Apps/PhoeCord");
        assert_eq!(nsis_install_dir(Path::new("phoecord-installer")), None);
        assert_eq!(plan(&app, file, Who::Launch, win), None);
        assert_eq!(plan(&Kind::Deb, file, Who::Launch, win), None);
        assert_eq!(plan(&Kind::Portable, file, Who::Launch, win), None);
    }
    #[test]
    fn no_nsis_switch_is_a_prefix_of_another() {
        // NSIS `GetOptions` matches the start of a switch.
        let all = [
            NSIS_SILENT,
            NSIS_RELAUNCH,
            NSIS_RUN_CLIENT,
            NSIS_WARM,
            NSIS_NO_DESKTOP,
        ];
        for a in all {
            for b in all {
                assert!(a == b || !b.starts_with(a), "{a} matches {b}");
            }
        }
    }

    #[test]
    fn the_setup_template_reads_every_switch() {
        let nsi = include_str!("../../phoecord-installer-gui/assets/installer/nsis/installer.nsi");
        for switch in [NSIS_RELAUNCH, NSIS_RUN_CLIENT, NSIS_WARM, NSIS_NO_DESKTOP] {
            assert!(
                nsi.contains(&format!("${{GetOptions}} $CMDLINE \"{switch}\"")),
                "{switch}"
            );
        }
        // The console programs are started hidden (a plain `Exec` opens a visible console).
        assert!(nsi.contains("phoecord.exe' 'resume-launch' SW_HIDE"));
        assert!(nsi.contains("phoecord.exe' 'warm-client' SW_HIDE"));
        // Reading ahead ends the setup before anything else of it runs, the lock of a setup too.
        let init = &nsi[nsi.find("Function .onInit").unwrap()..];
        let warm = init.find("!insertmacro PhoeCordWarmClient").unwrap();
        assert!(warm < init.find("!insertmacro PhoeCordOneSetup").unwrap());
        assert!(warm < init.find("!insertmacro SetContext").unwrap());
        assert!(nsi.contains("Function .onInstFailed"));
        // A language stored before Japanese was on offer suppresses the selector for
        // good, so the stored value's name carries a generation that ignores it once.
        assert!(nsi.contains("MUI_LANGDLL_REGISTRY_VALUENAME \"Installer Language 2\""));
        // An update (silent or passive) never stops on the language question.
        let selector = init.find("!insertmacro MUI_LANGDLL_DISPLAY").unwrap();
        let guard = init[..selector].rfind("${IfNot} ${Silent}").unwrap();
        assert!(init[guard..selector].contains("$PassiveMode != 1"));
    }

    #[test]
    fn a_start_leaves_a_running_discord_alone_unless_asked_by_hand() {
        assert!(apply_at_start(false, || false));
        assert!(!apply_at_start(false, || true));
        assert!(apply_at_start(true, || true));
    }

    #[test]
    fn a_launch_installs_only_with_auto_a_download_and_no_client() {
        assert_eq!(apply_at_launch(true, true, false), Ok(()));
        assert_eq!(
            apply_at_launch(false, true, false),
            Err(LaunchSkip::AutoOff)
        );
        assert_eq!(
            apply_at_launch(true, false, false),
            Err(LaunchSkip::NothingReady)
        );
        assert_eq!(
            apply_at_launch(true, true, true),
            Err(LaunchSkip::ClientRunning)
        );
    }

    #[test]
    fn discord_clients_are_found_in_process_listings() {
        let tasklist = "\"System Idle Process\",\"0\",\"Services\",\"0\",\"8 K\"\n\
                        \"DiscordCanary.exe\",\"4242\",\"Console\",\"1\",\"90,000 K\"\n";
        assert!(discord_in(tasklist));
        assert!(discord_in("\"discord.EXE\",\"1\"\n"));
        assert!(!discord_in(
            "\"phoecord.exe\",\"1\"\n\"Update.exe\",\"2\"\n\"DiscordSetup.exe\",\"3\"\n"
        ));
        let ps = "/sbin/launchd\n/Applications/Discord.app/Contents/MacOS/Discord\n";
        assert!(discord_in(ps));
        assert!(discord_in("DiscordPTB\n"));
        assert!(discord_in(
            "/Applications/Discord Canary.app/Contents/MacOS/Discord Canary\n"
        ));
        assert!(!discord_in(
            "/Applications/Discord Canary.app/Contents/Frameworks/Discord Canary Helper\n"
        ));
        assert!(!discord_in("bash\n/usr/bin/phoecord\n"));
        assert!(!discord_in(""));
    }

    #[test]
    fn the_launch_to_resume_is_read_once_and_only_while_fresh() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(take_relaunch(t.path(), 100), None);
        let r = Relaunch {
            args: vec!["launch".into(), "--channel".into(), "phoenix".into()],
            env: vec![("PHOECORD_CLIENT".into(), "C:\\p".into())],
            at: 100,
        };
        save_relaunch(t.path(), &r).unwrap();
        assert_eq!(take_relaunch(t.path(), 100 + 60), Some(r.clone()));
        assert_eq!(take_relaunch(t.path(), 100 + 60), None, "read once");
        save_relaunch(t.path(), &r).unwrap();
        assert_eq!(take_relaunch(t.path(), 100 + RELAUNCH_MAX_AGE + 1), None);
        assert!(!t.path().join(DIR).join(RELAUNCH_FILE).exists());
    }

    #[test]
    fn the_loaders_toast_marks_survive_the_updater() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        u.check(1, false).unwrap();
        // The loader marks the "ready" toast as shown for 0.6.0.
        let file = t.path().join(DIR).join(STATE_FILE);
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        v["ready_toast"] = "0.6.0".into();
        std::fs::write(&file, serde_json::to_vec(&v).unwrap()).unwrap();
        u.record_error("x").unwrap();
        assert_eq!(u.state().ready_toast.as_deref(), Some("0.6.0"));
        let mut u = updater(t.path(), Kind::Nsis, &f);
        u.current = Version::new(0, 6, 0);
        let a = u.settle().unwrap().unwrap();
        assert!(!a.toast_shown, "a new update is toasted once");
    }

    #[test]
    fn the_setting_defaults_to_on() {
        let mut t = toml::Table::new();
        assert!(auto_enabled(&t));
        set_auto(&mut t, false);
        assert!(!auto_enabled(&t));
        assert_eq!(t.to_string().trim(), "[update]\nauto = false");
        set_auto(&mut t, true);
        assert!(auto_enabled(&t));
    }

    #[test]
    fn the_default_list_is_this_repository() {
        if std::env::var_os("PHOECORD_UPDATE_URL").is_none() {
            assert_eq!(
                releases_url(),
                "https://api.github.com/repos/Ebbline1013/phoecord/releases?per_page=20"
            );
        }
        assert!(is_loopback_http("http://127.0.0.1:8080/x"));
        assert!(is_loopback_http("http://[::1]:8080/x"));
        assert!(is_loopback_http("http://localhost/x"));
        assert!(!is_loopback_http("http://127.0.0.1@evil.test/"));
        assert!(!is_loopback_http("http://127.0.0.1.evil.test/x"));
        assert!(!is_loopback_http("http://[::1]evil.test/x"));
        assert!(!is_loopback_http("http://localhost.evil.test/x"));
        assert!(!is_loopback_http("http://127.0.0.1:evil/x"));
        assert!(!is_loopback_http("http://example.test/"));
    }

    /// Edits the waiting record in `state.json` the way another program (or a hand)
    /// could, leaving everything else as the download left it.
    fn tamper_pending(t: &Path, edit: impl Fn(&mut serde_json::Value)) {
        let file = t.join(DIR).join(STATE_FILE);
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        edit(&mut v["pending"]);
        std::fs::write(&file, serde_json::to_vec(&v).unwrap()).unwrap();
    }

    #[test]
    fn an_edited_pending_record_is_neither_run_nor_deleted() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        u.check(1, false).unwrap();
        assert!(u.ready().unwrap().is_some());
        // The record now names a file outside the updates folder.
        let victim = t.path().join("victim.txt");
        std::fs::write(&victim, b"mine").unwrap();
        tamper_pending(t.path(), |p| p["file"] = "../victim.txt".into());
        assert!(u.ready().unwrap().is_none(), "not applied");
        assert_eq!(std::fs::read(&victim).unwrap(), b"mine", "not deleted");
        assert!(u.state().pending.is_some(), "left as it stands");
        // Settling and sweeping around it delete nothing either.
        let old = t.path().join(DIR).join("PhoeCord_0.4.0_x64-setup.exe");
        std::fs::write(&old, b"old").unwrap();
        u.settle().unwrap();
        assert!(old.exists(), "no sweep while the record is in doubt");
        assert_eq!(std::fs::read(&victim).unwrap(), b"mine");
        // The next check downloads afresh and the verified record is back.
        assert!(matches!(u.check(2, true).unwrap(), Checked::Ready(_)));
        assert!(u.ready().unwrap().is_some());
        assert_eq!(std::fs::read(&victim).unwrap(), b"mine");

        // Each field is held to the shape a download writes.
        let good = u.state().pending.unwrap();
        assert!(pending_is_valid(&good, &Kind::Nsis, "x86_64"));
        for edit in [
            |p: &mut Pending| p.file = "PhoeCord_0.6.0_amd64.deb".into(),
            |p: &mut Pending| p.file = "setup.exe".into(),
            |p: &mut Pending| p.version = "v0.6.0".into(),
            |p: &mut Pending| p.version = "0.6.0-rc.1".into(),
            |p: &mut Pending| p.sha256 = p.sha256.to_uppercase(),
            |p: &mut Pending| p.sha256 = "00".into(),
        ] {
            let mut p = good.clone();
            edit(&mut p);
            assert!(!pending_is_valid(&p, &Kind::Nsis, "x86_64"), "{p:?}");
        }
    }

    #[test]
    fn a_download_without_its_saved_signature_is_refused_and_fetched_again() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        u.check(1, false).unwrap();
        let dir = t.path().join(DIR);
        // The signed list was kept beside the download, for applying time.
        assert!(dir.join(SUMS).is_file() && dir.join(SUMS_SIG).is_file());
        assert!(u.ready().unwrap().is_some());
        // A download from before the list was kept (or one whose list was removed or
        // edited) is not applied on the state's word, and nothing is deleted.
        std::fs::remove_file(dir.join(SUMS_SIG)).unwrap();
        assert!(u.ready().unwrap().is_none());
        assert!(u.state().pending.is_some());
        assert!(dir.join("PhoeCord_0.6.0_x64-setup.exe").exists());
        assert!(u.state().error.unwrap().contains("phoecord upgrade"));
        // Asked again, it is downloaded again rather than trusted.
        let asked = f.asked.borrow().len();
        assert!(matches!(u.check(2, true).unwrap(), Checked::Ready(_)));
        assert!(f.asked.borrow().len() > asked, "fetched again");
        assert!(u.ready().unwrap().is_some());
        // An edited list fails the same way.
        let sums = std::fs::read_to_string(dir.join(SUMS)).unwrap();
        std::fs::write(dir.join(SUMS), sums.replace("PhoeCord", "PhoeCordX")).unwrap();
        assert!(u.ready().unwrap().is_none());
    }

    #[test]
    fn applying_stages_a_private_copy_and_refuses_a_swapped_file() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        u.check(1, false).unwrap();
        let (_, file) = u.ready().unwrap().unwrap();
        let actions = plan(&Kind::Nsis, &file, Who::Window, Path::new("/app/window")).unwrap();
        let (staged_actions, staged) = stage_payload(&actions, &owner().public()).unwrap();
        let Action::Spawn { program, .. } = &staged_actions[0] else {
            panic!("{:?}", staged_actions[0])
        };
        // The setup that runs is the private copy, not the file in the updates folder.
        assert_ne!(program, &file);
        assert_eq!(std::fs::read(program).unwrap(), b"setup");
        let staging = program.parent().unwrap().to_path_buf();
        assert!(is_staging_dir(
            staging.file_name().unwrap().to_str().unwrap()
        ));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&staging).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "owner-only staging folder");
        }
        drop(staged);
        assert!(!staging.exists(), "staging folder removed with the guard");
        // Swapped after `ready` hashed it: staging decides again and refuses.
        std::fs::write(&file, b"evil").unwrap();
        assert!(stage_payload(&actions, &owner().public()).is_err());
        // And without the saved signature, `execute` itself refuses before anything runs.
        std::fs::write(&file, b"setup").unwrap();
        std::fs::remove_file(t.path().join(DIR).join(SUMS_SIG)).unwrap();
        let lock = ApplyLock::take(&u.dir).unwrap().unwrap();
        assert!(execute(&actions, lock).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"setup", "left untouched");
    }

    #[test]
    fn warming_stages_the_setup_like_an_apply_and_refuses_an_unverified_one() {
        // `spawn_warm_setup` goes through `stage_payload`, so a setup that is
        // not the verified download `ready` gave (no state, no signed list
        // beside it) is refused before anything is started, and no private
        // copy is left behind for it.
        let t = tempfile::tempdir().unwrap();
        let setup = t.path().join("PhoeCord_0.6.0_x64-setup.exe");
        std::fs::write(&setup, b"setup").unwrap();
        assert!(spawn_warm_setup(&setup).is_err());
        let left: Vec<_> = std::fs::read_dir(t.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["PhoeCord_0.6.0_x64-setup.exe"]);
    }

    #[test]
    fn tries_never_wrap_back_to_fresh() {
        let t = tempfile::tempdir().unwrap();
        let f = github(b"setup", None);
        let u = updater(t.path(), Kind::Nsis, &f);
        u.check(1, false).unwrap();
        tamper_pending(t.path(), |p| p["attempts"] = u32::MAX.into());
        u.begin_apply().unwrap();
        assert_eq!(u.state().pending.unwrap().attempts, u32::MAX);
        assert!(u.ready().unwrap().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_link_at_a_download_name_is_not_written_through() {
        let t = tempfile::tempdir().unwrap();
        let victim = t.path().join("victim.txt");
        std::fs::write(&victim, b"mine").unwrap();
        std::os::unix::fs::symlink(&victim, t.path().join(SUMS)).unwrap();
        write_random_atomic(t.path(), SUMS, b"signed list").unwrap();
        assert_eq!(std::fs::read(&victim).unwrap(), b"mine");
        assert_eq!(std::fs::read(t.path().join(SUMS)).unwrap(), b"signed list");
        assert!(!t.path().join(SUMS).is_symlink());
    }

    #[test]
    fn an_edited_relaunch_is_not_followed() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join(DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let write = |r: &Relaunch| {
            std::fs::write(dir.join(RELAUNCH_FILE), serde_json::to_vec(r).unwrap()).unwrap();
        };
        let good = Relaunch {
            args: vec![
                "launch".into(),
                "--channel".into(),
                "phoenix".into(),
                "--minimized".into(),
            ],
            env: vec![
                ("PHOECORD_BUILD".into(), "installed".into()),
                ("PHOECORD_CLIENT".into(), "C:\\p".into()),
            ],
            at: 100,
        };
        write(&good);
        assert_eq!(take_relaunch(t.path(), 160), Some(good.clone()));
        for edit in [
            // Another command, with `launch` only somewhere inside it.
            |r: &mut Relaunch| r.args = vec!["upgrade".into(), "launch".into()],
            |r: &mut Relaunch| r.args.insert(0, "--lang".into()),
            |r: &mut Relaunch| r.args.push("--after-exit".into()),
            |r: &mut Relaunch| r.args.push("--unknown".into()),
            |r: &mut Relaunch| r.args.push("positional".into()),
            |r: &mut Relaunch| r.args.push("--channel=stable".into()),
            |r: &mut Relaunch| r.args = vec!["launch".into(), "--build".into(), "../evil".into()],
            |r: &mut Relaunch| r.env.push(("LD_PRELOAD".into(), "/tmp/evil.so".into())),
            |r: &mut Relaunch| {
                r.env
                    .push(("PHOECORD_UPDATE_URL".into(), "http://127.0.0.1:9/".into()))
            },
            |r: &mut Relaunch| r.env.push(("DYLD_INSERT_LIBRARIES".into(), "x".into())),
            // From the future: a wrong clock must not keep it fresh.
            |r: &mut Relaunch| r.at = 10_000,
        ] {
            let mut r = good.clone();
            edit(&mut r);
            write(&r);
            assert_eq!(take_relaunch(t.path(), 160), None, "{r:?}");
            assert!(!dir.join(RELAUNCH_FILE).exists(), "claimed and removed");
        }
        // Saving refuses the same shapes, so an update is not taken up for a launch
        // that could not be started again.
        let mut bad = good.clone();
        bad.env.push(("LD_PRELOAD".into(), "/tmp/evil.so".into()));
        assert!(save_relaunch(t.path(), &bad).is_err());
    }

    #[test]
    fn update_links_are_github_and_nothing_local() {
        for url in [
            "https://api.github.com/repos/Ebbline1013/phoecord/releases?per_page=20",
            "https://github.com/Ebbline1013/phoecord/releases/download/v1/x.exe",
            "https://release-assets.githubusercontent.com/github-production-release-asset/1/x",
            "https://objects.githubusercontent.com/x",
        ] {
            assert!(update_url_allowed(url, false), "{url}");
        }
        for url in [
            "https://evil.test/x",
            "https://phoecord.dev/releases/download/v1/x.exe",
            "https://github.com.evil.test/x",
            "https://evilgithub.com/x",
            "https://githubusercontent.com.evil.test/x",
            "https://127.0.0.1/x",
            "https://192.168.1.1/x",
            "https://10.0.0.1/x",
            "https://169.254.169.254/latest/meta-data/",
            "https://[::1]/x",
            "https://[fe80::1]/x",
            "https://2130706433/x",
            "https://0x7f000001/x",
            "https://github.com:8443/x",
            "https://user@github.com/x",
            "http://github.com/x",
            "http://127.0.0.1:8080/x",
            "https://github.com./x",
        ] {
            assert!(!update_url_allowed(url, false), "{url}");
        }
        // Loopback plain http only for the user's own mirror, and only exactly.
        assert!(update_url_allowed("http://127.0.0.1:8080/x", true));
        assert!(update_url_allowed("http://[::1]:8080/x", true));
        assert!(update_url_allowed("http://localhost/x", true));
        assert!(!update_url_allowed("http://127.0.0.1.evil.test/x", true));
        assert!(!update_url_allowed("http://192.168.1.1/x", true));
        assert!(!update_url_allowed("https://evil.test/x", true));
        // A name resolving inward is refused at the resolver.
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!ip_allowed(ip.parse().unwrap(), false), "{ip}");
        }
        assert!(ip_allowed("140.82.112.3".parse().unwrap(), false));
        assert!(ip_allowed("127.0.0.1".parse().unwrap(), true));
        assert!(!ip_allowed("192.168.0.1".parse().unwrap(), true));
        // Redirects resolve, then face the same allowlist.
        let from = "https://github.com/o/r/releases/download/v1/x.exe";
        assert_eq!(
            resolve_redirect(from, "https://release-assets.githubusercontent.com/x").as_deref(),
            Some("https://release-assets.githubusercontent.com/x")
        );
        assert_eq!(
            resolve_redirect(from, "/o/r/releases/download/v1/y.exe").as_deref(),
            Some("https://github.com/o/r/releases/download/v1/y.exe")
        );
        assert_eq!(
            resolve_redirect(from, "//evil.test/x").as_deref(),
            Some("https://evil.test/x")
        );
        assert!(!update_url_allowed(
            &resolve_redirect(from, "//evil.test/x").unwrap(),
            false
        ));
        assert_eq!(resolve_redirect(from, "javascript:alert(1)"), None);
    }

    #[test]
    fn a_range_past_the_end_means_the_body_is_already_whole() {
        use std::io::{Read as _, Write as _};
        let body: Vec<u8> = (0..50_000u32).map(|i| (i % 251) as u8).collect();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a.zip", listener.local_addr().unwrap());
        let served = body.clone();
        std::thread::spawn(move || {
            let mut n = 0;
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                n += 1;
                let mut head = Vec::new();
                let mut buf = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    let Ok(k) = stream.read(&mut buf) else { break };
                    if k == 0 {
                        break;
                    }
                    head.extend_from_slice(&buf[..k]);
                }
                if n == 1 {
                    // The whole body under a longer promised length, then silence:
                    // the stall retry asks from where it stopped, past the real end.
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        served.len() + 1000
                    );
                    let _ = stream.write_all(&served);
                    std::thread::sleep(std::time::Duration::from_secs(3));
                } else {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 416 Range Not Satisfiable\r\n\
                         Content-Range: bytes */{}\r\nContent-Length: 0\r\n\
                         Connection: close\r\n\r\n",
                        served.len()
                    );
                }
            }
        });
        let got = http_download_with(
            &url,
            1 << 20,
            std::time::Duration::from_millis(400),
            std::time::Duration::ZERO,
            true,
        )
        .unwrap();
        assert_eq!(got, body);
    }

    #[test]
    fn contradicted_sums_names_are_dropped() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let sums = parse_sums(&format!(
            "{a}  PhoeCord_x.exe\n{b}  PhoeCord_x.exe\n{a}  other.exe\n{a}  other.exe\n"
        ));
        assert!(!sums.contains_key("PhoeCord_x.exe"));
        assert_eq!(sums.get("other.exe"), Some(&a));
    }

    #[test]
    fn query_only_redirect_keeps_the_file() {
        assert_eq!(
            resolve_redirect("https://example.com/a/b.zip?old=1", "?new=2").as_deref(),
            Some("https://example.com/a/b.zip?new=2")
        );
    }

    #[test]
    fn transition_ipv6_ranges_are_refused() {
        for ip in [
            "2001::1",
            "2002:7f00:1::1",
            "64:ff9b::7f00:1",
            "fec0::1",
            "::7f00:1",
        ] {
            assert!(!ip_allowed(ip.parse().unwrap(), false), "{ip}");
        }
        assert!(ip_allowed("2606:4700::1".parse().unwrap(), false));
    }

    #[test]
    fn pending_page_must_be_a_web_page() {
        let mut p = Pending {
            version: "1.2.3".into(),
            from: String::new(),
            file: "PhoeCord_1.2.3_x64-setup.exe".into(),
            sha256: "a".repeat(64),
            page: "file:///etc/passwd".into(),
            attempts: 0,
        };
        assert!(!pending_is_valid(&p, &Kind::Nsis, "x86_64"));
        p.page = "https://example.com/releases".into();
        assert!(pending_is_valid(&p, &Kind::Nsis, "x86_64"));
    }

    #[test]
    fn set_auto_replaces_a_non_table() {
        let mut extra = toml::Table::new();
        extra.insert("update".into(), toml::Value::String("yes".into()));
        set_auto(&mut extra, false);
        assert!(!auto_enabled(&extra));
    }

    #[cfg(unix)]
    #[test]
    fn sweep_never_empties_a_staging_link_target() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("updates");
        let victim = t.path().join("victim");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&victim).unwrap();
        std::fs::write(victim.join("keep.txt"), "keep").unwrap();
        std::os::unix::fs::symlink(&victim, dir.join(format!(".apply-{}", "a".repeat(32))))
            .unwrap();
        struct NoFetch;
        impl Fetch for NoFetch {
            fn get(&self, _: &str, _: u64) -> Result<Vec<u8>> {
                anyhow::bail!("no network in tests")
            }
        }
        let updater = Updater {
            dir,
            current: Version::new(1, 0, 0),
            kind: Kind::Portable,
            arch: "x86_64".into(),
            url: String::new(),
            site: None,
            mirror: None,
            key: String::new(),
            fetch: &NoFetch,
            portable: false,
        };
        updater.sweep(None);
        assert_eq!(
            std::fs::read_to_string(victim.join("keep.txt")).unwrap(),
            "keep"
        );
    }
}
