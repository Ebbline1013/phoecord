//! The supported Discord Phoenix build (task 2.4.22): download Discord's own package of
//! the build `signatures/discord.json` names ([`phoecord_loader::supported`]), check it,
//! stage it, and move it into Phoenix's folder while Discord is closed.
//!
//! - **Download** ([`download`]): Discord's `full.distro` in 4 MB ranges, four at a time
//!   (written and hashed in order), with retries,
//!   progress and a cancel flag. The bytes go to a randomly named `.part` file in
//!   `<data>/discord`; a cancelled or broken download keeps that file and the next one
//!   resumes from its end (the bytes already there are hashed again). The size may never
//!   pass the manifest's, and the SHA-256 of the whole file must be the manifest's before
//!   anything is unpacked: a mismatch deletes the file.
//! - **Stage** ([`stage`]): the package is a brotli-compressed tar; its `files/` are unpacked into
//!   `<data>/discord/<version>`, regular files only (a link of any kind refuses the whole
//!   package), with every path checked to stay inside and caps on entries and unpacked size.
//!   The build must report the distro's version and channel; a marker then records the
//!   client's and the whole tree's hashes, re-verified before it is installed.
//! - **Apply** ([`apply`]): while Discord is closed, the staged files replace the installed ones,
//!   each old file moved aside first and every file put back if one move fails. A newer installed
//!   build is never replaced, and its staged download is removed, nothing more to do with it. An
//!   unreadable installed build could be a newer Discord, so it is not replaced either, but this
//!   is an error, not a quiet no-op: the staged download (hundreds of MB) is kept on disk for the
//!   next try instead of being thrown away over what may be a transient read failure. `phoecord
//!   launch` applies it before it starts Phoenix, and the app applies it at once when Discord is
//!   not running.
//!
//! The Discord build itself is never changed: PhoeCord installs exactly the package Discord's
//! servers sent, after its hash matched. Nothing downloaded is ever run here. The network is
//! behind [`Http`], so tests use a fake and never touch it.

use crate::pe_version;
use anyhow::{Context, Result, anyhow, bail};
use phoecord_loader::supported::{self, Distro, Manifest};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::hash::BuildHasher;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// One range request.
pub const CHUNK: u64 = 4 << 20;
/// Tries per range before the download fails.
pub const RETRIES: u32 = 3;
/// Ranges fetched at once. The package is hundreds of MB in 4 MB ranges; one at a
/// time leaves the link idle between requests. Chunks are still written (and
/// hashed) in order, so the `.part` file is always a plain prefix and a cancelled
/// download resumes exactly as before.
const PARALLEL_RANGES: u64 = 4;
/// The most the unpacked files may add up to (build 0.1.0.2498 unpacks to about 700 MB).
pub const MAX_UNPACKED: u64 = 4 << 30;
/// The most files a package may hold (0.1.0.2498 has 24).
pub const MAX_FILES: usize = 10_000;
/// The folder under PhoeCord's data folder that holds staged builds.
pub const DIR: &str = "discord";
/// The lock file of a build operation: in the data folder (staging) and beside
/// the installed build's folder (applying). `uninstall` removes both.
pub(crate) const BUILD_LOCK: &str = ".phoecord-build.lock";
/// The prefix of the file recording the user's pick of a staged build, in the
/// data folder: `.phoecord-chosen-<version>`. `uninstall` removes them.
pub(crate) const CHOSEN_PREFIX: &str = ".phoecord-chosen-";
/// Beside the installed build's folder: the highest build ever installed
/// there. `uninstall` removes it.
pub(crate) const VERSION_FLOOR: &str = ".phoecord-version-floor";
/// Where a package names its executable (2.0.x packages; 0.1.0.2498's has none).
const PACKAGING: &str = "discord-packaging.json";
/// What an old file is renamed to while the new one is moved in.
const OLD_SUFFIX: &str = ".phoecord-old";
/// The most entries (files, folders and skipped ones) a package may hold.
pub const MAX_ENTRIES: usize = MAX_FILES;
/// The longest path inside a package, and the deepest it may nest.
const MAX_PATH_LEN: usize = 512;
const MAX_DEPTH: usize = 32;
const MAX_COMPONENT_LEN: usize = 255;

/// Phoenix's executable names: build 2498's package 2.0.1 ships `Discord.exe`; later packages
/// name it after their channel (`DiscordDevelopment.exe`, `DiscordPTB.exe`, `DiscordCanary.exe`)
/// and say so in `discord-packaging.json`, which is read first.
const CLIENTS: [&str; 4] = [
    "Discord.exe",
    "DiscordDevelopment.exe",
    "DiscordPTB.exe",
    "DiscordCanary.exe",
];

/// An unpredictable token for a temporary name. Temporary files are also created with
/// `create_new`, so guessing or pre-planting the name (for example as a symlink) cannot make
/// PhoeCord write through it.
pub(crate) fn random_token() -> String {
    #[cfg(unix)]
    {
        let mut bytes = [0u8; 16];
        if File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut bytes))
            .is_ok()
        {
            return hex(&bytes);
        }
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut out = String::new();
    for _ in 0..2 {
        let hashed = std::collections::hash_map::RandomState::new().hash_one((
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default(),
        ));
        out.push_str(&format!("{hashed:016x}"));
    }
    out
}

/// Whether `path` is a symlink (never followed by the writers below).
fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// The most a small recorded file (a marker, a journal, packaging, a plist) may hold.
/// Anything bigger is not one of ours, and reading it whole would let a planted file
/// (or a device) exhaust memory on every launch.
const READ_REGULAR_LIMIT: u64 = 16 * 1024 * 1024;

/// The bytes of a regular file that is not a symlink, at most [`READ_REGULAR_LIMIT`].
fn read_regular(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > READ_REGULAR_LIMIT {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(READ_REGULAR_LIMIT + 1).read_to_end(&mut bytes))
        .ok()?;
    (bytes.len() as u64 <= READ_REGULAR_LIMIT).then_some(bytes)
}

pub(crate) fn read_regular_string(path: &Path) -> Option<String> {
    String::from_utf8(read_regular(path)?).ok()
}

/// Writes `bytes` to `path` through a randomly named `create_new` file beside it, renamed into
/// place. A symlink at `path` is replaced itself, never followed.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    for _ in 0..16 {
        let tmp = parent.join(format!(".{name}.tmp-{}", random_token()));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        if let Err(e) = written {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        if is_symlink(path) {
            let _ = fs::remove_file(path);
        }
        match rename_held(&tmp, path) {
            Ok(()) => {
                #[cfg(unix)]
                if let Ok(dir) = File::open(parent) {
                    let _ = dir.sync_all();
                }
                return Ok(());
            }
            Err(e) => {
                // Windows will not rename over an existing file.
                if fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
                    && fs::remove_file(path).is_ok()
                    && rename_held(&tmp, path).is_ok()
                {
                    return Ok(());
                }
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary name",
    ))
}

/// Leaves an empty mark at `path` with `create_new`; a mark already there (a regular file)
/// stays, a symlink there is replaced itself, never followed.
pub(crate) fn write_mark_new(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    for _ in 0..2 {
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(file) => return file.sync_all(),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if is_symlink(path) {
                    fs::remove_file(path)?;
                    continue;
                }
                return if path.is_file() {
                    Ok(())
                } else {
                    Err(io::Error::other(format!(
                        "{} is in the way of a mark",
                        path.display()
                    )))
                };
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "the mark kept reappearing",
    ))
}

/// Removes a file, folder or symlink itself (a symlink's target is never touched).
fn remove_any(path: &Path) -> io::Result<()> {
    if is_symlink(path) || !path.is_dir() {
        fs::remove_file(path)
    } else {
        fs::remove_dir_all(path)
    }
}

/// One build operation at a time: staging, applying, installing beside, pruning and removing
/// share this lock (the staging folder's and the installed folder's, taken in that order by
/// the operations that touch both), held by the operating system through
/// [`crate::apply_lock`], so a killed process leaves nothing held.
pub(crate) struct BuildLock {
    path: PathBuf,
}

thread_local! {
    static HELD_LOCKS: RefCell<HashMap<PathBuf, (usize, File)>> =
        RefCell::new(HashMap::new());
}

impl BuildLock {
    fn take(path: &Path) -> io::Result<Option<BuildLock>> {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let key = fs::canonicalize(parent)
            .unwrap_or_else(|_| parent.to_path_buf())
            .join(path.file_name().unwrap_or_default());
        let again = HELD_LOCKS.with(|held| {
            let mut held = held.borrow_mut();
            match held.get_mut(&key) {
                Some((count, _)) => {
                    *count += 1;
                    true
                }
                None => false,
            }
        });
        if again {
            return Ok(Some(BuildLock { path: key }));
        }
        if is_symlink(path) {
            return Err(io::Error::other(format!(
                "{} is a symbolic link, not a lock file",
                path.display()
            )));
        }
        let Some(file) = crate::apply_lock::open(path)? else {
            return Ok(None);
        };
        if is_symlink(path) {
            return Err(io::Error::other(format!(
                "{} is a symbolic link, not a lock file",
                path.display()
            )));
        }
        HELD_LOCKS.with(|held| held.borrow_mut().insert(key.clone(), (1, file)));
        Ok(Some(BuildLock { path: key }))
    }

    fn take_or_err(path: &Path) -> Result<BuildLock> {
        BuildLock::take(path)?
            .ok_or_else(|| anyhow!("another PhoeCord build operation is already running"))
    }
}

impl Drop for BuildLock {
    fn drop(&mut self) {
        let released = HELD_LOCKS.with(|held| {
            let mut held = held.borrow_mut();
            match held.get_mut(&self.path) {
                Some((count, _)) if *count > 1 => {
                    *count -= 1;
                    None
                }
                _ => held.remove(&self.path).map(|(_, file)| file),
            }
        });
        if let Some(file) = released {
            #[cfg(unix)]
            crate::apply_lock::unlock(&file);
            drop(file);
            // The file stays, on Windows too: deleting it here races the next
            // process, which may already hold the just-closed file open; removing
            // it under that holder lets a third process create a fresh file and
            // hold the "same" lock at once. Uninstall removes the leftovers.
        }
    }
}

/// The lock of the staging folder under `data_dir` (kept outside it, so staging cleanups and
/// counts never meet it).
fn staging_lock(data_dir: &Path) -> Result<BuildLock> {
    BuildLock::take_or_err(&data_dir.join(BUILD_LOCK))
}

/// The lock of the builds beside `app`, in the folder that holds them both.
pub(crate) fn beside_lock(app: &Path) -> Result<BuildLock> {
    let parent = app.parent().unwrap_or(app);
    BuildLock::take_or_err(&parent.join(BUILD_LOCK))
}

/// The SHA-256 of a file's bytes, read in pieces.
pub(crate) fn file_sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hex(&hash.finalize()))
}

/// The network: a small GET and a byte range. HTTPS only in the real one.
pub trait Http: Sync {
    /// The whole body, at most `limit` bytes.
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>>;
    /// Bytes `start..=end` of `url`.
    fn range(&self, url: &str, start: u64, end: u64) -> Result<Vec<u8>>;
    /// The length of `url`'s body, without its bytes (Discord's channel manifests name no size).
    fn size(&self, url: &str) -> Result<u64> {
        bail!("{url}: no size");
    }
}

/// A failed request of [`HttpRange`] (connection, TLS, HTTP status, a body cut short). It is only
/// a marker for callers that sort errors (`phoecord phoenix install` exit code 10); the text is
/// the one the request failed with.
#[derive(Debug)]
pub struct NetworkError(pub String);

impl std::fmt::Display for NetworkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NetworkError {}

fn net(text: String) -> anyhow::Error {
    anyhow::Error::new(NetworkError(text))
}

/// The real network, through the same client as PhoeCord's own updates: `https://` only,
/// direct first and the environment's proxy only when direct answers are unusable
/// ([`HttpRange::agents`]), no redirects (Discord's download host answers ranges itself).
pub struct HttpRange;

/// One step of [`HttpRange::get_attempts`]: a fresh agent, the URL to ask,
/// and the headers to ask with.
type GetAttempt = (ureq::Agent, String, &'static [(&'static str, &'static str)]);

impl HttpRange {
    fn config(redirects: u32) -> ureq::config::Config {
        Self::config_with(redirects, None)
    }

    fn config_with(redirects: u32, proxy: Option<ureq::Proxy>) -> ureq::config::Config {
        Self::config_family(redirects, proxy, ureq::config::IpFamily::Any, true)
    }

    fn config_family(
        redirects: u32,
        proxy: Option<ureq::Proxy>,
        family: ureq::config::IpFamily,
        pool: bool,
    ) -> ureq::config::Config {
        ureq::Agent::config_builder()
            .https_only(true)
            .proxy(proxy)
            .ip_family(family)
            // A small fetch never reuses a pooled connection (`pool` false): a
            // leftover interceptor that answered one empty 200 on a connection
            // would otherwise answer every retry on that same connection empty
            // too. Ranges keep pooling; their answers are hash-checked anyway.
            .max_idle_connections(if pool { 10 } else { 0 })
            // The OS trust store, as for updates (`crate::update::tls_config`): with
            // ureq's bundled roots, a locally trusted interceptor made Discord's
            // manifest fail with `UnknownIssuer` while the browser opened it fine.
            .tls_config(crate::update::tls_config())
            .http_status_as_error(false)
            .max_redirects(redirects)
            .timeout_resolve(Some(Duration::from_secs(10)))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            // One range is 4 MB (`CHUNK`): that long without finishing is a stall, and the
            // range is asked again (`RETRIES`) from where it began, progress kept.
            .timeout_global(Some(Duration::from_secs(120)))
            .user_agent(concat!("PhoeCord/", env!("CARGO_PKG_VERSION")))
            .build()
    }

    fn agent(redirects: u32) -> ureq::Agent {
        Self::config(redirects).into()
    }

    /// The agents to try, direct first: only when every direct answer is unusable
    /// (an empty 200, a cut connection) is the proxy from the environment asked, the
    /// way `curl` on the same machine reaches Discord through it. A leftover local
    /// interceptor can steer direct connections at itself and answer empty while
    /// the environment proxy still fetches fine; TLS is verified by the OS either
    /// way, and the package is still checked against the manifest's SHA-256.
    fn agents() -> Vec<ureq::Agent> {
        let mut agents = vec![
            Self::agent(0),
            // IPv4 only, next: on a machine where the IPv6 route is steered at
            // something that answers empty (a leftover driver, a broken tunnel)
            // while IPv4 reaches Discord, `Any` keeps picking the bad family.
            Self::config_family(0, None, ureq::config::IpFamily::Ipv4Only, true).into(),
        ];
        if let Some(proxy) = ureq::Proxy::try_from_env() {
            agents.push(Self::config_with(0, Some(proxy)).into());
        }
        agents
    }

    /// The ways a small fetch is tried, in order, each on a fresh agent (so a
    /// fresh connection): as usual; with `curl`'s shape of headers; IPv4 only;
    /// Discord's other manifest host; past any cached answer; and last the
    /// environment's proxy. On the machine this was written for, `curl` fetched
    /// the manifest fine while this client got an empty 200 every time, with no
    /// proxy anywhere: something between the two shapes of request answered
    /// empty, and each step here changes one of those shapes. TLS is verified
    /// by the OS on every step, and every host is still checked against
    /// `redirect_allowed` before anything is fetched.
    fn get_attempts(url: &str) -> Vec<GetAttempt> {
        const JSON: &[(&str, &str)] = &[
            ("Accept", "application/json"),
            // ureq is built without decompression; say so, lest an
            // intermediary answer compressed bytes nobody here reads.
            ("Accept-Encoding", "identity"),
        ];
        const CURL_LIKE: &[(&str, &str)] = &[("Accept", "*/*"), ("Connection", "close")];
        let fresh = |family, proxy| Self::config_family(0, proxy, family, false).into();
        let mut attempts = vec![
            (
                fresh(ureq::config::IpFamily::Any, None),
                url.to_string(),
                JSON,
            ),
            (
                fresh(ureq::config::IpFamily::Any, None),
                url.to_string(),
                CURL_LIKE,
            ),
            (
                fresh(ureq::config::IpFamily::Ipv4Only, None),
                url.to_string(),
                CURL_LIKE,
            ),
        ];
        // Discord serves the same manifest API on its channel hosts; a filter
        // keyed to the one host name does not follow to the other.
        if let Some(rest) = url.strip_prefix("https://discord.com/") {
            attempts.push((
                fresh(ureq::config::IpFamily::Any, None),
                format!("https://canary.discord.com/{rest}"),
                CURL_LIKE,
            ));
        }
        // Past a cached empty answer: the manifest is `Cache-Control: public`,
        // and a poisoned cache entry is keyed to the exact URL.
        let bust = if url.contains('?') { '&' } else { '?' };
        attempts.push((
            fresh(ureq::config::IpFamily::Any, None),
            format!("{url}{bust}_phoecord={}", random_token()),
            CURL_LIKE,
        ));
        if let Some(proxy) = ureq::Proxy::try_from_env() {
            attempts.push((
                fresh(ureq::config::IpFamily::Any, Some(proxy)),
                url.to_string(),
                JSON,
            ));
        }
        attempts
    }
}

/// Who answered, from the headers that say so: a real Cloudflare answer carries
/// `cf-ray`, an interceptor's empty 200 usually does not, and that difference is
/// the whole diagnosis when the body is empty.
fn answered_by(headers: &ureq::http::HeaderMap) -> String {
    let mut parts = Vec::new();
    for name in ["server", "cf-ray", "content-type", "transfer-encoding"] {
        if let Some(value) = headers.get(name).and_then(|v| v.to_str().ok()) {
            parts.push(format!("{name}: {value}"));
        }
    }
    if parts.is_empty() {
        "no server headers".into()
    } else {
        parts.join(", ")
    }
}

/// The host of an `https://` URL with no user, port or odd characters, lower-cased.
fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let (host, _) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    (!host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && !host.contains("..")
        && url
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'\\' && b != b'@'))
    .then_some(host)
}

/// Whether `host` is Discord's own: `discord.com` and its subdomains, and the download
/// hosts a package may come from ([`supported::url_allowed`]'s).
fn discord_host(host: &str) -> bool {
    host == "discord.com"
        || host.ends_with(".discord.com")
        || host == "dl.discordapp.net"
        || host == "dl2.discordapp.net"
        || host.ends_with(".dl.discordapp.net")
        || host.ends_with(".dl2.discordapp.net")
}

/// Whether a request that started at `first` may be redirected to `next`. Discord's manifest
/// may only ever land on Discord's own hosts; the compiled-in manifest URL
/// ([`supported::MANIFEST_URL`], GitHub raw) may only stay on that one host. Anything else is
/// not fetched at all.
fn redirect_allowed(first: &str, next: &str) -> bool {
    let (Some(first_host), Some(next_host)) = (https_host(first), https_host(next)) else {
        return false;
    };
    if discord_host(&first_host) {
        discord_host(&next_host)
    } else {
        first_host == "raw.githubusercontent.com" && next_host == first_host
    }
}

/// `location` (a redirect's `Location`) resolved against `url`; only an absolute `https://`
/// URL or an absolute path is taken.
fn resolve_redirect(url: &str, location: &str) -> Option<String> {
    let location = location.trim();
    if location.starts_with("https://") {
        return Some(location.to_string());
    }
    if let Some(path) = location.strip_prefix('/') {
        if path.starts_with('/') {
            return None;
        }
        let host = https_host(url)?;
        return Some(format!("https://{host}/{path}"));
    }
    None
}

/// The first bytes of a body, for an error message: printable, one line, short.
/// A manifest answer that is not JSON (an empty body, an interceptor's page) is
/// undiagnosable from the parse error alone.
fn body_snippet(body: &[u8]) -> String {
    let mut out = String::new();
    for ch in String::from_utf8_lossy(&body[..body.len().min(120)]).chars() {
        if out.chars().count() >= 120 {
            break;
        }
        out.push(if ch.is_control() { ' ' } else { ch });
    }
    let out = out.trim().to_string();
    if out.is_empty() {
        "(empty)".into()
    } else {
        out
    }
}

impl HttpRange {
    /// One step of [`HttpRange::get_attempts`]: one request (redirects followed
    /// by hand, at most five, each hop checked against `redirect_allowed`, so a
    /// manifest answer can never send the fetch to another host). An empty 200,
    /// a 429/5xx or a cut connection is an error here; the next step of the
    /// ladder is the retry, in a different shape.
    fn get_with(
        agent: &ureq::Agent,
        url: &str,
        limit: u64,
        headers: &[(&str, &str)],
    ) -> Result<Vec<u8>> {
        let mut current = url.to_string();
        let mut hops = 0;
        loop {
            let mut request = agent.get(&current);
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let mut resp = request
                .call()
                .map_err(|e| net(format!("{current}: {}", crate::update::describe(&e))))?;
            let status = resp.status().as_u16();
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                hops += 1;
                if hops > 5 {
                    bail!("{url}: too many redirects");
                }
                let location = resp
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| net(format!("{current}: a redirect with no Location")))?;
                let next = resolve_redirect(&current, location)
                    .filter(|next| redirect_allowed(url, next))
                    .ok_or_else(|| net(format!("{current}: refused a redirect to {location}")))?;
                current = next;
                continue;
            }
            let who = answered_by(resp.headers());
            let body = resp
                .body_mut()
                .with_config()
                .limit(limit)
                .read_to_vec()
                .map_err(|e| net(format!("{current}: {}", crate::update::describe(&e))))?;
            if status == 200 && !body.is_empty() {
                return Ok(body);
            }
            return Err(net(if status == 200 {
                format!("{current}: the server answered 200 with an empty body ({who})")
            } else {
                format!(
                    "{current}: the server answered {status}: {} ({who})",
                    body_snippet(&body)
                )
            }));
        }
    }

    fn range_with(agent: &ureq::Agent, url: &str, start: u64, end: u64) -> Result<Vec<u8>> {
        let mut resp = agent
            .get(url)
            .header("Range", format!("bytes={start}-{end}"))
            .call()
            .map_err(|e| net(crate::update::describe(&e)))?;
        // A server that ignores the range would send the whole file.
        if resp.status().as_u16() != 206 {
            bail!("the server answered {} to a range request", resp.status());
        }
        // And a 206 for some other range would splice the wrong bytes into the
        // package: the answer must start where the request did.
        let range_start = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().strip_prefix("bytes "))
            .and_then(|v| v.split('-').next())
            .and_then(|v| v.trim().parse::<u64>().ok());
        if range_start != Some(start) {
            bail!("the server answered a range request from {start} with another range");
        }
        resp.body_mut()
            .with_config()
            .limit(end - start + 1)
            .read_to_vec()
            .map_err(|e| net(e.to_string()))
    }

    fn size_with(agent: &ureq::Agent, url: &str) -> Result<u64> {
        let resp = agent
            .head(url)
            .call()
            .map_err(|e| net(format!("{url}: {}", crate::update::describe(&e))))?;
        if resp.status().as_u16() != 200 {
            bail!("{url}: the server answered {} to a HEAD", resp.status());
        }
        resp.headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok())
            .ok_or_else(|| anyhow!("{url}: no Content-Length"))
    }
}

impl Http for HttpRange {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        if !redirect_allowed(url, url) {
            bail!("not a manifest host: {url}");
        }
        let mut last = None;
        for (step, (agent, attempt_url, headers)) in
            HttpRange::get_attempts(url).into_iter().enumerate()
        {
            if step > 0 {
                std::thread::sleep(Duration::from_millis(300));
            }
            match HttpRange::get_with(&agent, &attempt_url, limit, headers) {
                Ok(body) => return Ok(body),
                Err(e) => last = Some(e),
            }
        }
        Err(last.expect("at least the direct attempt"))
    }

    fn range(&self, url: &str, start: u64, end: u64) -> Result<Vec<u8>> {
        if end < start {
            bail!("a range that ends before it starts: {start}-{end}");
        }
        if !supported::url_allowed(url) {
            bail!("not Discord's download host: {url}");
        }
        let mut last = None;
        for agent in HttpRange::agents() {
            match HttpRange::range_with(&agent, url, start, end) {
                Ok(bytes) => return Ok(bytes),
                Err(e) => last = Some(e),
            }
        }
        Err(last.expect("at least the direct agent"))
    }

    fn size(&self, url: &str) -> Result<u64> {
        if !supported::url_allowed(url) {
            bail!("not Discord's download host: {url}");
        }
        let mut last = None;
        for agent in HttpRange::agents() {
            match HttpRange::size_with(&agent, url) {
                Ok(size) => return Ok(size),
                Err(e) => last = Some(e),
            }
        }
        Err(last.expect("at least the direct agent"))
    }
}

/// One of Discord's release channels, as its Phoenix manifest API names them (2.4.30).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Release {
    Stable,
    Ptb,
    Canary,
    Development,
}

impl Release {
    /// In the order the app lists them.
    pub const ALL: [Release; 4] = [
        Release::Stable,
        Release::Ptb,
        Release::Canary,
        Release::Development,
    ];

    /// The `channel` parameter of the manifest API.
    #[must_use]
    pub const fn api_name(self) -> &'static str {
        match self {
            Release::Stable => "stable",
            Release::Ptb => "ptb",
            Release::Canary => "canary",
            Release::Development => "development",
        }
    }
}

/// The `platform` parameter of Discord's manifest API: its name for an operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Win,
    Linux,
    Osx,
}

impl Platform {
    /// The OS PhoeCord runs on.
    #[must_use]
    pub const fn current() -> Platform {
        if cfg!(windows) {
            Platform::Win
        } else if cfg!(target_os = "macos") {
            Platform::Osx
        } else {
            Platform::Linux
        }
    }

    /// The `platform` value of the manifest API.
    #[must_use]
    pub const fn api_name(self) -> &'static str {
        match self {
            Platform::Win => "win",
            Platform::Linux => "linux",
            Platform::Osx => "osx",
        }
    }
}

/// Discord's own manifest of the newest Phoenix on `release` for this system's OS and CPU, the one
/// its installer reads (the reference mod installer reads it too).
#[must_use]
pub fn latest_url(release: Release) -> String {
    latest_url_for(release, Platform::current())
}

/// [`latest_url`] for another `platform` (the CPU is this system's).
#[must_use]
pub fn latest_url_for(release: Release, platform: Platform) -> String {
    let arch = if std::env::consts::ARCH == "aarch64" {
        "arm64"
    } else {
        "x64"
    };
    format!(
        "https://discord.com/api/updates/distributions/phoenix/manifests/latest?channel={}&platform={}&arch={arch}",
        release.api_name(),
        platform.api_name()
    )
}

/// The newest Phoenix package on `release`, checked like a `discord.json` entry. Its version is
/// the host version (`2.0.101081`), which the client's file version repeats.
pub fn latest(http: &dyn Http, release: Release) -> Result<Distro> {
    #[derive(serde::Deserialize)]
    struct Full {
        host_version: Vec<u32>,
        url: String,
        package_sha256: String,
    }
    #[derive(serde::Deserialize)]
    struct Latest {
        full: Full,
    }
    let url = latest_url(release);
    // A non-JSON answer (empty, an interceptor's page) is asked again before
    // giving up, and the error names what actually came back.
    let mut latest = None;
    let mut last = String::new();
    for attempt in 0..RETRIES {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(500 * u64::from(attempt)));
        }
        let body = http.get(&url, supported::MAX_MANIFEST)?;
        match serde_json::from_slice::<Latest>(&body) {
            Ok(parsed) => {
                latest = Some(parsed);
                break;
            }
            Err(e) => {
                last = format!("{url}: {e} ({} bytes: {})", body.len(), body_snippet(&body));
            }
        }
    }
    let latest = latest.ok_or_else(|| net(last))?;
    if latest.full.host_version.is_empty() || latest.full.host_version.len() > 8 {
        bail!("{url}: an implausible host version");
    }
    let version = latest
        .full
        .host_version
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(".");
    let size = http.size(&latest.full.url)?;
    let distro = Distro {
        version,
        url: latest.full.url,
        sha256: latest.full.package_sha256.to_ascii_lowercase(),
        size,
    };
    distro.check().map_err(|e| anyhow!("{e}"))?;
    Ok(distro)
}

/// Whether two dotted versions name one build: `2.0.101081` and `2.0.101081.0` do.
#[must_use]
pub fn same_build(a: &str, b: &str) -> bool {
    let trim = |v: &str| {
        let mut p = supported::parts(v)?;
        while p.len() > 1 && p.last() == Some(&0) {
            p.pop();
        }
        Some(p)
    };
    matches!((trim(a), trim(b)), (Some(a), Some(b)) if a == b)
}

/// Marks the staged `version` as picked by the user (2.4.30): [`apply`] then installs it even
/// over a newer build, so the supported build can be gone back to. The record lives outside
/// the staging folder and is bound to the staged build's verified marker, so a `.chosen`
/// file planted in staging (the old mark, no longer honoured) or a different package staged
/// under the same version cannot borrow the pick.
pub fn mark_chosen(data_dir: &Path, version: &str) -> io::Result<()> {
    if supported::parts(version).is_none() {
        return Err(io::Error::other(format!("not a version: {version}")));
    }
    let (_, raw) = read_marker(data_dir, version).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("Discord {version} is not staged and verified"),
        )
    })?;
    let bound = hex(&Sha256::digest(raw.as_bytes()));
    write_atomic(
        &chosen_marker(data_dir, version),
        format!("{version}\n{bound}\n").as_bytes(),
    )
}

/// Where the user's pick of `version` is recorded: beside the staging folder, not in it.
fn chosen_marker(data_dir: &Path, version: &str) -> PathBuf {
    data_dir.join(format!("{CHOSEN_PREFIX}{version}"))
}

/// The old pick mark inside the staging folder. It is never honoured any more (anyone who
/// could write into staging could forge a downgrade with it); it is only cleaned up.
fn legacy_chosen_marker(data_dir: &Path, version: &str) -> PathBuf {
    staging_dir(data_dir).join(format!("{version}.chosen"))
}

/// Whether `version` is the build the user picked, bound to the marker of the build staged
/// now ([`mark_chosen`]).
fn is_chosen(data_dir: &Path, version: &str) -> bool {
    if supported::parts(version).is_none() {
        return false;
    }
    let Some(text) = read_regular_string(&chosen_marker(data_dir, version)) else {
        return false;
    };
    let mut lines = text.lines();
    let (Some(named), Some(bound)) = (lines.next(), lines.next()) else {
        return false;
    };
    named == version
        && read_marker(data_dir, version)
            .is_some_and(|(_, raw)| hex(&Sha256::digest(raw.as_bytes())) == bound.trim())
}

/// The files Phoenix 0.1.0.x reads from `%LOCALAPPDATA%\DiscordPhoenix` that 2.0.x moves to
/// `%APPDATA%\DiscordPhoenix` on its first start.
const MOVED_FILES: [&str; 2] = ["accounts.json", "session.json"];
/// What 2.0.x leaves in the local folder once it moved them.
const MOVED_MARK: &str = ".roaming-moved";
/// 0.1.0.x's UI and voice preferences (zoom, sidebar width, volume, …) in the local folder, and
/// where 2.0.x moves the keys it takes (live, 2026-12-09).
const LOCAL_PREFS: &str = "device_prefs.json";
const ROAMING_PREFS: &str = "roaming_prefs.json";

/// Puts back what a Discord 2.0.x build moved out of Phoenix's local data folder (2.4.30).
///
/// On its first start 2.0.x moves `accounts.json` and `session.json` from
/// `%LOCALAPPDATA%\DiscordPhoenix` (`local`) to `%APPDATA%\DiscordPhoenix` (`roaming`) and marks
/// `local` with `.roaming-moved`; 0.1.0.2498 then finds no account and starts signed out (live,
/// 2026-12-09). Before an older build starts, each moved file missing in `local` is copied back
/// from `roaming` (the roaming copy stays, for 2.0.x). Returns the files put back.
pub fn restore_moved_data(local: &Path, roaming: &Path) -> io::Result<Vec<String>> {
    let moved = local.join(MOVED_MARK).is_file();
    let mut restored = Vec::new();
    for name in MOVED_FILES {
        let (here, there) = (local.join(name), roaming.join(name));
        // A link is never read through or taken for the restored file: what it
        // points at is not Discord's account file, and an endless target would
        // fill the disk.
        let there_meta = fs::symlink_metadata(&there);
        if here.is_file()
            || !there_meta
                .as_ref()
                .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink() && m.len() <= 64 << 20)
        {
            continue;
        }
        // Without the mark only the accounts file says it was moved; a lone session file is
        // left alone.
        if !moved && name != MOVED_FILES[0] {
            continue;
        }
        fs::create_dir_all(local)?;
        // Copy beside the target and rename into place: a crash mid-copy must not leave a
        // truncated file that every later run takes for the restored one.
        let tmp = local.join(format!(".{name}.phoecord-tmp-{}", random_token()));
        let copied = (|| -> io::Result<()> {
            let mut from = File::open(&there)?.take((64 << 20) + 1);
            let mut to = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            if io::copy(&mut from, &mut to)? > 64 << 20 {
                return Err(io::Error::other(
                    "the moved account file is implausibly large",
                ));
            }
            to.sync_all()?;
            drop(to);
            if is_symlink(&here) {
                fs::remove_file(&here)?;
            }
            fs::rename(&tmp, &here)
        })();
        if copied.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        copied?;
        restored.push(name.to_string());
    }
    let keys = merge_moved_prefs(&local.join(LOCAL_PREFS), &roaming.join(ROAMING_PREFS))?;
    if keys > 0 {
        restored.push(format!("{LOCAL_PREFS} ({keys} settings)"));
    }
    Ok(restored)
}

/// Copies each top-level key of the roaming preferences that the local ones lack back into the
/// local file, never overwriting a key the local file has: the zoom, sidebar width and voice
/// settings 2.0.x moved out. Returns how many keys went back; a file that is not a JSON object is
/// left alone.
fn merge_moved_prefs(local: &Path, roaming: &Path) -> io::Result<usize> {
    let Some(bytes) = read_regular(roaming) else {
        return Ok(0);
    };
    let Ok(serde_json::Value::Object(moved)) = serde_json::from_slice(&bytes) else {
        return Ok(0);
    };
    let mut prefs = match read_regular(local) {
        Some(b) => match serde_json::from_slice(&b) {
            Ok(serde_json::Value::Object(map)) => map,
            _ => return Ok(0),
        },
        // Missing (or a link, or implausibly large): start from nothing only
        // when it is really not there; anything else is left alone.
        None if fs::symlink_metadata(local).is_err() => serde_json::Map::new(),
        None => return Ok(0),
    };
    let mut added = 0;
    for (key, value) in moved {
        if !prefs.contains_key(&key) {
            prefs.insert(key, value);
            added += 1;
        }
    }
    if added > 0 {
        let text = serde_json::to_vec_pretty(&serde_json::Value::Object(prefs))
            .map_err(io::Error::other)?;
        // `local` is the preferences file itself; `write_atomic` puts a random
        // `create_new` file beside it and renames it over, never through a symlink.
        write_atomic(local, &text)?;
    }
    Ok(added)
}

/// Whether `version` is a Phoenix 0.x build, which keeps its account in the local data folder.
#[must_use]
pub fn keeps_local_data(version: &str) -> bool {
    supported::parts(version).is_some_and(|p| p.first() == Some(&0))
}

/// Where builds kept beside the installed one live (2.4.30), under Phoenix's own folder:
/// `%LOCALAPPDATA%\DiscordPhoenix\phoecord-builds\<version>`. The path keeps the
/// `DiscordPhoenix` component, by which the loader knows a Phoenix client.
pub const BESIDE_DIR: &str = "phoecord-builds";

/// The folder of builds beside `app` (`…\DiscordPhoenixpp`).
#[must_use]
pub fn beside_root(app: &Path) -> PathBuf {
    app.parent().unwrap_or(app).join(BESIDE_DIR)
}

/// Moves the staged build next to `app` instead of into it (2.4.30): the installed build stays
/// as it is, and the launcher starts either. Returns the build's version and folder. The
/// staged build is re-verified against its marker (executable and whole-tree hashes) and
/// against the version floor before anything moves.
pub fn install_beside(data_dir: &Path, app: &Path) -> Result<Option<(String, PathBuf)>> {
    let _staging = staging_lock(data_dir)?;
    let _beside = beside_lock(app)?;
    let Some((version, staged)) = staged(data_dir) else {
        return Ok(None);
    };
    let marker = verify_staged(data_dir, &version, &staged).map_err(|e| anyhow!(e))?;
    check_floor(app, marker.channel, &version, is_chosen(data_dir, &version))
        .map_err(|e| anyhow!(e))?;
    let root = beside_root(app);
    fs::create_dir_all(&root)?;
    if is_symlink(&root) {
        bail!(
            "{} is a symbolic link, not the builds folder",
            root.display()
        );
    }
    let dest = root.join(&version);
    recover_beside_backup(&dest, &root, &version);
    if dest == staged {
        // The staging folder is the beside folder (a data folder pointed there): already in place,
        // and removing the staged build would remove the installed one.
        raise_floor(app, marker.channel, &version);
        return Ok(Some((version, dest)));
    }
    if dest.exists() && client(&dest).as_deref().is_some_and(in_use) {
        bail!("Discord {version} is running from {}", dest.display());
    }
    // On the target's drive before anything there is touched: a copy that fails changes nothing.
    let near = near(&staged, &root)?;
    let moved = if near == staged {
        Ok(())
    } else {
        verify_tree(&near, &marker).map_err(|e| anyhow!(e))
    }
    .and_then(|()| move_beside(&near, &dest, &root, &version));
    if moved.is_err() && near != staged {
        let _ = remove_any(&near);
    }
    moved?;
    raise_floor(app, marker.channel, &version);
    forget_staged(data_dir, &version);
    Ok(Some((version, dest)))
}

/// Puts back what a [`move_beside`] cut off by a crash left aside: the old build itself when
/// the new one never landed, else its data, merged into the build that did.
fn recover_beside_backup(dest: &Path, root: &Path, version: &str) {
    let parent = root.parent().unwrap_or(root);
    let prefix = format!(".phoecord-backup-{version}");
    for entry in fs::read_dir(parent).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = name == prefix
            || name.strip_prefix(&prefix).is_some_and(|rest| {
                rest.strip_prefix('-').is_some_and(|tail| {
                    !tail.is_empty() && tail.chars().all(|c| c.is_ascii_alphanumeric())
                })
            });
        // A symlink is never taken for a backup folder.
        if !ours || !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let backup = entry.path();
        if fs::symlink_metadata(dest).is_err() && fs::rename(&backup, dest).is_ok() {
            continue;
        }
        let old_data = backup.join("data");
        let real_data = fs::symlink_metadata(&old_data)
            .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink());
        if real_data && fs::symlink_metadata(dest.join("data")).is_err() {
            let _ = fs::rename(&old_data, dest.join("data"));
        }
        if !real_data && fs::symlink_metadata(&old_data).is_err() {
            let _ = fs::remove_dir_all(&backup);
        }
    }
}

/// Moves `near` to `dest`, replacing the build already there without losing it first: the old
/// folder is renamed aside (outside `root`, so it is never listed as a build) and put back if
/// the move in fails. Data the old build kept in its own folder moves into the new one.
fn move_beside(near: &Path, dest: &Path, root: &Path, version: &str) -> Result<()> {
    let parent = root.parent().unwrap_or(root);
    let backup = parent.join(format!(".phoecord-backup-{version}-{}", random_token()));
    let aside = if fs::symlink_metadata(dest).is_ok() {
        fs::rename(dest, &backup).with_context(|| format!("moving {} aside", dest.display()))?;
        Some(backup)
    } else {
        None
    };
    if let Err(e) = rename_held(near, dest) {
        if let Some(backup) = &aside {
            let _ = fs::rename(backup, dest);
        }
        return Err(e).with_context(|| format!("moving {} to {}", near.display(), dest.display()));
    }
    if let Some(backup) = aside {
        // The old build's own data is the user's, not the build's: keep it with the new folder.
        // A `data` symlink is not followed or moved; the backup is kept and said so.
        let old_data = backup.join("data");
        if fs::symlink_metadata(&old_data).is_ok() {
            let real = fs::symlink_metadata(&old_data)
                .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink());
            let kept = if fs::symlink_metadata(dest.join("data")).is_ok() {
                dest.join("data.phoecord-old")
            } else {
                dest.join("data")
            };
            if !real || fs::symlink_metadata(&kept).is_ok() || fs::rename(&old_data, &kept).is_err()
            {
                bail!(
                    "Discord {version} is installed, but its data could not be moved from {}",
                    backup.display()
                );
            }
        }
        let _ = remove_any(&backup);
    }
    Ok(())
}

/// A staged build copied beside `phoecord-builds` when it was staged on another drive gets a
/// randomly named folder with this prefix. Not in `phoecord-builds`: everything there with a
/// client in it is a build to start.
const INCOMING: &str = "phoecord-incoming";

/// `staged` in a place from which a rename reaches `target`: itself on the same drive (the usual
/// case), else a copy in a random [`INCOMING`] folder beside `target`. `target`'s parent must
/// exist. A copy that fails (a full disk) is removed again, and `staged` stays for the next try.
pub(crate) fn near(staged: &Path, target: &Path) -> Result<PathBuf> {
    let parent = target.parent().unwrap_or(target);
    if same_drive(staged, parent) {
        return Ok(staged.to_path_buf());
    }
    copy_near(staged, parent)
}

fn copy_near(staged: &Path, parent: &Path) -> Result<PathBuf> {
    fs::create_dir_all(parent)?;
    for _ in 0..16 {
        let copy = parent.join(format!("{INCOMING}-{}", random_token()));
        match fs::create_dir(&copy) {
            Ok(()) => {
                if let Err(e) = copy_tree(staged, &copy) {
                    let _ = remove_any(&copy);
                    return Err(e).with_context(|| {
                        format!("copying {} to {}", staged.display(), parent.display())
                    });
                }
                return Ok(copy);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("no free incoming folder beside {}", parent.display())
}

/// Whether a rename works from beside `staged` to `dir`, tried with an empty file created
/// with `create_new` under a random name. `true` when it cannot be tried: the real rename
/// then says what is wrong.
fn same_drive(staged: &Path, dir: &Path) -> bool {
    let name = format!(".phoecord-probe-{}", random_token());
    let (from, to) = (staged.with_file_name(&name), dir.join(&name));
    if OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&from)
        .is_err()
    {
        return true;
    }
    let r = fs::rename(&from, &to);
    let _ = fs::remove_file(&from);
    let _ = fs::remove_file(&to);
    !r.is_err_and(|e| e.kind() == io::ErrorKind::CrossesDevices)
}

/// Copies the folder `from` into the existing folder `to`. Links are refused, never copied
/// or followed: a staged build holds none, so one appearing means it was tampered with.
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    // A staged build is bounded by the unpack caps; a copy that meets more
    // than that was tampered with, and copying it whole could fill the disk.
    let mut budget = (MAX_FILES, MAX_UNPACKED);
    copy_tree_inner(from, to, 0, &mut budget)
}

fn copy_tree_inner(
    from: &Path,
    to: &Path,
    depth: usize,
    budget: &mut (usize, u64),
) -> io::Result<()> {
    if depth > 64 {
        return Err(io::Error::other(
            "the staged build is nested implausibly deep",
        ));
    }
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (src, dest) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(io::Error::other(format!(
                "{} is a symbolic link",
                src.display()
            )));
        }
        if kind.is_dir() {
            fs::create_dir(&dest)?;
            copy_tree_inner(&src, &dest, depth + 1, budget)?;
            continue;
        }
        if !kind.is_file() {
            return Err(io::Error::other(format!(
                "{} is not a regular file",
                src.display()
            )));
        }
        budget.0 = budget
            .0
            .checked_sub(1)
            .ok_or_else(|| io::Error::other("the staged build holds implausibly many files"))?;
        let size = fs::metadata(&src)?.len();
        budget.1 = budget
            .1
            .checked_sub(size)
            .ok_or_else(|| io::Error::other("the staged build is implausibly large"))?;
        let mut input = File::open(&src)?.take(size + 1);
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)?;
        if io::copy(&mut input, &mut output)? > size {
            return Err(io::Error::other("a staged file grew while it was copied"));
        }
        // The mode the package carried, without setuid/setgid/sticky bits a
        // tampered tree could plant, and always owner-readable so the copy
        // can be verified and removed again.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&src)?.permissions().mode();
            output.set_permissions(fs::Permissions::from_mode((mode & 0o755) | 0o400))?;
        }
        #[cfg(not(unix))]
        output.set_permissions(fs::metadata(&src)?.permissions())?;
    }
    Ok(())
}

/// Next to a staged build: what [`stage`] verified about it, written once it is whole. A
/// staged build without this marker, or one that no longer matches it, is never installed:
/// it is staged again from the checked package instead. Markers from before the hashes were
/// recorded do not parse as this and are treated the same way.
fn verified_marker(data_dir: &Path, version: &str) -> PathBuf {
    staging_dir(data_dir).join(format!("{version}.sha256"))
}

/// What a verified marker records: the package it was unpacked from, how many files it holds
/// and their total size, the client's path inside the build and its SHA-256, a digest of the
/// whole tree (every folder, file and link target), and its release channel.
#[derive(Clone, Debug)]
struct Marker {
    package_sha256: String,
    count: usize,
    bytes: u64,
    exe_rel: PathBuf,
    exe_sha256: String,
    tree_sha256: String,
    channel: Option<Release>,
}

fn release_named(name: &str) -> Option<Release> {
    Release::ALL
        .into_iter()
        .find(|release| release.api_name() == name)
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn marker_text(marker: &Marker) -> String {
    format!(
        "{}\n{}\n{}\n{}\t{}\n{}\n{}\n",
        marker.package_sha256,
        marker.count,
        marker.bytes,
        marker.exe_rel.to_string_lossy().replace('\\', "/"),
        marker.exe_sha256,
        marker.tree_sha256,
        marker.channel.map_or("-", Release::api_name),
    )
}

fn parse_marker(text: &str) -> Option<Marker> {
    let lines: Vec<&str> = text.lines().collect();
    let [package, count, bytes, exe, tree, channel] = lines.as_slice() else {
        return None;
    };
    let (exe_rel, exe_sha256) = exe.split_once('\t')?;
    let exe_rel = PathBuf::from(exe_rel);
    let plain = !exe_rel.as_os_str().is_empty()
        && exe_rel
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
    if !is_sha256(package)
        || !is_sha256(exe_sha256)
        || !is_sha256(tree)
        || !plain
        || (*channel != "-" && release_named(channel).is_none())
    {
        return None;
    }
    Some(Marker {
        package_sha256: package.to_ascii_lowercase(),
        count: count.trim().parse().ok()?,
        bytes: bytes.trim().parse().ok()?,
        exe_rel,
        exe_sha256: exe_sha256.to_ascii_lowercase(),
        tree_sha256: tree.to_ascii_lowercase(),
        channel: release_named(channel),
    })
}

/// The marker beside the staged `version` and its exact text, when it is a regular file
/// that parses. A symlink marker is not read.
fn read_marker(data_dir: &Path, version: &str) -> Option<(Marker, String)> {
    let raw = read_regular_string(&verified_marker(data_dir, version))?;
    Some((parse_marker(&raw)?, raw))
}

/// Next to a staged build: the hash of a package that proved broken (it would not unpack, or
/// held no client). The package's hash was checked before it was unpacked, so the same hash is
/// broken every time; remembering it stops every launch downloading hundreds of MB again to
/// find the same thing. A fixed package has another hash and is tried.
fn bad_marker(data_dir: &Path, version: &str) -> PathBuf {
    staging_dir(data_dir).join(format!("{version}.bad"))
}

/// `(files, bytes)` under `dir`, links counted by their own size; `None` when it cannot be read.
fn tree_measure(dir: &Path) -> Option<(usize, u64)> {
    let mut files = Vec::new();
    walk(dir, Path::new(""), &mut files).ok()?;
    let bytes = files
        .iter()
        .map(|rel| fs::symlink_metadata(dir.join(rel)).map(|m| m.len()))
        .collect::<io::Result<Vec<_>>>()
        .ok()?
        .into_iter()
        .fold(0u64, u64::saturating_add);
    Some((files.len(), bytes))
}

/// A digest of everything under `dir`: each folder, each file's path, size and bytes, and
/// each link's target, in sorted order. Adding, removing or changing anything changes it.
/// One pass also measures the tree (file count and bytes, as [`tree_measure`]) and hashes
/// `exe_rel` on its own, so staging and re-verifying read every byte once, not three times.
fn tree_digest_measure(
    dir: &Path,
    exe_rel: Option<&Path>,
) -> io::Result<(String, usize, u64, Option<String>)> {
    let (mut files, mut dirs) = (Vec::new(), Vec::new());
    walk_all(dir, Path::new(""), &mut files, &mut dirs)?;
    files.sort();
    dirs.sort();
    let mut hash = Sha256::new();
    for rel in &dirs {
        hash.update(b"dir\0");
        hash.update(rel.to_string_lossy().as_bytes());
        hash.update(b"\0");
    }
    let mut bytes = 0u64;
    let mut exe_sha256 = None;
    for rel in &files {
        let path = dir.join(rel);
        let meta = fs::symlink_metadata(&path)?;
        bytes = bytes.saturating_add(meta.len());
        if meta.file_type().is_symlink() {
            hash.update(b"link\0");
            hash.update(rel.to_string_lossy().as_bytes());
            hash.update(b"\0");
            hash.update(fs::read_link(&path)?.to_string_lossy().as_bytes());
            hash.update(b"\0");
        } else if meta.is_file() {
            hash.update(b"file\0");
            hash.update(rel.to_string_lossy().as_bytes());
            hash.update(b"\0");
            hash.update(meta.len().to_le_bytes());
            let mut exe_hash = (exe_rel == Some(rel.as_path())).then(Sha256::new);
            let mut file = File::open(&path)?;
            let mut buf = vec![0u8; 1 << 20];
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
                if let Some(h) = &mut exe_hash {
                    h.update(&buf[..n]);
                }
            }
            if let Some(h) = exe_hash {
                exe_sha256 = Some(hex(&h.finalize()));
            }
        } else {
            return Err(io::Error::other(format!(
                "{} is not a regular file",
                path.display()
            )));
        }
    }
    Ok((hex(&hash.finalize()), files.len(), bytes, exe_sha256))
}

/// Whether the marker beside the staged `version` still describes the folder's file count
/// and size. No marker, or one that does not parse, is not a whole staged build.
fn staged_whole(data_dir: &Path, version: &str, dir: &Path) -> bool {
    read_marker(data_dir, version)
        .is_some_and(|(marker, _)| tree_measure(dir) == Some((marker.count, marker.bytes)))
}

/// What `discord-packaging.json` in `dir` says: its channel, version and runtime executable.
fn packaging_info(dir: &Path) -> (Option<Release>, Option<String>, Option<String>) {
    let Some(bytes) = read_regular(&dir.join(PACKAGING)) else {
        return (None, None, None);
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return (None, None, None);
    };
    let channel = json
        .get("channel")
        .and_then(serde_json::Value::as_str)
        .and_then(release_named);
    let version = match json.get("version") {
        Some(serde_json::Value::String(text)) => Some(text.clone()),
        Some(serde_json::Value::Number(number)) => number.as_u64().map(|n| n.to_string()),
        Some(serde_json::Value::Array(parts)) => parts
            .iter()
            .map(|part| part.as_u64().map(|n| n.to_string()))
            .collect::<Option<Vec<_>>>()
            .map(|parts| parts.join(".")),
        _ => None,
    };
    let runtime = json
        .get("runtime_executable")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    (channel, version, runtime)
}

/// The channel an executable or bundle name names, when it names one. The Linux
/// `bin/discord-phoenix` names none; its packaging file does.
fn channel_of_name(name: &str) -> Option<Release> {
    let stem = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".app"))
        .unwrap_or(name);
    match stem.replace(' ', "").to_ascii_lowercase().as_str() {
        "discord" => Some(Release::Stable),
        "discordcanary" => Some(Release::Canary),
        "discordptb" => Some(Release::Ptb),
        "discorddevelopment" => Some(Release::Development),
        _ => None,
    }
}

/// The channel of the build in `dir` whose client is `exe` and whose version is `version`,
/// from its packaging file, executable and bundle names. Names that disagree are an error.
/// A 0.x build is Development whatever its executable is called.
fn actual_channel(dir: &Path, exe: &Path, version: &str) -> Result<Option<Release>, String> {
    let (packaged, _, runtime) = packaging_info(dir);
    let mut found: Vec<Release> = Vec::new();
    let mut note = |channel: Option<Release>| {
        if let Some(channel) = channel
            && !found.contains(&channel)
        {
            found.push(channel);
        }
    };
    // A 0.x build is Development whatever its executable is called (`Discord.exe`): only
    // an explicit packaging channel naming another release disagrees with that.
    if keeps_local_data(version) {
        if packaged.is_some_and(|channel| channel != Release::Development) {
            return Err(format!(
                "the Discord {version} package names another channel than Development"
            ));
        }
        return Ok(Some(Release::Development));
    }
    note(packaged);
    note(runtime.as_deref().and_then(channel_of_name));
    note(
        exe.file_name()
            .and_then(|name| name.to_str())
            .and_then(channel_of_name),
    );
    if let Ok(rel) = exe.strip_prefix(dir) {
        for part in rel.components() {
            note(part.as_os_str().to_str().and_then(channel_of_name));
        }
    }
    match found.as_slice() {
        [] => Ok(None),
        [only] => Ok(Some(*only)),
        _ => Err(format!(
            "the Discord {version} package names more than one channel"
        )),
    }
}

/// The channel a package URL names: its channel subdomain (`canary.dl2.…`) or the channel
/// segment of its path (`/distro/phoenix/canary/…`), when either is there.
fn expected_channel(distro: &Distro) -> Result<Option<Release>, String> {
    let host = https_host(&distro.url).unwrap_or_default();
    let by_host = host.split('.').next().and_then(release_named);
    let mut segments = distro.url.split('/').peekable();
    let mut by_path = None;
    while let Some(segment) = segments.next() {
        if segment == "phoenix" {
            by_path = segments.next().and_then(release_named);
            break;
        }
    }
    match (by_host, by_path) {
        (Some(a), Some(b)) if a != b => Err(format!(
            "the package URL names both {} and {}",
            a.api_name(),
            b.api_name()
        )),
        (a, b) => Ok(a.or(b)),
    }
}

/// The version the build in `dir` itself reports: the executable's file version, the macOS
/// bundle's `CFBundleVersion`, or the packaging file's version. A Linux package's packaging
/// version is only the major number (`2`), which is reported as such.
enum VersionEvidence {
    Full(String),
    Major(u32),
}

fn version_evidence(dir: &Path, exe: &Path) -> Option<VersionEvidence> {
    if let Some(version) = pe_version::file_version(exe)
        .filter(|version| supported::parts(version).is_some_and(|parts| parts.len() >= 2))
    {
        return Some(VersionEvidence::Full(version));
    }
    if let Some(version) =
        mac_bundle_version(exe).filter(|version| supported::parts(version).is_some())
    {
        return Some(VersionEvidence::Full(version));
    }
    let (_, packaged, _) = packaging_info(dir);
    let packaged = packaged?;
    let parts = supported::parts(&packaged)?;
    if parts.len() >= 2 {
        Some(VersionEvidence::Full(packaged))
    } else {
        Some(VersionEvidence::Major(parts[0]))
    }
}

/// Checks the unpacked build in `dir` really is `version` on `expected`'s channel, from the
/// build's own executable, bundle and packaging file. Returns its client and channel. A build
/// that reports another version, another channel, or no version at all is refused: the
/// package hash matching the manifest is not enough on its own. (A Linux package reports
/// only its major version, so there the channel must also be reported and match.)
fn check_identity(
    dir: &Path,
    version: &str,
    expected: Option<Release>,
) -> Result<(PathBuf, Option<Release>), String> {
    let exe =
        client(dir).ok_or_else(|| format!("the Discord {version} package holds no client"))?;
    let channel = actual_channel(dir, &exe, version)?;
    if let (Some(want), Some(got)) = (expected, channel)
        && want != got
    {
        return Err(format!(
            "the Discord {version} package is a {} build, not {}",
            got.api_name(),
            want.api_name()
        ));
    }
    if expected.is_some() && channel.is_none() {
        return Err(format!(
            "the Discord {version} package does not say its channel"
        ));
    }
    match version_evidence(dir, &exe) {
        Some(VersionEvidence::Full(found)) if same_build(&found, version) => {}
        Some(VersionEvidence::Major(major))
            if supported::parts(version).is_some_and(|parts| parts.first() == Some(&major))
                && channel.is_some()
                && expected.is_none_or(|want| channel == Some(want)) => {}
        Some(VersionEvidence::Full(found)) => {
            return Err(format!("the package holds Discord {found}, not {version}"));
        }
        _ => {
            return Err(format!(
                "the Discord {version} package does not report its version"
            ));
        }
    }
    Ok((exe, channel.or(expected)))
}

/// [`check_identity`] for the package `distro` names.
fn check_package_identity(
    dir: &Path,
    distro: &Distro,
) -> Result<(PathBuf, Option<Release>), String> {
    check_identity(dir, &distro.version, expected_channel(distro)?)
}

/// The folder beside `app` that records the highest build of each channel ever installed
/// there, so nothing automatic can go below it again.
fn floor_path(app: &Path) -> PathBuf {
    app.parent().unwrap_or(app).join(VERSION_FLOOR)
}

fn floor_key(channel: Option<Release>) -> &'static str {
    channel.map_or("-", Release::api_name)
}

/// The highest version of `channel` ever installed beside `app`, when one is recorded.
pub(crate) fn version_floor(app: &Path, channel: Option<Release>) -> Option<String> {
    let text = read_regular_string(&floor_path(app))?;
    // Duplicate keys (a hand-edited or half-merged file): the highest wins, so
    // an old line left above a newer one cannot lower the floor.
    text.lines()
        .filter_map(|line| {
            let (key, version) = line.split_once(' ')?;
            (key == floor_key(channel) && supported::parts(version).is_some())
                .then(|| version.to_string())
        })
        .max_by_key(|v| supported::parts(v))
}

/// Records `version` as reached beside `app`, when it is higher than what is recorded.
/// Best effort: the build is already installed when this is called.
pub(crate) fn raise_floor(app: &Path, channel: Option<Release>, version: &str) {
    let Some(parts) = supported::parts(version) else {
        return;
    };
    let mut lines: Vec<(String, String)> = Vec::new();
    if let Some(text) = read_regular_string(&floor_path(app)) {
        for line in text.lines() {
            let Some((key, recorded)) = line.split_once(' ') else {
                continue;
            };
            if supported::parts(recorded).is_none() {
                continue;
            }
            // One line per key, the highest recorded: duplicates collapse.
            match lines.iter_mut().find(|(name, _)| name == key) {
                Some((_, old))
                    if supported::parts(old)
                        .is_some_and(|o| supported::parts(recorded).is_some_and(|n| o < n)) =>
                {
                    *old = recorded.to_string();
                }
                Some(_) => {}
                None => lines.push((key.to_string(), recorded.to_string())),
            }
        }
    }
    let key = floor_key(channel);
    match lines.iter_mut().find(|(name, _)| name == key) {
        Some((_, recorded)) => {
            if supported::parts(recorded).is_some_and(|old| old < parts) {
                *recorded = version.to_string();
            } else {
                return;
            }
        }
        None => lines.push((key.to_string(), version.to_string())),
    }
    lines.sort();
    let text = lines
        .iter()
        .map(|(key, recorded)| format!("{key} {recorded}\n"))
        .collect::<String>();
    let _ = write_atomic(&floor_path(app), text.as_bytes());
}

/// Refuses installing `version` beside `app` when a higher build of its channel was already
/// reached there, unless the user explicitly picked this one ([`mark_chosen`]).
pub(crate) fn check_floor(
    app: &Path,
    channel: Option<Release>,
    version: &str,
    chosen: bool,
) -> Result<(), String> {
    if chosen {
        return Ok(());
    }
    match (version_floor(app, channel), supported::parts(version)) {
        (Some(floor), Some(parts))
            if supported::parts(&floor).is_some_and(|highest| parts < highest) =>
        {
            Err(format!(
                "Discord {version} is below the highest {} build already installed ({floor}); \
                 not installing it without an explicit pick",
                channel.map_or("Phoenix", Release::api_name)
            ))
        }
        _ => Ok(()),
    }
}

/// Whether the tree in `dir` is still exactly what `marker` recorded: file count and size,
/// the client's hash, the whole-tree digest, and no reserved names.
fn verify_tree(dir: &Path, marker: &Marker) -> Result<(), String> {
    let exe = dir.join(&marker.exe_rel);
    if is_symlink(&exe) || !exe.is_file() {
        return Err("the staged build's client is gone".into());
    }
    let mut files = Vec::new();
    walk(dir, Path::new(""), &mut files).map_err(|e| e.to_string())?;
    if let Some(rel) = files.iter().find(|rel| reserved_rel(rel)) {
        return Err(format!(
            "the staged build holds {}, a reserved name",
            rel.display()
        ));
    }
    // One pass over the bytes: count, size, the client's hash and the tree digest.
    let (digest, count, bytes, exe_sha256) =
        tree_digest_measure(dir, Some(&marker.exe_rel)).map_err(|e| e.to_string())?;
    if (count, bytes) != (marker.count, marker.bytes) {
        return Err("the staged build lost or gained files".into());
    }
    if exe_sha256.as_deref() != Some(marker.exe_sha256.as_str()) {
        return Err("the staged build's client changed since it was staged".into());
    }
    if digest != marker.tree_sha256 {
        return Err("the staged build changed since it was staged".into());
    }
    Ok(())
}

/// Re-verifies the staged `version` in `dir` against its marker, its own reported version
/// and channel, just before it is installed. No marker, no install.
fn verify_staged(data_dir: &Path, version: &str, dir: &Path) -> Result<Marker, String> {
    let (marker, _) = read_marker(data_dir, version).ok_or_else(|| {
        format!(
            "the staged Discord {version} build has no verified marker; kept it so it can \
             be staged again"
        )
    })?;
    verify_tree(dir, &marker)
        .map_err(|e| format!("the staged Discord {version} build is not whole: {e}"))?;
    let (exe, channel) = check_identity(dir, version, marker.channel)?;
    let rel = exe
        .strip_prefix(dir)
        .map_err(|_| "the staged build's client is outside it".to_string())?;
    if rel != marker.exe_rel {
        return Err(format!("the staged Discord {version} build's client moved"));
    }
    if channel != marker.channel {
        return Err(format!(
            "the staged Discord {version} build changed channel"
        ));
    }
    Ok(marker)
}

/// Re-verifies a copy of the staged `version` (on the target's drive) against the marker
/// recorded in `data_dir`, before it is moved into place.
pub(crate) fn verify_staged_copy(data_dir: &Path, version: &str, dir: &Path) -> Result<(), String> {
    let (marker, _) = read_marker(data_dir, version)
        .ok_or_else(|| format!("the staged Discord {version} build has no verified marker"))?;
    verify_tree(dir, &marker)?;
    check_identity(dir, version, marker.channel)?;
    Ok(())
}

/// The staged build of `distro`, when an earlier [`stage`] finished it and it still verifies
/// whole against its marker and reports `distro`'s version and channel.
fn staged_before(data_dir: &Path, distro: &Distro) -> Option<PathBuf> {
    let ready = staging_dir(data_dir).join(&distro.version);
    let (marker, _) = read_marker(data_dir, &distro.version)?;
    (marker.package_sha256.eq_ignore_ascii_case(&distro.sha256)
        && verify_staged(data_dir, &distro.version, &ready).is_ok()
        && check_package_identity(&ready, distro).is_ok())
    .then_some(ready)
}

/// The staged `version` went in (or is not wanted): removes what is left of it.
pub(crate) fn forget_staged(data_dir: &Path, version: &str) {
    // The version names a folder to remove whole: anything that is not a
    // dotted version could name a folder outside staging.
    if supported::parts(version).is_none() {
        return;
    }
    let _ = remove_any(&staging_dir(data_dir).join(version));
    let _ = fs::remove_file(chosen_marker(data_dir, version));
    let _ = fs::remove_file(legacy_chosen_marker(data_dir, version));
    let _ = fs::remove_file(verified_marker(data_dir, version));
    let _ = fs::remove_file(bad_marker(data_dir, version));
}

/// The builds beside `app`, `(version, executable)`, newest first; a folder without a client is
/// left out, and so is a symlink posing as a build folder.
#[must_use]
pub fn beside_builds(app: &Path) -> Vec<(String, PathBuf)> {
    let mut found = fs::read_dir(beside_root(app))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|e| {
            let exe = client(&e.path())?;
            // A packaging version that is only a major number (`2`) is no build version;
            // the folder's name is.
            let version = installed_version(&e.path(), &exe)
                .filter(|v| supported::parts(v).is_some_and(|parts| parts.len() >= 2))
                .or_else(|| e.file_name().to_str().map(str::to_string))?;
            Some((version, exe))
        })
        .collect::<Vec<_>>();
    found.sort_by_key(|(v, _)| std::cmp::Reverse(supported::parts(v)));
    found
}

/// The build beside `app` that is `version` (`2.0.101081` matches `2.0.101081.0`).
#[must_use]
pub fn beside_build(app: &Path, version: &str) -> Option<PathBuf> {
    beside_builds(app)
        .into_iter()
        .find(|(v, _)| same_build(v, version))
        .map(|(_, exe)| exe)
}

/// The build folder beside `app` that holds `exe`: the direct child of the beside root on
/// the way to it (a macOS client's executable sits deep inside its bundle).
pub(crate) fn beside_dir_of(app: &Path, exe: &Path) -> Option<PathBuf> {
    let root = beside_root(app);
    let rel = exe.strip_prefix(&root).ok()?;
    let first = rel.components().next()?;
    Some(root.join(first.as_os_str()))
}

/// Removes the build beside `app` that is `version`; refused while it runs, and while
/// another build operation holds the beside lock.
pub fn remove_beside(app: &Path, version: &str) -> Result<()> {
    let _beside = beside_lock(app)?;
    remove_beside_locked(app, version)
}

/// [`remove_beside`] with the beside lock already held (pruning).
pub(crate) fn remove_beside_locked(app: &Path, version: &str) -> Result<()> {
    let Some(exe) = beside_build(app, version) else {
        return Ok(());
    };
    if in_use(&exe) {
        bail!("Discord {version} is running");
    }
    let dir = beside_dir_of(app, &exe).context("the build has no folder")?;
    // Data a build kept in its own folder stays: it moves to the release's (2.4.31). If it
    // could not move, the build stays too: removing the folder would remove the data with it.
    // A `data` symlink is not followed: the build is kept rather than guess where it points.
    if fs::symlink_metadata(dir.join("data")).is_ok() {
        if is_symlink(&dir.join("data")) {
            bail!(
                "Discord {version}'s data is a symbolic link in {}; the build was kept",
                dir.display()
            );
        }
        if dir.join("data").is_dir() {
            let release = crate::phoenix_release::release_of(&exe, version);
            let _ = crate::phoenix_release::data_for(app, release, None, false);
            if dir.join("data").is_dir() {
                bail!(
                    "Discord {version}'s data could not be moved out of {}; the build was kept",
                    dir.display()
                );
            }
        }
    }
    fs::remove_dir_all(&dir).with_context(|| format!("removing {}", dir.display()))
}

/// The manifest from [`supported::MANIFEST_URL`], else the compiled-in one with why.
pub fn manifest(http: &dyn Http) -> (Manifest, Option<String>) {
    let fetched = http
        .get(supported::MANIFEST_URL, supported::MAX_MANIFEST)
        .and_then(|b| Manifest::parse(&b).map_err(Into::into));
    match fetched {
        Ok(m) => (m, None),
        Err(e) => (Manifest::builtin(), Some(format!("{e:#}"))),
    }
}

/// Why a download, a stage or an install stopped.
#[derive(Debug)]
pub enum Error {
    /// The cancel flag was set; the bytes so far are kept for the next try.
    Cancelled,
    /// The manifest's entry was refused.
    Refused(supported::Refused),
    /// The network failed after [`RETRIES`] tries.
    Network(String),
    /// The server sent something else than asked (an empty or too long answer).
    Server(String),
    /// The file is not the package the manifest names. It was deleted.
    HashMismatch,
    /// The disk is full.
    DiskFull,
    /// The package is not a readable brotli tar, or an entry would leave the folder.
    Unpack(String),
    Io(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Cancelled => f.write_str("cancelled"),
            Error::Refused(r) => r.fmt(f),
            Error::Network(e) => write!(f, "network: {e}"),
            Error::Server(e) => write!(f, "server: {e}"),
            Error::HashMismatch => f.write_str("the package's SHA-256 is not the manifest's"),
            Error::DiskFull => f.write_str("the disk is full"),
            Error::Unpack(e) => write!(f, "unpacking: {e}"),
            Error::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        if e.kind() == io::ErrorKind::StorageFull {
            Error::DiskFull
        } else {
            Error::Io(e.to_string())
        }
    }
}

/// Where a staged build goes: `<data>/discord`.
pub fn staging_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(DIR)
}

/// What a running [`stage`] reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Downloading {
        done: u64,
        total: u64,
    },
    /// Downloaded and the hash matched.
    Unpacking,
}

/// The partial downloads of `version` in `dir`: randomly named `.part` files (and the old
/// predictable name, so a download an older PhoeCord left can still resume), regular files
/// only, never symlinks.
fn part_files(dir: &Path, version: &str) -> Vec<(PathBuf, u64)> {
    let prefix = format!("{version}.distro.");
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            let legacy = name == format!("{version}.distro.part");
            let middle = name
                .strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix(".part"))
                .unwrap_or_default();
            let ours =
                legacy || (middle.len() >= 16 && middle.chars().all(|c| c.is_ascii_hexdigit()));
            let meta = fs::symlink_metadata(entry.path()).ok()?;
            (ours && meta.is_file() && !meta.file_type().is_symlink())
                .then(|| (entry.path(), meta.len()))
        })
        .collect()
}

fn new_part_path(dir: &Path, version: &str) -> PathBuf {
    dir.join(format!("{version}.distro.{}.part", random_token()))
}

/// Downloads `distro` into `dir` (resuming a `.part` file there), checks its size and SHA-256 and
/// returns the finished package's path. `retry_wait` is the pause between tries of one range.
/// The partial file has a random name and is created with `create_new`; a symlink planted
/// where it or the finished package would go is never followed.
pub fn download(
    http: &dyn Http,
    distro: &Distro,
    dir: &Path,
    cancel: &AtomicBool,
    retry_wait: Duration,
    progress: &mut dyn FnMut(u64),
) -> Result<PathBuf, Error> {
    distro.check().map_err(Error::Refused)?;
    fs::create_dir_all(dir)?;
    if is_symlink(dir) {
        return Err(Error::Io(format!(
            "{} is a symbolic link, not a download folder",
            dir.display()
        )));
    }
    let done_path = dir.join(format!("{}.distro", distro.version));
    if is_symlink(&done_path) {
        let _ = fs::remove_file(&done_path);
    }
    // A folder (or anything that is not a plain file) where the finished
    // package goes is not ours to remove whole at the end of the download.
    if let Ok(meta) = fs::symlink_metadata(&done_path)
        && !meta.is_file()
    {
        return Err(Error::Io(format!(
            "{} is not a package file",
            done_path.display()
        )));
    }
    // A whole package an earlier run had no room to unpack: checked again below, not fetched again.
    if done_path.is_file() {
        let part = new_part_path(dir, &distro.version);
        fs::rename(&done_path, &part)?;
    }
    let mut parts = part_files(dir, &distro.version);
    parts.sort_by_key(|(_, len)| std::cmp::Reverse(*len));
    let part = match parts.split_first() {
        Some(((part, _), stale)) => {
            for (stale, _) in stale {
                let _ = fs::remove_file(stale);
            }
            part.clone()
        }
        None => new_part_path(dir, &distro.version),
    };
    let mut hash = Sha256::new();
    let mut done = 0u64;
    let mut file = if fs::symlink_metadata(&part).is_ok() {
        if is_symlink(&part) || !part.is_file() {
            return Err(Error::Io(format!(
                "{} is not a partial download",
                part.display()
            )));
        }
        OpenOptions::new().read(true).write(true).open(&part)?
    } else {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&part)?
    };
    let have = file.metadata()?.len();
    if have > distro.size {
        file.set_len(0)?;
    } else if have > 0 {
        // Resume: the bytes already there count towards the hash.
        let mut buf = vec![0u8; 1 << 20];
        let mut r = BufReader::new(&mut file);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            done += n as u64;
        }
    }
    file.seek(SeekFrom::Start(done))?;
    progress(done);
    // Fetch ranges in parallel, write them in order: at most `PARALLEL_RANGES`
    // chunks are in flight or buffered, so memory stays bounded however large
    // the package is, and the file on disk is always the prefix `done` names.
    let total_chunks = distro.size.saturating_sub(done).div_ceil(CHUNK);
    let first = done;
    let fetch = |index: u64| -> Result<Vec<u8>, Error> {
        let start = first + index * CHUNK;
        let end = (start + CHUNK).min(distro.size) - 1;
        let mut chunk = Vec::with_capacity((end - start + 1) as usize);
        while (chunk.len() as u64) < end - start + 1 {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let at = start + chunk.len() as u64;
            let mut tries = 0;
            let piece = loop {
                tries += 1;
                match http.range(&distro.url, at, end) {
                    Ok(c) => break c,
                    Err(e) if tries >= RETRIES => {
                        return Err(Error::Network(format!("{e:#}")));
                    }
                    Err(_) => {
                        if cancel.load(Ordering::Relaxed) {
                            return Err(Error::Cancelled);
                        }
                        std::thread::sleep(retry_wait);
                    }
                }
            };
            if piece.is_empty() || at + piece.len() as u64 > end + 1 {
                return Err(Error::Server(format!("{} bytes at {at}", piece.len())));
            }
            chunk.extend_from_slice(&piece);
        }
        Ok(chunk)
    };
    let mut next_write = 0u64;
    let mut buffered: std::collections::BTreeMap<u64, Vec<u8>> = Default::default();
    let mut failure: Option<Error> = None;
    std::thread::scope(|scope| {
        let (job_tx, job_rx) = std::sync::mpsc::channel::<u64>();
        let job_rx = std::sync::Arc::new(std::sync::Mutex::new(job_rx));
        let (done_tx, done_rx) = std::sync::mpsc::channel::<(u64, Result<Vec<u8>, Error>)>();
        for _ in 0..PARALLEL_RANGES.min(total_chunks) {
            let job_rx = job_rx.clone();
            let done_tx = done_tx.clone();
            let fetch = &fetch;
            scope.spawn(move || {
                loop {
                    let index = {
                        let rx = job_rx.lock().unwrap_or_else(|e| e.into_inner());
                        rx.recv()
                    };
                    let Ok(index) = index else { break };
                    if done_tx.send((index, fetch(index))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(done_tx);
        let mut sent = 0u64;
        let mut received = 0u64;
        while next_write < total_chunks {
            while failure.is_none()
                && sent < total_chunks
                && sent < next_write + PARALLEL_RANGES
                && !cancel.load(Ordering::Relaxed)
            {
                if job_tx.send(sent).is_err() {
                    break;
                }
                sent += 1;
            }
            if cancel.load(Ordering::Relaxed) && failure.is_none() {
                failure = Some(Error::Cancelled);
            }
            if sent == next_write {
                break;
            }
            if failure.is_some() && received >= sent {
                break;
            }
            let Ok((index, result)) = done_rx.recv() else {
                break;
            };
            received += 1;
            match result {
                Ok(chunk) => {
                    buffered.insert(index, chunk);
                }
                Err(e) => {
                    if failure.is_none() {
                        failure = Some(e);
                    }
                }
            }
            // Chunks already fetched are written even when a later one failed or
            // the download was cancelled: they are the prefix the next try resumes
            // from, and throwing them away would only fetch them again.
            while let Some(chunk) = buffered.remove(&next_write) {
                hash.update(&chunk);
                if let Err(e) = file.write_all(&chunk) {
                    if failure.is_none() {
                        failure = Some(e.into());
                    }
                    break;
                }
                done += chunk.len() as u64;
                progress(done);
                next_write += 1;
            }
            if failure.is_some() && received >= sent {
                break;
            }
        }
        drop(job_tx);
    });
    if let Some(e) = failure {
        let _ = file.flush();
        return Err(e);
    }
    file.flush()?;
    file.sync_all()?;
    drop(file);
    if !hex(&hash.finalize()).eq_ignore_ascii_case(&distro.sha256) {
        let _ = fs::remove_file(&part);
        return Err(Error::HashMismatch);
    }
    // Only a file or a link is replaced here, never a folder tree.
    if let Ok(meta) = fs::symlink_metadata(&done_path) {
        if meta.is_dir() && !meta.file_type().is_symlink() {
            return Err(Error::Io(format!(
                "{} is a folder, not a package file",
                done_path.display()
            )));
        }
        fs::remove_file(&done_path)?;
    }
    fs::rename(&part, &done_path)?;
    Ok(done_path)
}

/// Whether one path component is a plain name on every OS: no Windows separator or drive colon
/// hidden inside it (`a\..\b`, `C:x` would be split later), none of the characters Windows
/// forbids, no trailing space or dot, which Windows strips when it opens the path (`.. ` and
/// `.. .` would become `..` there, and `Discord.exe ` would land on `Discord.exe`), and not a
/// Windows device name (`CON`, `com1.txt`, …), which Windows opens as the device wherever it
/// appears in a path.
fn plain_name(name: &str) -> bool {
    if name.is_empty()
        || name.len() > MAX_COMPONENT_LEN
        || name == "."
        || name == ".."
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"|?*\\/".contains(c))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !(stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem[3..].chars().all(|c| ('1'..='9').contains(&c)))
}

/// Whether a path inside a build uses a name PhoeCord reserves for itself: `version.dll`
/// (the loader's name; a package file with it would be loaded as PhoeCord), the moved-aside
/// suffix, its own marks, or a top-level `data` folder (a beside build's own data lives
/// there and is preserved across installs, so a package must not write into it).
fn reserved_rel(rel: &Path) -> bool {
    let mut parts = rel.components();
    let first = parts.next();
    if first.is_some_and(|c| c.as_os_str().eq_ignore_ascii_case("data")) {
        return true;
    }
    rel.components().any(|c| {
        let name = c.as_os_str().to_string_lossy().to_ascii_lowercase();
        name == "version.dll"
            || name == ".phoecord-auto"
            || name.starts_with(".phoecord-")
            || name.ends_with(OLD_SUFFIX)
    })
}

/// A tar path as plain components: no root, drive, `..` or non-UTF-8, every component a
/// [`plain_name`], within the length and depth caps. `.` components are dropped.
fn normalized_parts(path: &Path) -> Result<Vec<String>, Error> {
    let unsafe_path = || Error::Unpack(format!("unsafe path {}", path.display()));
    let text = path.to_str().ok_or_else(unsafe_path)?;
    if text.len() > MAX_PATH_LEN {
        return Err(Error::Unpack(format!("path too long: {}", path.display())));
    }
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(name) => {
                let name = name.to_str().ok_or_else(unsafe_path)?;
                if !plain_name(name) {
                    return Err(unsafe_path());
                }
                parts.push(name.to_string());
            }
            _ => return Err(unsafe_path()),
        }
    }
    if parts.is_empty() || parts.len() > MAX_DEPTH + 1 {
        return Err(unsafe_path());
    }
    Ok(parts)
}

/// Creates the folders of `rel` under `to` one by one, refusing a symlink or a file where a
/// folder must be, so unpacking never writes through a planted link.
fn ensure_dirs(to: &Path, rel: &Path) -> Result<PathBuf, Error> {
    let mut at = to.to_path_buf();
    for component in rel.components() {
        at.push(component.as_os_str());
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
            Ok(_) => {
                return Err(Error::Unpack(format!(
                    "{} is in the way of the package",
                    at.display()
                )));
            }
            Err(_) => fs::create_dir(&at)?,
        }
    }
    Ok(at)
}

/// Unpacks the `files/` of `package` (a brotli-compressed tar) into `to`. Only regular files
/// and folders are taken, on every OS: a symlink, hard link or any other entry kind refuses
/// the whole package, inside `files/` and outside it. Every entry is counted and its size
/// charged against the caps, skipped ones (`delta_manifest.json`) included; paths must be
/// plain names inside the folder, within the length and depth caps, not Windows device or
/// PhoeCord-reserved names, and no destination may repeat, case-insensitively. Files are
/// created with `create_new` and their Unix mode is masked to `0o755` at most (no setuid,
/// setgid, sticky or group/other write).
pub fn unpack(package: &Path, to: &Path, cancel: &AtomicBool) -> Result<(), Error> {
    if is_symlink(package) {
        return Err(Error::Unpack(format!(
            "{} is a symbolic link, not a package",
            package.display()
        )));
    }
    let reader = brotli_decompressor::Decompressor::new(
        BufReader::with_capacity(1 << 20, File::open(package)?),
        1 << 20,
    );
    let mut archive = tar::Archive::new(reader);
    fs::create_dir_all(to)?;
    if is_symlink(to) || !to.is_dir() {
        return Err(Error::Unpack(format!(
            "{} is not a folder to unpack into",
            to.display()
        )));
    }
    let mut total = 0u64;
    let mut entries = 0usize;
    let mut files = 0usize;
    // One entry per destination, case-insensitively: a second one would silently replace the
    // first on Windows and macOS, so the unpacked build would not be the package's. Folders
    // implied by a file's path are remembered too, so a file cannot also be a folder.
    let mut seen = std::collections::HashSet::new();
    let mut seen_files = std::collections::HashSet::new();
    let mut implied_dirs = std::collections::HashSet::new();
    // Folders already checked by `ensure_dirs`: most files share a parent, and
    // re-statting every component for every file is the unpack's main syscall cost.
    // The destination starts empty and only this loop writes to it, so a folder
    // checked once stays a folder.
    let mut checked_dirs = std::collections::HashSet::new();
    let bad = |e: io::Error| match Error::from(e) {
        Error::Io(e) => Error::Unpack(e),
        other => other,
    };
    for entry in archive.entries().map_err(bad)? {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let mut entry = entry.map_err(bad)?;
        entries += 1;
        let size = entry.header().size().map_err(bad)?;
        total = total.saturating_add(size);
        if entries > MAX_ENTRIES || total > MAX_UNPACKED {
            return Err(Error::Unpack("the package unpacks too large".into()));
        }
        let path = entry.path().map_err(bad)?.into_owned();
        let parts = normalized_parts(&path)?;
        let key = parts.join("/").to_lowercase();
        if !seen.insert(key.clone()) {
            return Err(Error::Unpack(format!(
                "{} is in the package twice",
                path.display()
            )));
        }
        for depth in 1..parts.len() {
            let ancestor = parts[..depth].join("/").to_lowercase();
            if seen_files.contains(&ancestor) {
                return Err(Error::Unpack(format!(
                    "{} is under a file in the package",
                    path.display()
                )));
            }
            implied_dirs.insert(ancestor);
        }
        let kind = entry.header().entry_type();
        let rel = (parts.first().map(String::as_str) == Some("files"))
            .then(|| parts[1..].iter().collect::<PathBuf>());
        if kind.is_dir() {
            if size != 0 || seen_files.contains(&key) {
                return Err(Error::Unpack(format!(
                    "{} is not a plain folder",
                    path.display()
                )));
            }
            if let Some(rel) = rel.filter(|rel| !rel.as_os_str().is_empty()) {
                if reserved_rel(&rel) {
                    return Err(Error::Unpack(format!(
                        "{} is a reserved name",
                        path.display()
                    )));
                }
                if checked_dirs.insert(rel.clone()) {
                    ensure_dirs(to, &rel)?;
                }
            }
            continue;
        }
        if !kind.is_file() {
            return Err(Error::Unpack(format!(
                "{} is not a regular file",
                path.display()
            )));
        }
        seen_files.insert(key.clone());
        if implied_dirs.contains(&key) {
            return Err(Error::Unpack(format!(
                "{} is both a file and a folder in the package",
                path.display()
            )));
        }
        let Some(rel) = rel else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            return Err(Error::Unpack(format!(
                "{} is not a regular file",
                path.display()
            )));
        }
        if reserved_rel(&rel) {
            return Err(Error::Unpack(format!(
                "{} is a reserved name",
                path.display()
            )));
        }
        files += 1;
        if files > MAX_FILES {
            return Err(Error::Unpack("the package unpacks too large".into()));
        }
        let parent = rel.parent().unwrap_or_else(|| Path::new(""));
        if checked_dirs.insert(parent.to_path_buf()) {
            ensure_dirs(to, parent)?;
        }
        let dest = to.join(&rel);
        let mut out = BufWriter::with_capacity(
            1 << 20,
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&dest)
                .map_err(bad)?,
        );
        let copied = io::copy(
            &mut BufReader::with_capacity(1 << 20, (&mut entry).take(size)),
            &mut out,
        )
        .map_err(bad)?;
        out.flush().map_err(bad)?;
        // Only the Unix permission step below reads it back; on Windows it is dropped here.
        let _out = out.into_inner().map_err(|e| bad(e.into_error()))?;
        if copied != size {
            return Err(Error::Unpack(format!("{} is cut short", path.display())));
        }
        // A Linux build runs `bin/discord-phoenix` and its helpers: the package's permission
        // bits are kept, masked so nothing is group/other-writable or setuid/setgid/sticky.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = (entry.header().mode().unwrap_or(0o644) & 0o755) | 0o400;
            _out.set_permissions(fs::Permissions::from_mode(mode))?;
        }
    }
    Ok(())
}

/// How long [`rename_held`] waits for a virus scanner to let go.
const HELD_FOR: Duration = Duration::from_secs(5);

/// Renames what was written a moment ago. A virus scanner opens each new file for a moment, and
/// Windows refuses to rename a file, or a folder with a file in it, that is open: tried again for
/// [`HELD_FOR`].
pub(crate) fn rename_held(from: &Path, to: &Path) -> io::Result<()> {
    /// `ERROR_ACCESS_DENIED`, `ERROR_SHARING_VIOLATION`, `ERROR_LOCK_VIOLATION`.
    const HELD: [i32; 3] = [5, 32, 33];
    let start = std::time::Instant::now();
    loop {
        match fs::rename(from, to) {
            Err(e)
                if cfg!(windows)
                    && e.raw_os_error().is_some_and(|c| HELD.contains(&c))
                    && start.elapsed() < HELD_FOR =>
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            r => return r,
        }
    }
}

/// Downloads, checks and unpacks `distro` into `<data>/discord/<version>`, then removes the package
/// and any other staged build. A cancel keeps the partial download (and the build staged before).
/// A build of the same package staged before (it could not be installed then) is used as it is,
/// after re-verifying it against its marker. The unpacked build must report `distro`'s own
/// version and channel ([`check_package_identity`]); its marker then records the client's and
/// the whole tree's hashes for the re-verification before it is installed.
pub fn stage(
    http: &dyn Http,
    distro: &Distro,
    data_dir: &Path,
    cancel: &AtomicBool,
    retry_wait: Duration,
    progress: &mut dyn FnMut(Progress),
) -> Result<PathBuf, Error> {
    distro.check().map_err(Error::Refused)?;
    let _staging = staging_lock(data_dir).map_err(|e| Error::Io(format!("{e:#}")))?;
    if let Some(ready) = staged_before(data_dir, distro) {
        return Ok(ready);
    }
    // The same package already proved broken: do not download it again on every launch.
    if read_regular_string(&bad_marker(data_dir, &distro.version))
        .is_some_and(|hash| hash.trim().eq_ignore_ascii_case(&distro.sha256))
    {
        return Err(Error::Unpack(format!(
            "the Discord {} package was already found broken and was not downloaded again",
            distro.version
        )));
    }
    let dir = staging_dir(data_dir);
    let total = distro.size;
    let package = download(http, distro, &dir, cancel, retry_wait, &mut |done| {
        progress(Progress::Downloading { done, total })
    })?;
    progress(Progress::Unpacking);
    let ready = dir.join(&distro.version);
    let marker_path = verified_marker(data_dir, &distro.version);
    let mut partial = None;
    for _ in 0..16 {
        let candidate = dir.join(format!("{}.unpacking-{}", distro.version, random_token()));
        match fs::create_dir(&candidate) {
            Ok(()) => {
                partial = Some(candidate);
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    let Some(partial) = partial else {
        return Err(Error::Io("no free unpacking folder".into()));
    };
    let mut marker = None;
    let unpacked = unpack(&package, &partial, cancel).and_then(|()| {
        // A package whose client reports another version or channel is no build of this
        // distro: staging it would install the wrong thing under this version's name.
        let (exe, channel) = check_package_identity(&partial, distro).map_err(Error::Unpack)?;
        let exe_rel = exe
            .strip_prefix(&partial)
            .map_err(|_| Error::Unpack("the package's client is outside it".into()))?
            .to_path_buf();
        let (tree_sha256, count, bytes, exe_sha256) =
            tree_digest_measure(&partial, Some(&exe_rel))?;
        marker = Some(Marker {
            package_sha256: distro.sha256.to_ascii_lowercase(),
            count,
            bytes,
            exe_rel,
            exe_sha256: exe_sha256
                .ok_or_else(|| Error::Unpack("the unpacked build cannot be read".into()))?,
            tree_sha256,
            channel,
        });
        let _ = remove_any(&ready);
        let _ = fs::remove_file(&marker_path);
        rename_held(&partial, &ready).map_err(Error::from)
    });
    // Only a package that is unpacked or no good goes: with no room to unpack it, a cancel or a
    // file someone holds, it waits for the next try. A package that is no good is remembered by
    // its hash, so it is not downloaded again on the next launch either.
    if matches!(unpacked, Ok(()) | Err(Error::Unpack(_))) {
        let _ = fs::remove_file(&package);
    }
    if let Err(e) = unpacked {
        let _ = remove_any(&partial);
        if matches!(e, Error::Unpack(_)) {
            let _ = write_atomic(
                &bad_marker(data_dir, &distro.version),
                distro.sha256.as_bytes(),
            );
        }
        return Err(e);
    }
    // The marker is what makes the staged build installable; without it nothing is staged.
    let marker = marker.expect("a staged build has its marker");
    write_atomic(&marker_path, marker_text(&marker).as_bytes())?;
    let _ = fs::remove_file(bad_marker(data_dir, &distro.version));
    // Older staged builds and leftovers of other versions, the old forged-able pick mark
    // included. The user's pick lives outside the staging folder, bound to this marker.
    let keep = [ready.clone(), marker_path];
    for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if !keep.contains(&path) {
            let _ = remove_any(&path);
        }
    }
    Ok(ready)
}

/// The newest complete staged build: `(version, folder)`. A folder without a client, or one
/// that lost files since it was staged ([`staged_whole`]), is not a build to install.
pub fn staged(data_dir: &Path) -> Option<(String, PathBuf)> {
    fs::read_dir(staging_dir(data_dir))
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let parts = supported::parts(&name)?;
            (client(&e.path()).is_some() && staged_whole(data_dir, &name, &e.path())).then_some((
                parts,
                name,
                e.path(),
            ))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, v, p)| (v, p))
}

/// How far a download got: the bytes of a `.part` for `version`, for "resume" in the app.
pub fn partial_bytes(data_dir: &Path, version: &str) -> u64 {
    part_files(&staging_dir(data_dir), version)
        .into_iter()
        .map(|(_, len)| len)
        .max()
        .unwrap_or(0)
}

/// Removes everything staged or half-downloaded, and any pick recorded for it.
pub fn discard(data_dir: &Path) {
    let _ = remove_any(&staging_dir(data_dir));
    for entry in fs::read_dir(data_dir).into_iter().flatten().flatten() {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with(CHOSEN_PREFIX))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Phoenix's executable in a Linux build, relative to the build's folder: Discord's `Discord`
/// script (a shell script that starts it) sits beside the `bin` folder.
pub const LINUX_CLIENT: &str = "bin/discord-phoenix";

/// Phoenix's executable in `app` for `platform` alone: the Linux `bin/discord-phoenix`, the
/// macOS bundle's executable, or on Windows the one `discord-packaging.json` names, else the
/// higher version of the known names.
pub fn client_for(app: &Path, platform: Platform) -> Option<PathBuf> {
    match platform {
        Platform::Linux => {
            let linux = app.join(LINUX_CLIENT);
            linux.is_file().then_some(linux)
        }
        Platform::Osx => mac_bundle_client(app),
        Platform::Win => packaged(app).or_else(|| {
            CLIENTS
                .iter()
                .map(|name| app.join(name))
                .filter(|exe| exe.is_file())
                .max_by_key(|exe| pe_version::file_version(exe).and_then(|v| supported::parts(&v)))
        }),
    }
}

/// Phoenix's executable in `app`: this system's layout first ([`client_for`]), then the other
/// layouts, so a folder holding more than one is read as this system's build, while discovery
/// still recognises a build of another system (an early-access folder, a picked copy).
pub fn client(app: &Path) -> Option<PathBuf> {
    let current = Platform::current();
    client_for(app, current).or_else(|| {
        [Platform::Linux, Platform::Osx, Platform::Win]
            .into_iter()
            .filter(|p| *p != current)
            .find_map(|p| client_for(app, p))
    })
}

/// The version of the build in `app` whose executable is `exe`, on every system: the Windows
/// file version, the macOS bundle's `CFBundleVersion`, the `version` of
/// `discord-packaging.json` (a Linux build's), or a `phoenix-<version>` folder name.
pub fn installed_version(app: &Path, exe: &Path) -> Option<String> {
    if let Some(v) = pe_version::file_version(exe).filter(|v| supported::parts(v).is_some()) {
        return Some(v);
    }
    if let Some(v) = mac_bundle_version(exe).filter(|v| supported::parts(v).is_some()) {
        return Some(v);
    }
    if let Some(name) = app.file_name().and_then(|n| n.to_str())
        && let Some(v) = name.strip_prefix("phoenix-")
        && supported::parts(v).is_some()
    {
        return Some(v.to_string());
    }
    let json: serde_json::Value =
        serde_json::from_slice(&read_regular(&app.join(PACKAGING))?).ok()?;
    let text = match json.get("version")? {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(a) => a
            .iter()
            .map(|n| n.as_u64().map(|n| n.to_string()))
            .collect::<Option<Vec<_>>>()?
            .join("."),
        _ => return None,
    };
    supported::parts(&text).map(|_| text)
}

/// macOS Phoenix (P.89): a `phoenix-<version>` folder holds one app bundle (`Discord.app`), whose
/// `Info.plist` names the executable. Only Phoenix is taken: its bundle id is `com.hnc.Discord*`
/// (since 2.0.x, the ids Electron Discord also uses) or `com.discord.DesktopGpui` (0.1.0.x), and
/// it has no `Electron Framework.framework` nor the updater's `updater_bootstrap`.
pub fn mac_bundle_client(app: &Path) -> Option<PathBuf> {
    let mut bundles: Vec<PathBuf> = fs::read_dir(app)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "app"))
        .collect();
    bundles.sort();
    bundles
        .into_iter()
        .find_map(|bundle| mac_phoenix_exe(&bundle))
}

/// The executable of `bundle` (a `Discord.app`, `Discord Canary.app`, …) when it is a Phoenix
/// build ([`mac_bundle_client`] says how one is told from Electron Discord).
pub fn mac_phoenix_exe(bundle: &Path) -> Option<PathBuf> {
    let contents = bundle.join("Contents");
    let plist = read_regular_string(&contents.join("Info.plist"))?;
    let id = plist_string(&plist, "CFBundleIdentifier")?;
    let phoenix = id == "com.discord.DesktopGpui" || id.starts_with("com.hnc.Discord");
    if !phoenix
        || contents
            .join("Frameworks/Electron Framework.framework")
            .exists()
        || contents.join("Helpers/updater_bootstrap").exists()
    {
        return None;
    }
    let name = plist_string(&plist, "CFBundleExecutable")?;
    let exe = contents.join("MacOS").join(&name);
    (Path::new(&name).file_name() == Some(name.as_ref()) && exe.is_file()).then_some(exe)
}

/// `CFBundleVersion` of the app bundle that holds `exe` (`…/Discord.app/Contents/MacOS/Discord`):
/// a macOS Phoenix's build number (`2.0.101321`), which its `phoenix-<version>` folder repeats.
#[must_use]
pub fn mac_bundle_version(exe: &Path) -> Option<String> {
    let contents = exe.parent()?.parent()?;
    let plist = read_regular_string(&contents.join("Info.plist"))?;
    plist_string(&plist, "CFBundleVersion").filter(|v| !v.is_empty())
}

/// A `<string>` value of `key` in an XML `Info.plist`.
pub fn plist_string(text: &str, key: &str) -> Option<String> {
    let after = text.split(&format!("<key>{key}</key>")).nth(1)?;
    let start = after.find("<string>")? + "<string>".len();
    // The value must be the key's own: no other key between them.
    if after[..start].contains("<key>") {
        return None;
    }
    let end = after[start..].find("</string>")?;
    Some(after[start..start + end].trim().to_string())
}

/// The executable `discord-packaging.json` names, when it is a bare file name in `app`.
fn packaged(app: &Path) -> Option<PathBuf> {
    let json: serde_json::Value =
        serde_json::from_slice(&read_regular(&app.join(PACKAGING))?).ok()?;
    let name = json.get("runtime_executable")?.as_str()?;
    let exe = app.join(name);
    (Path::new(name).file_name() == Some(name.as_ref()) && exe.is_file()).then_some(exe)
}

/// Whether `exe` is running: Windows refuses to open a running image for writing. Nothing is
/// written. Elsewhere always `false`.
pub fn in_use(exe: &Path) -> bool {
    if !cfg!(windows) {
        return false;
    }
    match OpenOptions::new().append(true).open(exe) {
        Ok(_) => false,
        // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
        Err(e) => matches!(e.raw_os_error(), Some(32 | 33)),
    }
}

/// What [`apply`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applied {
    /// Nothing staged.
    Nothing,
    /// The staged build went in.
    Installed(String),
    /// Discord is running; the staged build waits for the next start.
    Running(String),
    /// The installed build is the same or newer: left alone, the staged one removed.
    Kept(String),
}

/// Which layout a client's path inside its build folder is: a flat Windows executable, the
/// Linux `bin/` one, or a macOS bundle's. A staged build of another layout is another system's
/// package and must never replace the installed one.
fn layout_of(rel: &Path) -> &'static str {
    if rel == Path::new(LINUX_CLIENT) {
        "linux"
    } else if rel
        .components()
        .any(|c| c.as_os_str().to_string_lossy().ends_with(".app"))
    {
        "macos"
    } else {
        "windows"
    }
}

/// A staged folder holding a client that its marker does not describe, when there is one.
fn staged_unverified(data_dir: &Path) -> Option<String> {
    fs::read_dir(staging_dir(data_dir))
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|kind| kind.is_dir()))
        .find_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            (supported::parts(&name).is_some()
                && client(&e.path()).is_some()
                && !staged_whole(data_dir, &name, &e.path()))
            .then_some(name)
        })
}

/// Moves the newest staged build into `app` when it is newer than the installed Phoenix, which
/// must be closed. A failed move puts every file back; a move cut off by a crash is put back by
/// the next call, from the journal [`swap`] leaves beside `app`, before anything is read.
pub fn apply(data_dir: &Path, app: &Path) -> Result<Applied> {
    let _staging = staging_lock(data_dir)?;
    let _beside = beside_lock(app)?;
    recover_swap(app)?;
    let Some((version, staged)) = staged(data_dir) else {
        // A staged folder without a verified marker is refused, not quietly ignored: it
        // was not staged by PhoeCord, or it changed since it was.
        if let Some(version) = staged_unverified(data_dir) {
            bail!(
                "the staged Discord {version} build has no verified marker; kept it so it \
                 can be staged again"
            );
        }
        return Ok(Applied::Nothing);
    };
    // Re-verified whole (client and tree hashes, reported version and channel) before
    // anything moves; a tampered staged build is kept, never installed.
    let marker = verify_staged(data_dir, &version, &staged).map_err(|e| anyhow!(e))?;
    let wanted = supported::parts(&version).unwrap_or_default();
    let old = client(app);
    if old.as_deref().is_some_and(in_use) {
        return Ok(Applied::Running(version));
    }
    // An unreadable version could be a newer Discord, so it is never replaced; but that is an
    // error the caller must see, not silent success, and the staged download (hundreds of MB)
    // stays on disk for the next try instead of being thrown away over what may be a transient
    // read failure.
    // A build the user picked (2.4.30) goes in over any other one, older too. The pick is
    // recorded outside staging and bound to this build's marker ([`mark_chosen`]).
    let chosen = is_chosen(data_dir, &version);
    // Below the highest build of its channel already reached here, nothing automatic goes
    // in, whatever is installed now; only the user's explicit pick does.
    if check_floor(app, marker.channel, &version, chosen).is_err() {
        forget_staged(data_dir, &version);
        return Ok(Applied::Kept(version));
    }
    let mut installed_text = None;
    let newer = match &old {
        None => true,
        Some(exe) => {
            let text = installed_version(app, exe);
            installed_text = text.clone();
            let installed = text.as_deref().and_then(supported::parts).ok_or_else(|| {
                anyhow!(
                    "the installed Discord build's version could not be read; kept the \
                     staged {version} build to try again"
                )
            })?;
            if chosen {
                !text.is_some_and(|t| same_build(&t, &version))
            } else {
                installed < wanted
            }
        }
    };
    if !newer {
        if let Some(installed) = &installed_text {
            raise_floor(app, marker.channel, installed);
        }
        forget_staged(data_dir, &version);
        return Ok(Applied::Kept(version));
    }
    // The build's own executable, as a path inside its folder, read before its files move: a
    // package without `discord-packaging.json` (0.1.0.2498's) must not leave a newer build's
    // naming another exe, and the old executable is only removed when the new one is not at the
    // very same path. Comparing file names alone removed the new build's own executable on
    // Linux (`bin/discord-phoenix`) and macOS (`Discord.app/Contents/MacOS/Discord`), whose
    // names do not sit at the folder's top.
    let new_rel = marker.exe_rel.clone();
    if let Some(old) = &old
        && let Ok(old_rel) = old.strip_prefix(app)
        && layout_of(old_rel) != layout_of(&new_rel)
    {
        bail!(
            "the staged Discord {version} build is a {} build and the installed one is {}; \
             kept the staged build",
            layout_of(&new_rel),
            layout_of(old_rel)
        );
    }
    let stale_packaging = !staged.join(PACKAGING).is_file();
    if let Some(parent) = app.parent() {
        fs::create_dir_all(parent)?;
    }
    let near = near(&staged, app)?;
    let swapped = if near == staged {
        Ok(())
    } else {
        verify_tree(&near, &marker).map_err(|e| anyhow!(e))
    }
    .and_then(|()| swap(&near, app));
    if near != staged {
        let _ = remove_any(&near);
    }
    swapped?;
    raise_floor(app, marker.channel, &version);
    if stale_packaging {
        let _ = fs::remove_file(app.join(PACKAGING));
    }
    // A renamed executable leaves the old one, which nothing updates and `client` might pick.
    let mut leftover = None;
    if let Some(old) = &old
        && app.join(&new_rel) != *old
        && fs::remove_file(old).is_err()
        && old.exists()
    {
        leftover = Some(old.clone());
    }
    forget_staged(data_dir, &version);
    if let Some(old) = leftover {
        bail!(
            "Discord {version} is installed, but the old executable {} could not be removed",
            old.display()
        );
    }
    if client(app).as_deref() != Some(app.join(&new_rel).as_path()) {
        bail!("Discord {version} was installed, but its client is not where the package put it");
    }
    Ok(Applied::Installed(version))
}

/// The journal of a [`swap`] in progress, beside `app` (never inside it, where a package file
/// could share its name): the folder the files move from, then each file's path inside the
/// build. Written before the first file moves and removed once every file is in, so a crash
/// mid-swap is detected and put back by [`recover_swap`] instead of leaving a mixed build.
fn swap_journal(app: &Path) -> PathBuf {
    match (app.parent(), app.file_name()) {
        (Some(parent), Some(name)) => {
            parent.join(format!(".{}.phoecord-swap.json", name.to_string_lossy()))
        }
        _ => app.join(".phoecord-swap.json"),
    }
}

/// Writes the swap journal for moving `files` from `staged` into `app`, atomically. Paths that
/// are not UTF-8 cannot be journalled; the swap then goes ahead without one, as it used to.
fn write_journal(staged: &Path, app: &Path, files: &[PathBuf]) -> io::Result<Option<PathBuf>> {
    let Some(source) = staged.to_str() else {
        return Ok(None);
    };
    let mut lines = vec![source.to_string()];
    for rel in files {
        let Some(rel) = rel.to_str() else {
            return Ok(None);
        };
        lines.push(rel.to_string());
    }
    let journal = swap_journal(app);
    if let Some(parent) = journal.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string(&lines).map_err(io::Error::other)?;
    write_atomic(&journal, text.as_bytes())?;
    Ok(Some(journal))
}

/// Puts a swap that was cut off (a crash, a power loss) back to the build that was installed
/// before it, from its journal: each file is in one of a few states, told apart by which of the
/// staged file, the installed file and the moved-aside old copy (`.phoecord-old`) exist.
/// Returns whether there was a journal to recover. A file that cannot be put back keeps the
/// journal, so the next try can finish the recovery.
fn recover_swap(app: &Path) -> Result<bool> {
    let journal = swap_journal(app);
    let Some(text) = read_regular_string(&journal) else {
        return Ok(false);
    };
    let lines: Vec<String> = serde_json::from_str(&text).with_context(|| {
        format!(
            "reading the interrupted install journal {}",
            journal.display()
        )
    })?;
    let Some((source, rels)) = lines.split_first() else {
        bail!(
            "the interrupted install journal {} is empty",
            journal.display()
        );
    };
    let source = PathBuf::from(source);
    // A source folder that is gone (discarded after the crash) must not be recreated as a
    // partial staged build by the files moved back into it.
    let source_existed = source.is_dir();
    let mut stuck = Vec::new();
    for rel in rels {
        let rel = Path::new(rel);
        // The journal is a local file, but a path in it must still stay inside both folders.
        if rel.as_os_str().is_empty()
            || reserved_rel(rel)
            || !rel
                .components()
                .all(|c| matches!(c, Component::Normal(n) if plain_name(&n.to_string_lossy())))
        {
            stuck.push(rel.display().to_string());
            continue;
        }
        let (from, dest) = (source.join(rel), app.join(rel));
        let mut old = dest.clone().into_os_string();
        old.push(OLD_SUFFIX);
        let old = PathBuf::from(old);
        let (has_from, has_dest, has_old) = (
            fs::symlink_metadata(&from).is_ok(),
            fs::symlink_metadata(&dest).is_ok(),
            fs::symlink_metadata(&old).is_ok(),
        );
        let put_back = |from: &Path, dest: &Path, old: &Path| -> io::Result<()> {
            if let Some(parent) = from.parent() {
                fs::create_dir_all(parent)?;
            }
            // The new file goes back to the staged folder, the old copy back into place.
            if has_dest && !has_from {
                fs::rename(dest, from)?;
            }
            if has_old && fs::symlink_metadata(dest).is_err() {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::rename(old, dest)?;
            }
            Ok(())
        };
        // Both the staged and the installed file beside an old copy is no state a swap leaves:
        // something else touched the folder, so nothing is guessed.
        if (has_old && has_from && has_dest) || put_back(&from, &dest, &old).is_err() {
            stuck.push(dest.display().to_string());
        }
    }
    if !stuck.is_empty() {
        bail!(
            "an interrupted Discord install could not be put back ({}); the journal {} was kept",
            stuck.join(", "),
            journal.display()
        );
    }
    fs::remove_file(&journal)?;
    if !source_existed {
        let _ = fs::remove_dir_all(&source);
    }
    Ok(true)
}

/// Refuses a swap that cannot go cleanly, before anything moves: a destination that is a
/// folder, a file or link where a folder must be, two files that are one name on Windows and
/// macOS, or a file named like the moved-aside copies.
fn swap_preflight(files: &[PathBuf], app: &Path) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    for rel in files {
        if !seen.insert(rel.to_string_lossy().to_lowercase()) {
            bail!("the staged build holds {} twice", rel.display());
        }
        if reserved_rel(rel)
            || !rel
                .components()
                .all(|c| matches!(c, Component::Normal(n) if plain_name(&n.to_string_lossy())))
        {
            bail!("the staged build holds {}, a reserved name", rel.display());
        }
        let mut at = app.to_path_buf();
        let mut parts = rel.components().peekable();
        while let Some(part) = parts.next() {
            at.push(part.as_os_str());
            let Ok(meta) = fs::symlink_metadata(&at) else {
                continue;
            };
            let kind = meta.file_type();
            if parts.peek().is_some() {
                // A link to a folder inside the build is the build's own layout; a link out of
                // it would put the new files somewhere else entirely.
                let linked_inside = kind.is_symlink()
                    && fs::canonicalize(&at).is_ok_and(|target| {
                        fs::canonicalize(app).is_ok_and(|root| target.starts_with(root))
                    });
                if !kind.is_dir() && !linked_inside {
                    bail!("{} is in the way of the staged build", at.display());
                }
            } else if kind.is_dir() && !kind.is_symlink() {
                bail!(
                    "{} is a folder where the staged build has a file",
                    at.display()
                );
            }
        }
    }
    Ok(())
}

fn swap(staged: &Path, app: &Path) -> Result<()> {
    recover_swap(app)?;
    let mut files = Vec::new();
    walk(staged, Path::new(""), &mut files)?;
    if let Some(rel) = files.iter().find(|rel| is_symlink(&staged.join(rel))) {
        bail!("the staged build holds {}, a symbolic link", rel.display());
    }
    swap_preflight(&files, app)?;
    fs::create_dir_all(app)?;
    let journal = write_journal(staged, app, &files)?;
    // Each moved file, where it went, and the copy it moved aside.
    let mut moved = Vec::<(PathBuf, PathBuf, Option<PathBuf>)>::new();
    let mut stale_copies = Vec::<PathBuf>::new();
    let result = files.iter().try_for_each(|rel| -> io::Result<()> {
        let from = staged.join(rel);
        let dest = app.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        // Anything already there (a file, a link, even a broken one) is moved aside first, so
        // putting it back restores exactly what was there. A moved-aside copy left by an
        // earlier completed swap is stale once this file is in; it is cleaned up below, not
        // deleted here, where it might still be the only old copy.
        let mut old_path = dest.clone().into_os_string();
        old_path.push(OLD_SUFFIX);
        let old_path = PathBuf::from(old_path);
        let stale = fs::symlink_metadata(&old_path)
            .is_ok()
            .then_some(old_path.clone());
        // Only a copy moved aside by this swap may be put back on failure. A
        // stale copy from an earlier finished swap is cleaned up after this
        // one succeeds; putting it back where nothing was installed would
        // resurrect an old file as if it were the installed one.
        let old = if fs::symlink_metadata(&dest).is_ok() {
            if stale.is_some() {
                fs::remove_file(&old_path)?;
            }
            fs::rename(&dest, &old_path)?;
            Some(old_path)
        } else {
            None
        };
        if let Err(err) = fs::rename(&from, &dest) {
            if let Some(old) = &old
                && fs::symlink_metadata(&dest).is_err()
            {
                let _ = fs::rename(old, &dest);
            }
            return Err(err);
        }
        if old.is_none()
            && let Some(stale) = stale
        {
            stale_copies.push(stale);
        }
        moved.push((from, dest, old));
        Ok(())
    });
    if let Err(err) = result {
        let mut stuck = Vec::new();
        for (from, dest, old) in moved.into_iter().rev() {
            let restored = fs::rename(&dest, &from)
                .and_then(|()| old.map_or(Ok(()), |old| fs::rename(old, &dest)));
            if restored.is_err() {
                stuck.push(dest.display().to_string());
            }
        }
        if !stuck.is_empty() {
            // The journal stays: the next apply finishes putting this back.
            bail!(
                "the Discord build could not be installed ({err}) and these files could not be \
                 put back yet: {}",
                stuck.join(", ")
            );
        }
        if let Some(journal) = &journal {
            let _ = fs::remove_file(journal);
        }
        bail!("the Discord build could not be installed: {err}");
    }
    // Every file is in: the journal goes before the old copies, so a crash from here leaves
    // only stale copies, never a recovery that rolls a finished install back over missing ones.
    if let Some(journal) = &journal {
        fs::remove_file(journal).with_context(|| {
            format!(
                "Discord is installed, but the install journal {} could not be removed",
                journal.display()
            )
        })?;
    }
    // A helper Discord left running keeps its old copy until it exits.
    for old in moved
        .into_iter()
        .filter_map(|(_, _, old)| old)
        .chain(stale_copies)
    {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

/// The files under `dir`, relative to it. A tree nested or populated beyond
/// what a build can hold is refused instead of recursing (and allocating)
/// without bound on a tampered folder.
fn walk(dir: &Path, rel: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    walk_inner(dir, rel, files, 0)
}

fn walk_inner(dir: &Path, rel: &Path, files: &mut Vec<PathBuf>, depth: usize) -> io::Result<()> {
    if depth > 64 || files.len() > MAX_FILES {
        return Err(io::Error::other("the build tree is implausibly large"));
    }
    for entry in fs::read_dir(dir.join(rel))? {
        let entry = entry?;
        let path = rel.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            walk_inner(dir, &path, files, depth + 1)?;
        } else {
            files.push(path);
            if files.len() > MAX_FILES {
                return Err(io::Error::other("the build tree is implausibly large"));
            }
        }
    }
    Ok(())
}

/// The files and folders under `dir`, relative to it. Links are files here, never followed.
fn walk_all(
    dir: &Path,
    rel: &Path,
    files: &mut Vec<PathBuf>,
    dirs: &mut Vec<PathBuf>,
) -> io::Result<()> {
    walk_all_inner(dir, rel, files, dirs, 0)
}

fn walk_all_inner(
    dir: &Path,
    rel: &Path,
    files: &mut Vec<PathBuf>,
    dirs: &mut Vec<PathBuf>,
    depth: usize,
) -> io::Result<()> {
    if depth > 64 || files.len() + dirs.len() > MAX_FILES {
        return Err(io::Error::other("the build tree is implausibly large"));
    }
    for entry in fs::read_dir(dir.join(rel))? {
        let entry = entry?;
        let path = rel.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            dirs.push(path.clone());
            walk_all_inner(dir, &path, files, dirs, depth + 1)?;
        } else {
            files.push(path);
        }
        if files.len() + dirs.len() > MAX_FILES {
            return Err(io::Error::other("the build tree is implausibly large"));
        }
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn discords_manifest_is_fetched_directly_with_the_os_trust_store() {
        // No environment proxy (an old PhoeCord proxy left in `HTTPS_PROXY` answered
        // TLS with its own CA), and roots from the OS store, not ureq's bundled ones:
        // either one alone made the manifest die with `UnknownIssuer`.
        let config = HttpRange::config(0);
        assert!(config.https_only());
        assert!(config.proxy().is_none());
        assert!(matches!(
            config.tls_config().root_certs(),
            ureq::tls::RootCerts::PlatformVerifier
        ));
        // An empty answer names who sent it: Cloudflare's headers, or their absence.
        let mut headers = ureq::http::HeaderMap::new();
        headers.insert("server", "cloudflare".parse().unwrap());
        headers.insert("cf-ray", "a73153293ab3736e-NRT".parse().unwrap());
        headers.insert("transfer-encoding", "chunked".parse().unwrap());
        assert_eq!(
            answered_by(&headers),
            "server: cloudflare, cf-ray: a73153293ab3736e-NRT, transfer-encoding: chunked"
        );
        assert_eq!(
            answered_by(&ureq::http::HeaderMap::new()),
            "no server headers"
        );
    }

    #[test]
    fn a_small_fetch_is_tried_in_several_shapes() {
        // `curl` fetched the manifest while this client got an empty 200 every
        // time, no proxy anywhere: the ladder changes one shape at a time —
        // headers, IP family, host, cache key — and every step stays on a host
        // `redirect_allowed` accepts, with no pooled connection reused.
        let url = latest_url(Release::Stable);
        let attempts = HttpRange::get_attempts(&url);
        assert!(attempts.len() >= 5);
        for (agent, attempt_url, _) in &attempts {
            assert!(redirect_allowed(&url, attempt_url), "{attempt_url}");
            assert_eq!(agent.config().max_idle_connections(), 0);
            assert!(matches!(
                agent.config().tls_config().root_certs(),
                ureq::tls::RootCerts::PlatformVerifier
            ));
        }
        assert_eq!(attempts[0].1, url);
        assert!(attempts[0].2.contains(&("Accept", "application/json")));
        assert!(attempts[1].2.contains(&("Accept", "*/*")));
        assert_eq!(
            attempts[2].0.config().ip_family(),
            ureq::config::IpFamily::Ipv4Only
        );
        assert!(
            attempts
                .iter()
                .any(|(_, u, _)| u.starts_with("https://canary.discord.com/"))
        );
        assert!(attempts.iter().any(|(_, u, _)| u.contains("_phoecord=")));
        // A non-Discord manifest host gets no channel-host step.
        let raw = "https://raw.githubusercontent.com/x/y/main/discord.json";
        assert!(
            HttpRange::get_attempts(raw)
                .iter()
                .all(|(_, u, _)| !u.contains("canary"))
        );
    }

    /// Serves `body` by ranges; can fail the first `fail` range calls, stop serving after
    /// `stop_after` calls (sets the cancel flag), and logs every range asked for.
    struct Fake {
        body: Vec<u8>,
        fail: Mutex<u32>,
        calls: Mutex<Vec<(u64, u64)>>,
        cancel_after: Option<(usize, &'static AtomicBool)>,
        short: bool,
    }

    impl Fake {
        fn new(body: Vec<u8>) -> Fake {
            Fake {
                body,
                fail: Mutex::new(0),
                calls: Mutex::new(Vec::new()),
                cancel_after: None,
                short: false,
            }
        }
    }

    impl Http for Fake {
        fn get(&self, _: &str, _: u64) -> Result<Vec<u8>> {
            bail!("offline")
        }
        fn range(&self, _: &str, start: u64, end: u64) -> Result<Vec<u8>> {
            let mut calls = self.calls.lock().unwrap();
            calls.push((start, end));
            if let Some((n, flag)) = self.cancel_after
                && calls.len() >= n
            {
                flag.store(true, Ordering::Relaxed);
            }
            let mut fail = self.fail.lock().unwrap();
            if *fail > 0 {
                *fail -= 1;
                bail!("connection reset");
            }
            if self.short {
                return Ok(self.body[start as usize..].to_vec());
            }
            let end = (end as usize).min(self.body.len() - 1);
            Ok(self.body[start as usize..=end].to_vec())
        }
    }

    fn sha(b: &[u8]) -> String {
        hex(&Sha256::digest(b))
    }

    fn distro(body: &[u8]) -> Distro {
        Distro {
            version: "0.1.0.2498".into(),
            url: "https://development.dl2.discordapp.net/distro/full.distro".into(),
            sha256: sha(body),
            size: body.len() as u64,
        }
    }

    fn body(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 7 % 251) as u8).collect()
    }

    #[test]
    fn downloads_in_ranges_and_checks_the_hash() {
        let t = tempfile::tempdir().unwrap();
        let b = body((CHUNK * 2 + 10) as usize);
        let http = Fake::new(b.clone());
        let mut seen = Vec::new();
        let no = AtomicBool::new(false);
        let p = download(
            &http,
            &distro(&b),
            t.path(),
            &no,
            Duration::ZERO,
            &mut |d| seen.push(d),
        )
        .unwrap();
        assert_eq!(fs::read(&p).unwrap(), b);
        // Ranges are fetched in parallel; the set is fixed, their order is not.
        let mut calls = http.calls.lock().unwrap().clone();
        calls.sort_unstable();
        assert_eq!(
            calls,
            vec![
                (0, CHUNK - 1),
                (CHUNK, 2 * CHUNK - 1),
                (2 * CHUNK, 2 * CHUNK + 9)
            ]
        );
        assert_eq!(seen, vec![0, CHUNK, 2 * CHUNK, 2 * CHUNK + 10]);
        assert!(!t.path().join("0.1.0.2498.distro.part").exists());
    }

    #[test]
    fn retries_a_range_then_gives_up() {
        let t = tempfile::tempdir().unwrap();
        let b = body(100);
        let no = AtomicBool::new(false);
        let http = Fake::new(b.clone());
        *http.fail.lock().unwrap() = RETRIES - 1;
        download(
            &http,
            &distro(&b),
            t.path(),
            &no,
            Duration::ZERO,
            &mut |_| {},
        )
        .unwrap();
        // The finished package would be used again.
        fs::remove_file(t.path().join("0.1.0.2498.distro")).unwrap();
        let http = Fake::new(b.clone());
        *http.fail.lock().unwrap() = RETRIES;
        let e = download(
            &http,
            &distro(&b),
            t.path(),
            &no,
            Duration::ZERO,
            &mut |_| {},
        );
        assert!(matches!(e, Err(Error::Network(_))), "{e:?}");
    }

    #[test]
    fn a_wrong_hash_deletes_the_file() {
        let t = tempfile::tempdir().unwrap();
        let b = body(100);
        let mut d = distro(&b);
        d.sha256 = sha(b"something else");
        let no = AtomicBool::new(false);
        let e = download(
            &Fake::new(b),
            &d,
            t.path(),
            &no,
            Duration::ZERO,
            &mut |_| {},
        );
        assert!(matches!(e, Err(Error::HashMismatch)));
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_server_sending_too_much_is_refused() {
        let t = tempfile::tempdir().unwrap();
        let b = body((CHUNK + 5) as usize);
        let mut http = Fake::new(b.clone());
        http.short = true; // ignores the range end: sends everything from `start`
        let no = AtomicBool::new(false);
        let e = download(
            &http,
            &distro(&b),
            t.path(),
            &no,
            Duration::ZERO,
            &mut |_| {},
        );
        assert!(matches!(e, Err(Error::Server(_))), "{e:?}");
    }

    #[test]
    fn an_unsafe_entry_is_refused_before_any_request() {
        let t = tempfile::tempdir().unwrap();
        let b = body(10);
        let mut d = distro(&b);
        d.url = "https://example.com/full.distro".into();
        let http = Fake::new(b);
        let no = AtomicBool::new(false);
        let e = download(&http, &d, t.path(), &no, Duration::ZERO, &mut |_| {});
        assert!(matches!(e, Err(Error::Refused(_))));
        assert!(http.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn a_cancelled_download_resumes_where_it_stopped() {
        static CANCEL: AtomicBool = AtomicBool::new(false);
        let t = tempfile::tempdir().unwrap();
        let b = body((CHUNK * 3) as usize);
        let mut http = Fake::new(b.clone());
        http.cancel_after = Some((2, &CANCEL));
        let e = download(
            &http,
            &distro(&b),
            t.path(),
            &CANCEL,
            Duration::ZERO,
            &mut |_| {},
        );
        assert!(matches!(e, Err(Error::Cancelled)));
        let parts = part_files(t.path(), "0.1.0.2498");
        assert_eq!(parts.len(), 1, "one randomly named partial: {parts:?}");
        // Ranges are fetched in parallel, so how many whole chunks landed before
        // the cancel was seen varies; the partial is always a chunk-aligned
        // prefix, and the resume below starts exactly there.
        let kept = parts[0].1;
        assert!(
            (CHUNK..=3 * CHUNK).contains(&kept) && kept.is_multiple_of(CHUNK),
            "{kept}"
        );
        CANCEL.store(false, Ordering::Relaxed);
        let http = Fake::new(b.clone());
        let mut first = None;
        let p = download(
            &http,
            &distro(&b),
            t.path(),
            &CANCEL,
            Duration::ZERO,
            &mut |d| {
                first.get_or_insert(d);
            },
        )
        .unwrap();
        assert_eq!(first, Some(kept));
        let want: Vec<(u64, u64)> = (kept / CHUNK..3)
            .map(|i| (i * CHUNK, (i + 1) * CHUNK - 1))
            .collect();
        let mut calls = http.calls.lock().unwrap().clone();
        calls.sort();
        assert_eq!(calls, want);
        assert_eq!(fs::read(p).unwrap(), b);
    }

    #[test]
    fn a_corrupt_partial_download_fails_the_hash_and_starts_over_next_time() {
        let t = tempfile::tempdir().unwrap();
        let b = body(100);
        let part = t.path().join("0.1.0.2498.distro.part");
        fs::write(&part, vec![0u8; 40]).unwrap();
        let no = AtomicBool::new(false);
        let e = download(
            &Fake::new(b.clone()),
            &distro(&b),
            t.path(),
            &no,
            Duration::ZERO,
            &mut |_| {},
        );
        assert!(matches!(e, Err(Error::HashMismatch)));
        assert!(!part.exists());
        // Longer than the package: thrown away at once.
        fs::write(&part, vec![0u8; 200]).unwrap();
        download(
            &Fake::new(b.clone()),
            &distro(&b),
            t.path(),
            &no,
            Duration::ZERO,
            &mut |_| {},
        )
        .unwrap();
    }

    /// A brotli-compressed tar with `entries` (path, bytes); paths are written raw into the
    /// header so unsafe ones can be built.
    fn package(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tar = tar::Builder::new(Vec::new());
        for (path, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_entry_type(tar::EntryType::Regular);
            let name = &mut h.as_old_mut().name;
            name[..path.len()].copy_from_slice(path.as_bytes());
            h.set_cksum();
            tar.append(&h, *data).unwrap();
        }
        let raw = tar.into_inner().unwrap();
        let mut out = Vec::new();
        brotli::BrotliCompress(&mut &raw[..], &mut out, &Default::default()).unwrap();
        out
    }

    #[test]
    fn unpacks_only_the_files_folder() {
        let t = tempfile::tempdir().unwrap();
        let pkg = t.path().join("p.distro");
        fs::write(
            &pkg,
            package(&[
                ("delta_manifest.json", b"{}"),
                ("files/Discord.exe", b"exe"),
                ("files/modules/a/b.dll", b"dll"),
            ]),
        )
        .unwrap();
        let out = t.path().join("out");
        unpack(&pkg, &out, &AtomicBool::new(false)).unwrap();
        assert_eq!(fs::read(out.join("Discord.exe")).unwrap(), b"exe");
        assert_eq!(fs::read(out.join("modules/a/b.dll")).unwrap(), b"dll");
        assert!(!out.join("delta_manifest.json").exists());
    }

    #[test]
    fn unpack_refuses_path_traversal() {
        for bad in [
            "files/../evil.exe",
            "files/a/../../evil.exe",
            "/files/evil.exe",
            "../files/evil.exe",
            "files/a\\..\\..\\evil.exe",
            "files/C:evil.exe",
        ] {
            let t = tempfile::tempdir().unwrap();
            let pkg = t.path().join("p.distro");
            fs::write(&pkg, package(&[("files/ok", b"1"), (bad, b"x")])).unwrap();
            let out = t.path().join("out");
            let e = unpack(&pkg, &out, &AtomicBool::new(false));
            assert!(matches!(e, Err(Error::Unpack(_))), "{bad}: {e:?}");
            assert!(!t.path().join("evil.exe").exists(), "{bad}");
        }
    }

    #[test]
    fn unpack_refuses_links_and_garbage() {
        let t = tempfile::tempdir().unwrap();
        let mut tar = tar::Builder::new(Vec::new());
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        tar.append_link(&mut h, "files/link", "/etc/passwd")
            .unwrap();
        let raw = tar.into_inner().unwrap();
        let mut out = Vec::new();
        brotli::BrotliCompress(&mut &raw[..], &mut out, &Default::default()).unwrap();
        let pkg = t.path().join("p.distro");
        fs::write(&pkg, out).unwrap();
        assert!(matches!(
            unpack(&pkg, &t.path().join("o"), &AtomicBool::new(false)),
            Err(Error::Unpack(_))
        ));
        fs::write(&pkg, b"not brotli at all").unwrap();
        assert!(unpack(&pkg, &t.path().join("o2"), &AtomicBool::new(false)).is_err());
    }

    /// Discord's channel manifest, then the package's size from a `HEAD`.
    struct Channels;

    impl Http for Channels {
        fn get(&self, url: &str, _: u64) -> Result<Vec<u8>> {
            assert!(url.contains("channel=ptb"), "{url}");
            Ok(br#"{"modules": {}, "full": {"host_version": [2, 0, 101230], "package_sha256": "B3C4C723AE8AF2EE2953B791CA6095632BD11C987277C5092A2F986667AE2499", "url": "https://ptb.dl2.discordapp.net/distro/phoenix/ptb/win/x64/2.0.101230/full.distro"}, "deltas": [], "required_modules": []}"#.to_vec())
        }
        fn range(&self, _: &str, _: u64, _: u64) -> Result<Vec<u8>> {
            bail!("not used")
        }
        fn size(&self, url: &str) -> Result<u64> {
            assert!(url.ends_with("/2.0.101230/full.distro"));
            Ok(211_075_734)
        }
    }

    #[test]
    fn the_latest_build_of_a_channel_is_read_from_discords_manifest() {
        let d = latest(&Channels, Release::Ptb).unwrap();
        assert_eq!(d.version, "2.0.101230");
        assert_eq!(d.size, 211_075_734);
        assert_eq!(
            d.sha256,
            "b3c4c723ae8af2ee2953b791ca6095632bd11c987277c5092a2f986667ae2499"
        );
        assert!(
            latest_url_for(Release::Development, Platform::Win)
                .contains("channel=development&platform=win")
        );
    }

    #[test]
    fn an_empty_manifest_answer_is_asked_again_and_named_if_it_stays() {
        use std::sync::atomic::AtomicUsize;
        struct Flaky(AtomicUsize);
        impl Http for Flaky {
            fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
                if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Ok(Vec::new());
                }
                Channels.get(url, limit)
            }
            fn range(&self, _: &str, _: u64, _: u64) -> Result<Vec<u8>> {
                bail!("not used")
            }
            fn size(&self, url: &str) -> Result<u64> {
                Channels.size(url)
            }
        }
        let d = latest(&Flaky(AtomicUsize::new(0)), Release::Ptb).unwrap();
        assert_eq!(d.version, "2.0.101230");

        struct Empty;
        impl Http for Empty {
            fn get(&self, _: &str, _: u64) -> Result<Vec<u8>> {
                Ok(b"<html>blocked</html>".to_vec())
            }
            fn range(&self, _: &str, _: u64, _: u64) -> Result<Vec<u8>> {
                bail!("not used")
            }
        }
        let err = latest(&Empty, Release::Ptb).unwrap_err().to_string();
        assert!(err.contains("20 bytes"), "{err}");
        assert!(err.contains("<html>blocked</html>"), "{err}");
        assert_eq!(body_snippet(b""), "(empty)");
        assert_eq!(body_snippet(b"a\nb\tc"), "a b c");
    }

    #[test]
    fn one_build_with_or_without_a_trailing_zero() {
        assert!(same_build("2.0.101081", "2.0.101081.0"));
        assert!(same_build("0.1.0.2498", "0.1.0.2498"));
        assert!(!same_build("2.0.101081", "2.0.101230"));
        assert!(!same_build("x", "x"));
    }

    #[test]
    fn a_chosen_older_build_goes_in_over_a_newer_one() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let app = t.path().join("app");
        fs::create_dir_all(&app).unwrap();
        let old_exe = pe_version::fake_pe(Some((0, 1, 0, 2498)));
        let pkg = package(&[("files/Discord.exe", &old_exe)]);
        let d = distro(&pkg);
        let no = AtomicBool::new(false);
        let newer = pe_version::fake_pe(Some((2, 0, 3, 0)));
        fs::write(app.join("Discord.exe"), &newer).unwrap();
        stage(&Fake::new(pkg), &d, &data, &no, Duration::ZERO, &mut |_| {}).unwrap();
        mark_chosen(&data, "0.1.0.2498").unwrap();
        assert_eq!(
            apply(&data, &app).unwrap(),
            Applied::Installed("0.1.0.2498".into())
        );
        assert_eq!(fs::read(app.join("Discord.exe")).unwrap(), old_exe);
        assert!(!chosen_marker(&data, "0.1.0.2498").exists());
    }

    #[test]
    fn going_back_to_a_build_without_packaging_drops_the_newer_exe_and_its_packaging() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let app = t.path().join("app");
        fs::create_dir_all(&app).unwrap();
        fs::write(
            app.join("DiscordDevelopment.exe"),
            pe_version::fake_pe(Some((2, 0, 3, 0))),
        )
        .unwrap();
        fs::write(
            app.join(PACKAGING),
            r#"{"runtime_executable": "DiscordDevelopment.exe"}"#,
        )
        .unwrap();
        let old_exe = pe_version::fake_pe(Some((0, 1, 0, 2498)));
        let pkg = package(&[("files/Discord.exe", &old_exe)]);
        let no = AtomicBool::new(false);
        stage(
            &Fake::new(pkg.clone()),
            &distro(&pkg),
            &data,
            &no,
            Duration::ZERO,
            &mut |_| {},
        )
        .unwrap();
        mark_chosen(&data, "0.1.0.2498").unwrap();
        assert_eq!(
            apply(&data, &app).unwrap(),
            Applied::Installed("0.1.0.2498".into())
        );
        assert!(!app.join("DiscordDevelopment.exe").exists());
        assert!(!app.join(PACKAGING).exists());
        assert_eq!(client(&app), Some(app.join("Discord.exe")));
    }

    #[test]
    fn what_2_0_moved_to_roaming_is_put_back_for_an_older_build() {
        let t = tempfile::tempdir().unwrap();
        let (local, roaming) = (t.path().join("local"), t.path().join("roaming"));
        fs::create_dir_all(&local).unwrap();
        fs::create_dir_all(&roaming).unwrap();
        // Nothing moved: nothing to do.
        assert!(restore_moved_data(&local, &roaming).unwrap().is_empty());
        // 2.0.x moved both and left its mark.
        fs::write(roaming.join("accounts.json"), b"{\"a\":1}").unwrap();
        fs::write(roaming.join("session.json"), b"{\"s\":1}").unwrap();
        fs::write(local.join(MOVED_MARK), b"1").unwrap();
        assert_eq!(
            restore_moved_data(&local, &roaming).unwrap(),
            ["accounts.json", "session.json"]
        );
        assert_eq!(fs::read(local.join("accounts.json")).unwrap(), b"{\"a\":1}");
        assert!(
            roaming.join("accounts.json").is_file(),
            "the roaming copy stays"
        );
        // Already back: left alone, never overwritten.
        fs::write(local.join("accounts.json"), b"local").unwrap();
        assert!(restore_moved_data(&local, &roaming).unwrap().is_empty());
        assert_eq!(fs::read(local.join("accounts.json")).unwrap(), b"local");
        // No mark: only a missing accounts file is taken back.
        let local2 = t.path().join("local2");
        fs::create_dir_all(&local2).unwrap();
        assert_eq!(
            restore_moved_data(&local2, &roaming).unwrap(),
            ["accounts.json"]
        );
        // The moved preferences: missing keys back, kept ones untouched.
        fs::write(local.join(LOCAL_PREFS), br#"{"desktop.chat_bar": true}"#).unwrap();
        fs::write(
            roaming.join(ROAMING_PREFS),
            br#"{"desktop.appearance.zoom": 0.8, "desktop.chat_bar": false}"#,
        )
        .unwrap();
        assert_eq!(
            restore_moved_data(&local, &roaming).unwrap(),
            ["device_prefs.json (1 settings)"]
        );
        let prefs: serde_json::Value =
            serde_json::from_slice(&fs::read(local.join(LOCAL_PREFS)).unwrap()).unwrap();
        assert_eq!(prefs["desktop.appearance.zoom"], 0.8);
        assert_eq!(prefs["desktop.chat_bar"], true);
        assert!(restore_moved_data(&local, &roaming).unwrap().is_empty());
        assert!(keeps_local_data("0.1.0.2498"));
        assert!(!keeps_local_data("2.0.101081"));
    }

    #[test]
    fn a_build_beside_leaves_the_installed_one_alone() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let app = t.path().join("DiscordPhoenix/app");
        fs::create_dir_all(&app).unwrap();
        let installed = pe_version::fake_pe(Some((0, 1, 0, 2498)));
        fs::write(app.join("Discord.exe"), &installed).unwrap();
        let newer = pe_version::fake_pe(Some((2, 0, 3, 0)));
        let pkg = package(&[
            ("files/DiscordDevelopment.exe", &newer),
            (
                "files/discord-packaging.json",
                br#"{"runtime_executable": "DiscordDevelopment.exe"}"#,
            ),
        ]);
        let mut d = distro(&pkg);
        d.version = "2.0.3".into();
        let no = AtomicBool::new(false);
        stage(&Fake::new(pkg), &d, &data, &no, Duration::ZERO, &mut |_| {}).unwrap();
        let (v, dir) = install_beside(&data, &app).unwrap().unwrap();
        assert_eq!(v, "2.0.3");
        assert_eq!(dir, t.path().join("DiscordPhoenix/phoecord-builds/2.0.3"));
        assert_eq!(fs::read(app.join("Discord.exe")).unwrap(), installed);
        assert_eq!(staged(&data), None);
        let exe = beside_build(&app, "2.0.3.0").unwrap();
        assert_eq!(exe, dir.join("DiscordDevelopment.exe"));
        assert_eq!(beside_builds(&app).len(), 1);
        remove_beside(&app, "2.0.3").unwrap();
        assert!(beside_builds(&app).is_empty());
        assert!(app.join("Discord.exe").is_file());
    }

    #[test]
    fn a_build_that_could_not_be_installed_is_not_downloaded_again() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let exe = pe_version::fake_pe(Some((0, 1, 0, 2498)));
        let pkg = package(&[("files/Discord.exe", &exe)]);
        let d = distro(&pkg);
        let no = AtomicBool::new(false);
        let get = |http: &Fake, d: &Distro| stage(http, d, &data, &no, Duration::ZERO, &mut |_| {});
        let ready = get(&Fake::new(pkg.clone()), &d).unwrap();
        // No server: a download would fail.
        let offline = || {
            let http = Fake::new(Vec::new());
            *http.fail.lock().unwrap() = RETRIES;
            http
        };
        assert_eq!(get(&offline(), &d).unwrap(), ready);
        // Not without the mark (unpacked by an older PhoeCord), nor for another package.
        let mut other = d.clone();
        other.sha256 = "0".repeat(64);
        assert!(get(&offline(), &other).is_err());
        assert!(get(&Fake::new(pkg.clone()), &d).is_ok());
        fs::remove_file(verified_marker(&data, &d.version)).unwrap();
        assert!(get(&offline(), &d).is_err());
        // A whole package that could not be unpacked for lack of room is used too.
        forget_staged(&data, &d.version);
        fs::write(
            staging_dir(&data).join(format!("{}.distro", d.version)),
            &pkg,
        )
        .unwrap();
        assert!(get(&offline(), &d).is_ok());
        // Installed: nothing of it is left behind.
        get(&Fake::new(pkg), &d).unwrap();
        install_beside(&data, &t.path().join("DiscordPhoenix/app"))
            .unwrap()
            .unwrap();
        assert_eq!(fs::read_dir(staging_dir(&data)).unwrap().count(), 0);
    }

    #[test]
    fn a_copy_to_another_drive_is_whole_or_not_there() {
        let t = tempfile::tempdir().unwrap();
        let staged = t.path().join("staged");
        fs::create_dir_all(staged.join("modules/deep")).unwrap();
        fs::write(staged.join("Discord.exe"), b"exe").unwrap();
        fs::write(staged.join("modules/deep/m.dll"), b"m").unwrap();
        let parent = t.path().join("DiscordPhoenix");
        // Leftovers of a copy that was cut off do not get into the next one: the copy gets
        // a fresh random folder, never the predictable name.
        fs::create_dir_all(parent.join(INCOMING)).unwrap();
        fs::write(parent.join(INCOMING).join("old"), b"x").unwrap();
        let copy = copy_near(&staged, &parent).unwrap();
        assert_eq!(fs::read(copy.join("modules/deep/m.dll")).unwrap(), b"m");
        assert!(!copy.join("old").exists());
        assert!(
            staged.join("Discord.exe").is_file(),
            "kept for the next try"
        );
        // The copy is no build to start.
        assert!(beside_builds(&parent.join("app")).is_empty());
        // A failed copy leaves nothing of its own behind.
        assert!(copy_near(&t.path().join("missing"), &parent).is_err());
        let incoming: Vec<_> = fs::read_dir(&parent)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(INCOMING))
            .collect();
        let mut want = vec![
            INCOMING.to_string(),
            copy.file_name().unwrap().to_string_lossy().into_owned(),
        ];
        want.sort();
        let mut incoming = incoming;
        incoming.sort();
        assert_eq!(incoming, want, "the failed copy left nothing of its own");
        // One drive: no copy.
        assert_eq!(near(&staged, &parent.join("app")).unwrap(), staged);
    }

    #[test]
    fn a_cancel_while_unpacking_keeps_the_downloaded_package() {
        let t = tempfile::tempdir().unwrap();
        let exe = pe_version::fake_pe(Some((0, 1, 0, 2498)));
        let pkg = package(&[("files/Discord.exe", &exe)]);
        let cancel = AtomicBool::new(false);
        let run = |cancel_at_unpack: bool| {
            cancel.store(false, Ordering::Relaxed);
            let http = Fake::new(pkg.clone());
            let r = stage(
                &http,
                &distro(&pkg),
                t.path(),
                &cancel,
                Duration::ZERO,
                &mut |p| {
                    if cancel_at_unpack && p == Progress::Unpacking {
                        cancel.store(true, Ordering::Relaxed);
                    }
                },
            );
            (r, http.calls.into_inner().unwrap().len())
        };
        assert!(matches!(run(true), (Err(Error::Cancelled), 1)));
        let (r, asked) = run(false);
        assert!(client(&r.unwrap()).is_some());
        assert_eq!(asked, 0, "nothing is downloaded again");
    }

    /// A virus scanner reads a file of the build that was just unpacked.
    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_does_not_fail_the_rename() {
        let t = tempfile::tempdir().unwrap();
        let (from, to) = (t.path().join("a"), t.path().join("b"));
        fs::create_dir_all(&from).unwrap();
        fs::write(from.join("Discord.exe"), b"x").unwrap();
        let held = File::open(from.join("Discord.exe")).unwrap();
        assert!(fs::rename(&from, &to).is_err(), "Windows refuses it");
        let scanner = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(held);
        });
        rename_held(&from, &to).unwrap();
        scanner.join().unwrap();
        assert!(to.join("Discord.exe").is_file());
    }

    #[test]
    fn stage_then_apply_installs_a_newer_build_only() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let app = t.path().join("app");
        fs::create_dir_all(&app).unwrap();
        let new_exe = pe_version::fake_pe(Some((0, 1, 0, 2498)));
        let pkg = package(&[
            ("files/Discord.exe", &new_exe),
            ("files/modules/m.dll", b"new module"),
        ]);
        let d = distro(&pkg);
        let no = AtomicBool::new(false);
        let mut events = Vec::new();
        let ready = stage(
            &Fake::new(pkg.clone()),
            &d,
            &data,
            &no,
            Duration::ZERO,
            &mut |p| events.push(p),
        )
        .unwrap();
        assert_eq!(ready, staging_dir(&data).join("0.1.0.2498"));
        assert_eq!(events.last(), Some(&Progress::Unpacking));
        // Only the staged folder and its mark are left: no package, no `.part`.
        assert_eq!(fs::read_dir(staging_dir(&data)).unwrap().count(), 2);
        assert_eq!(staged(&data).map(|s| s.0).as_deref(), Some("0.1.0.2498"));

        // An older installed build is replaced; files the package lacks stay.
        fs::write(
            app.join("Discord.exe"),
            pe_version::fake_pe(Some((0, 1, 0, 2208))),
        )
        .unwrap();
        fs::write(app.join("version.dll"), b"phoecord loader").unwrap();
        assert_eq!(
            apply(&data, &app).unwrap(),
            Applied::Installed("0.1.0.2498".into())
        );
        assert_eq!(fs::read(app.join("Discord.exe")).unwrap(), new_exe);
        assert_eq!(fs::read(app.join("modules/m.dll")).unwrap(), b"new module");
        assert_eq!(
            fs::read(app.join("version.dll")).unwrap(),
            b"phoecord loader"
        );
        assert!(!app.join("Discord.exe.phoecord-old").exists());
        assert_eq!(staged(&data), None);
        assert_eq!(apply(&data, &app).unwrap(), Applied::Nothing);

        // A newer installed build is never downgraded, and its staged download is removed: there
        // is nothing more to do with it.
        stage(
            &Fake::new(pkg.clone()),
            &d,
            &data,
            &no,
            Duration::ZERO,
            &mut |_| {},
        )
        .unwrap();
        let exe = pe_version::fake_pe(Some((0, 1, 0, 3000)));
        fs::write(app.join("Discord.exe"), &exe).unwrap();
        assert_eq!(
            apply(&data, &app).unwrap(),
            Applied::Kept("0.1.0.2498".into())
        );
        assert_eq!(fs::read(app.join("Discord.exe")).unwrap(), exe);
        assert_eq!(staged(&data), None);

        // Going back below the highest build reached (0.1.0.3000, just seen installed) now
        // takes the user's explicit pick; with it, an unreadable installed build is never
        // downgraded either, but unlike a confirmed newer one, this is an error: the
        // hundreds of MB just staged must not be thrown away over what may be a transient
        // read failure (follow-up of PR #295, ruling 2026-12-05).
        stage(
            &Fake::new(pkg.clone()),
            &d,
            &data,
            &no,
            Duration::ZERO,
            &mut |_| {},
        )
        .unwrap();
        mark_chosen(&data, "0.1.0.2498").unwrap();
        let exe = pe_version::fake_pe(None);
        fs::write(app.join("Discord.exe"), &exe).unwrap();
        assert!(apply(&data, &app).is_err());
        assert_eq!(fs::read(app.join("Discord.exe")).unwrap(), exe);
        assert_eq!(staged(&data).map(|s| s.0).as_deref(), Some("0.1.0.2498"));
        // Retrying once the installed exe is readable again picks the staged build right back up.
        fs::write(
            app.join("Discord.exe"),
            pe_version::fake_pe(Some((0, 1, 0, 2208))),
        )
        .unwrap();
        assert_eq!(
            apply(&data, &app).unwrap(),
            Applied::Installed("0.1.0.2498".into())
        );
        assert_eq!(staged(&data), None);
    }

    #[test]
    fn a_failed_swap_puts_every_file_back() {
        let t = tempfile::tempdir().unwrap();
        let (staged_dir, app) = (t.path().join("staged"), t.path().join("app"));
        fs::create_dir_all(staged_dir.join("sub")).unwrap();
        fs::create_dir_all(&app).unwrap();
        fs::write(staged_dir.join("a.dll"), "new a").unwrap();
        fs::write(staged_dir.join("sub").join("b.dll"), "new b").unwrap();
        fs::write(app.join("a.dll"), "old a").unwrap();
        // `sub` is a file in the app folder, so `sub/b.dll` cannot be moved in.
        fs::write(app.join("sub"), "a file").unwrap();
        assert!(swap(&staged_dir, &app).is_err());
        assert_eq!(fs::read_to_string(app.join("a.dll")).unwrap(), "old a");
        assert_eq!(
            fs::read_to_string(staged_dir.join("a.dll")).unwrap(),
            "new a"
        );
        assert!(!app.join("a.dll.phoecord-old").exists());
    }

    #[test]
    fn unpack_refuses_trailing_spaces_dots_and_duplicates() {
        // Windows strips a trailing space or dot when it opens a path: `.. ` would climb out,
        // and `Discord.exe ` would land on `Discord.exe`.
        for bad in [
            "files/.. /evil.exe",
            "files/.. ./evil.exe",
            "files/Discord.exe ",
            "files/sub./evil.exe",
            "files/sub /evil.exe",
        ] {
            let t = tempfile::tempdir().unwrap();
            let pkg = t.path().join("p.distro");
            fs::write(&pkg, package(&[(bad, b"x")])).unwrap();
            let e = unpack(&pkg, &t.path().join("out"), &AtomicBool::new(false));
            assert!(matches!(e, Err(Error::Unpack(_))), "{bad}: {e:?}");
        }
        // The same destination twice, differing only in case, replaces itself on Windows/macOS.
        let t = tempfile::tempdir().unwrap();
        let pkg = t.path().join("p.distro");
        fs::write(
            &pkg,
            package(&[("files/Discord.exe", b"one"), ("files/discord.exe", b"two")]),
        )
        .unwrap();
        let e = unpack(&pkg, &t.path().join("out"), &AtomicBool::new(false));
        assert!(matches!(e, Err(Error::Unpack(_))), "{e:?}");
    }

    /// An `Info.plist` for a macOS Phoenix bundle of `version`.
    fn plist(version: &str) -> String {
        format!(
            "<plist><dict>\
             <key>CFBundleIdentifier</key><string>com.hnc.Discord</string>\
             <key>CFBundleExecutable</key><string>Discord</string>\
             <key>CFBundleVersion</key><string>{version}</string>\
             </dict></plist>"
        )
    }

    #[test]
    fn applying_a_linux_or_macos_build_keeps_its_own_executable() {
        // Linux: the client is `bin/discord-phoenix`, not at the folder's top.
        let t = tempfile::tempdir().unwrap();
        let (data, app) = (t.path().join("data"), t.path().join("app"));
        fs::create_dir_all(app.join("bin")).unwrap();
        fs::write(app.join(LINUX_CLIENT), b"old").unwrap();
        fs::write(app.join(PACKAGING), br#"{"version": "2.0.1"}"#).unwrap();
        let pkg = package(&[
            ("files/bin/discord-phoenix", b"new"),
            (
                "files/discord-packaging.json",
                br#"{"channel": "stable", "version": "2.0.2"}"#,
            ),
        ]);
        let mut d = distro(&pkg);
        d.version = "2.0.2".into();
        d.url = "https://stable.dl2.discordapp.net/distro/full.distro".into();
        let no = AtomicBool::new(false);
        stage(&Fake::new(pkg), &d, &data, &no, Duration::ZERO, &mut |_| {}).unwrap();
        assert_eq!(
            apply(&data, &app).unwrap(),
            Applied::Installed("2.0.2".into())
        );
        assert_eq!(fs::read(app.join(LINUX_CLIENT)).unwrap(), b"new");

        // macOS: the client is inside `Discord.app`.
        let t = tempfile::tempdir().unwrap();
        let (data, app) = (t.path().join("data"), t.path().join("app"));
        let contents = app.join("Discord.app/Contents");
        fs::create_dir_all(contents.join("MacOS")).unwrap();
        fs::write(contents.join("Info.plist"), plist("2.0.1")).unwrap();
        fs::write(contents.join("MacOS/Discord"), b"old").unwrap();
        let new_plist = plist("2.0.2");
        let pkg = package(&[
            (
                "files/Discord.app/Contents/Info.plist",
                new_plist.as_bytes(),
            ),
            ("files/Discord.app/Contents/MacOS/Discord", b"new"),
        ]);
        let mut d = distro(&pkg);
        d.version = "2.0.2".into();
        d.url = "https://stable.dl2.discordapp.net/distro/full.distro".into();
        stage(&Fake::new(pkg), &d, &data, &no, Duration::ZERO, &mut |_| {}).unwrap();
        assert_eq!(
            apply(&data, &app).unwrap(),
            Applied::Installed("2.0.2".into())
        );
        assert_eq!(
            fs::read(contents.join("MacOS/Discord")).unwrap(),
            b"new",
            "the installed executable is not removed as a renamed old one"
        );
    }

    #[test]
    fn a_staged_build_of_another_system_never_replaces_the_installed_one() {
        let t = tempfile::tempdir().unwrap();
        let (data, app) = (t.path().join("data"), t.path().join("app"));
        fs::create_dir_all(&app).unwrap();
        let installed = pe_version::fake_pe(Some((2, 0, 1, 0)));
        fs::write(app.join("Discord.exe"), &installed).unwrap();
        let pkg = package(&[
            ("files/bin/discord-phoenix", b"linux"),
            (
                "files/discord-packaging.json",
                br#"{"channel": "stable", "version": "2.0.2"}"#,
            ),
        ]);
        let mut d = distro(&pkg);
        d.version = "2.0.2".into();
        d.url = "https://stable.dl2.discordapp.net/distro/full.distro".into();
        let no = AtomicBool::new(false);
        stage(&Fake::new(pkg), &d, &data, &no, Duration::ZERO, &mut |_| {}).unwrap();
        assert!(apply(&data, &app).is_err());
        assert_eq!(fs::read(app.join("Discord.exe")).unwrap(), installed);
        assert!(staged(&data).is_some(), "the staged build is kept");
    }

    #[test]
    fn a_package_without_a_client_is_not_downloaded_again() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let pkg = package(&[("files/readme.txt", b"no client here")]);
        let d = distro(&pkg);
        let no = AtomicBool::new(false);
        let e = stage(&Fake::new(pkg), &d, &data, &no, Duration::ZERO, &mut |_| {});
        assert!(matches!(e, Err(Error::Unpack(_))), "{e:?}");
        assert_eq!(staged(&data), None);
        // The next launch asks the network for nothing: the same hash is already known broken.
        let offline = Fake::new(Vec::new());
        *offline.fail.lock().unwrap() = RETRIES;
        let e = stage(&offline, &d, &data, &no, Duration::ZERO, &mut |_| {});
        assert!(matches!(e, Err(Error::Unpack(_))), "{e:?}");
        assert!(offline.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn a_staged_build_that_lost_a_file_is_staged_again() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let exe = pe_version::fake_pe(Some((0, 1, 0, 2498)));
        let pkg = package(&[("files/Discord.exe", &exe), ("files/modules/m.dll", b"m")]);
        let d = distro(&pkg);
        let no = AtomicBool::new(false);
        let ready = stage(
            &Fake::new(pkg.clone()),
            &d,
            &data,
            &no,
            Duration::ZERO,
            &mut |_| {},
        )
        .unwrap();
        fs::remove_file(ready.join("modules/m.dll")).unwrap();
        assert_eq!(staged(&data), None, "incomplete is not installable");
        let ready = stage(&Fake::new(pkg), &d, &data, &no, Duration::ZERO, &mut |_| {}).unwrap();
        assert!(ready.join("modules/m.dll").is_file());
        assert!(staged(&data).is_some());
    }

    #[test]
    fn an_interrupted_swap_is_put_back_from_its_journal() {
        let t = tempfile::tempdir().unwrap();
        let (staged_dir, app) = (t.path().join("staged"), t.path().join("app"));
        fs::create_dir_all(&staged_dir).unwrap();
        fs::create_dir_all(&app).unwrap();
        for (dir, name, text) in [
            (&staged_dir, "a.dll", "new a"),
            (&staged_dir, "b.dll", "new b"),
            (&staged_dir, "c.dll", "new c"),
            (&app, "a.dll", "old a"),
            (&app, "b.dll", "old b"),
        ] {
            fs::write(dir.join(name), text).unwrap();
        }
        let files: Vec<PathBuf> = ["a.dll", "b.dll", "c.dll"]
            .iter()
            .map(PathBuf::from)
            .collect();
        let journal = write_journal(&staged_dir, &app, &files).unwrap().unwrap();
        // The crash lands after `a.dll` was replaced and `c.dll` (new) moved in; `b.dll` waits.
        fs::rename(app.join("a.dll"), app.join("a.dll.phoecord-old")).unwrap();
        fs::rename(staged_dir.join("a.dll"), app.join("a.dll")).unwrap();
        fs::rename(staged_dir.join("c.dll"), app.join("c.dll")).unwrap();
        assert!(recover_swap(&app).unwrap());
        assert_eq!(fs::read_to_string(app.join("a.dll")).unwrap(), "old a");
        assert_eq!(fs::read_to_string(app.join("b.dll")).unwrap(), "old b");
        assert!(!app.join("c.dll").exists());
        assert_eq!(
            fs::read_to_string(staged_dir.join("a.dll")).unwrap(),
            "new a"
        );
        assert_eq!(
            fs::read_to_string(staged_dir.join("c.dll")).unwrap(),
            "new c"
        );
        assert!(!journal.exists());
        assert!(!recover_swap(&app).unwrap(), "nothing left to recover");
    }

    #[test]
    fn installing_beside_keeps_the_old_builds_data() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let app = t.path().join("DiscordPhoenix/app");
        fs::create_dir_all(&app).unwrap();
        let dest = beside_root(&app).join("2.0.3");
        fs::create_dir_all(dest.join("data")).unwrap();
        fs::write(dest.join("Discord.exe"), b"old").unwrap();
        fs::write(dest.join("data/keep.txt"), b"mine").unwrap();
        let exe = pe_version::fake_pe(Some((2, 0, 3, 0)));
        let pkg = package(&[("files/Discord.exe", &exe)]);
        let mut d = distro(&pkg);
        d.version = "2.0.3".into();
        d.url = "https://stable.dl2.discordapp.net/distro/full.distro".into();
        let no = AtomicBool::new(false);
        stage(&Fake::new(pkg), &d, &data, &no, Duration::ZERO, &mut |_| {}).unwrap();
        let (_, dir) = install_beside(&data, &app).unwrap().unwrap();
        assert_eq!(dir, dest);
        assert_eq!(fs::read(dir.join("Discord.exe")).unwrap(), exe);
        assert_eq!(fs::read(dir.join("data/keep.txt")).unwrap(), b"mine");
        // No backup folder is left beside the builds.
        let left: Vec<_> = fs::read_dir(app.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            !left.iter().any(|n| n.contains("phoecord-backup")),
            "{left:?}"
        );
    }

    #[test]
    fn a_beside_backup_left_by_a_crash_is_put_back() {
        let t = tempfile::tempdir().unwrap();
        let app = t.path().join("DiscordPhoenix/app");
        fs::create_dir_all(&app).unwrap();
        let root = beside_root(&app);
        fs::create_dir_all(&root).unwrap();
        let dest = root.join("2.0.3");
        // Cut off after the old build was moved aside, before the new one landed.
        let backup = app.parent().unwrap().join(".phoecord-backup-2.0.3");
        fs::create_dir_all(backup.join("data")).unwrap();
        fs::write(backup.join("Discord.exe"), b"old").unwrap();
        fs::write(backup.join("data/keep.txt"), b"mine").unwrap();
        recover_beside_backup(&dest, &root, "2.0.3");
        assert_eq!(fs::read(dest.join("Discord.exe")).unwrap(), b"old");
        assert_eq!(fs::read(dest.join("data/keep.txt")).unwrap(), b"mine");
        assert!(!backup.exists());
    }

    #[test]
    fn a_beside_build_whose_data_cannot_move_is_kept() {
        let t = tempfile::tempdir().unwrap();
        let app = t.path().join("DiscordPhoenix/app");
        fs::create_dir_all(&app).unwrap();
        let dir = beside_root(&app).join("2.0.1");
        fs::create_dir_all(dir.join("data")).unwrap();
        fs::write(dir.join("Discord.exe"), b"x").unwrap();
        fs::write(dir.join("data/keep.txt"), b"mine").unwrap();
        // A file where the release's data folder must be made: the data cannot move there.
        fs::write(beside_root(&app).join("data"), b"in the way").unwrap();
        assert!(remove_beside(&app, "2.0.1").is_err());
        assert_eq!(fs::read(dir.join("data/keep.txt")).unwrap(), b"mine");
    }

    #[test]
    fn the_client_of_each_system_is_found_by_its_own_layout() {
        let t = tempfile::tempdir().unwrap();
        let app = t.path();
        fs::create_dir_all(app.join("bin")).unwrap();
        fs::write(app.join(LINUX_CLIENT), b"linux").unwrap();
        fs::write(app.join("Discord.exe"), b"windows").unwrap();
        let contents = app.join("Discord.app/Contents");
        fs::create_dir_all(contents.join("MacOS")).unwrap();
        fs::write(contents.join("Info.plist"), plist("2.0.1")).unwrap();
        fs::write(contents.join("MacOS/Discord"), b"mac").unwrap();
        assert_eq!(
            client_for(app, Platform::Linux),
            Some(app.join(LINUX_CLIENT))
        );
        assert_eq!(
            client_for(app, Platform::Win),
            Some(app.join("Discord.exe"))
        );
        assert_eq!(
            client_for(app, Platform::Osx),
            Some(contents.join("MacOS/Discord"))
        );
        assert_eq!(client(app), client_for(app, Platform::current()));
    }

    #[test]
    fn finds_the_client_by_its_packaging_file() {
        let t = tempfile::tempdir().unwrap();
        let app = t.path();
        assert_eq!(client(app), None);
        fs::write(
            app.join("Discord.exe"),
            pe_version::fake_pe(Some((0, 1, 0, 1))),
        )
        .unwrap();
        fs::write(
            app.join("DiscordDevelopment.exe"),
            pe_version::fake_pe(Some((0, 1, 0, 2))),
        )
        .unwrap();
        assert_eq!(client(app), Some(app.join("DiscordDevelopment.exe")));
        fs::write(
            app.join("discord-packaging.json"),
            r#"{"runtime_executable": "Discord.exe"}"#,
        )
        .unwrap();
        assert_eq!(client(app), Some(app.join("Discord.exe")));
        fs::write(
            app.join("discord-packaging.json"),
            r#"{"runtime_executable": "..\\x.exe"}"#,
        )
        .unwrap();
        assert_eq!(client(app), Some(app.join("DiscordDevelopment.exe")));
    }

    #[test]
    fn the_manifest_falls_back_to_the_compiled_in_one() {
        let (m, why) = manifest(&Fake::new(Vec::new()));
        assert_eq!(m, Manifest::builtin());
        assert!(why.unwrap().contains("offline"));
        struct Bad;
        impl Http for Bad {
            fn get(&self, _: &str, _: u64) -> Result<Vec<u8>> {
                Ok(br#"{"desktop":{"windows":"x"}}"#.to_vec())
            }
            fn range(&self, _: &str, _: u64, _: u64) -> Result<Vec<u8>> {
                unreachable!()
            }
        }
        let (m, why) = manifest(&Bad);
        assert_eq!(m, Manifest::builtin());
        assert!(why.is_some());
    }
    #[test]
    fn unpack_refuses_reserved_names_and_crafted_entries() {
        for bad in [
            "files/CON",
            "files/con.txt",
            "files/PRN.dll",
            "files/AUX",
            "files/NUL.exe",
            "files/COM1",
            "files/com9.txt",
            "files/LPT1",
            "files/lpt9.dll",
            "files/sub/CON.txt",
            "files/version.dll",
            "files/sub/Version.DLL",
            "files/x.phoecord-old",
            "files/.phoecord-auto",
            "files/sub/.phoecord-auto",
            "files/data/keep.txt",
            "files/Data/keep.txt",
            "files/a|b",
            "files/a?b",
            "files/a<b",
            "files/a:b",
        ] {
            let t = tempfile::tempdir().unwrap();
            let pkg = t.path().join("p.distro");
            fs::write(&pkg, package(&[(bad, b"x")])).unwrap();
            let e = unpack(&pkg, &t.path().join("out"), &AtomicBool::new(false));
            assert!(matches!(e, Err(Error::Unpack(_))), "{bad}: {e:?}");
        }
        // Duplicates after normalising and case-folding, file/folder conflicts, and a
        // repeated skipped entry are all refused.
        for entries in [
            vec![("files/a/b", &b"1"[..]), ("files/A/B", &b"2"[..])],
            vec![("files/a", &b"1"[..]), ("files/a/b", &b"2"[..])],
            vec![("files/a/b", &b"1"[..]), ("files/a", &b"2"[..])],
            vec![
                ("delta_manifest.json", &b"{}"[..]),
                ("delta_manifest.json", &b"{}"[..]),
            ],
            vec![
                ("files/Discord.exe", &b"1"[..]),
                ("FILES/discord.exe", &b"2"[..]),
            ],
            vec![("files/./a", &b"1"[..]), ("files/a", &b"2"[..])],
        ] {
            let t = tempfile::tempdir().unwrap();
            let pkg = t.path().join("p.distro");
            fs::write(&pkg, package(&entries)).unwrap();
            let e = unpack(&pkg, &t.path().join("out"), &AtomicBool::new(false));
            assert!(matches!(e, Err(Error::Unpack(_))), "{entries:?}: {e:?}");
        }
        // Too deep, and a component too long.
        for path in [
            format!("files/{}x", "a/".repeat(MAX_DEPTH + 1)),
            format!("files/{}", "a".repeat(MAX_COMPONENT_LEN + 1)),
            format!("files/{}/x", "a".repeat(600)),
        ] {
            let t = tempfile::tempdir().unwrap();
            let mut tar = tar::Builder::new(Vec::new());
            let mut h = tar::Header::new_gnu();
            h.set_size(1);
            h.set_mode(0o644);
            tar.append_data(&mut h, &path, &b"x"[..]).unwrap();
            let raw = tar.into_inner().unwrap();
            let mut packed = Vec::new();
            brotli::BrotliCompress(&mut &raw[..], &mut packed, &Default::default()).unwrap();
            let pkg = t.path().join("p.distro");
            fs::write(&pkg, packed).unwrap();
            let e = unpack(&pkg, &t.path().join("out"), &AtomicBool::new(false));
            assert!(matches!(e, Err(Error::Unpack(_))), "{path}: {e:?}");
        }
        // A skipped entry's claimed size counts against the cap, before its bytes are read.
        let t = tempfile::tempdir().unwrap();
        let mut h = tar::Header::new_gnu();
        h.set_size(MAX_UNPACKED + 1);
        h.set_mode(0o644);
        h.set_entry_type(tar::EntryType::Regular);
        let name = &mut h.as_old_mut().name;
        name[..19].copy_from_slice(b"delta_manifest.json");
        h.set_cksum();
        let mut raw = h.as_bytes().to_vec();
        raw.extend_from_slice(&[0u8; 1024]);
        let mut packed = Vec::new();
        brotli::BrotliCompress(&mut &raw[..], &mut packed, &Default::default()).unwrap();
        let pkg = t.path().join("p.distro");
        fs::write(&pkg, packed).unwrap();
        let e = unpack(&pkg, &t.path().join("out"), &AtomicBool::new(false));
        assert!(matches!(e, Err(Error::Unpack(_))), "skipped size: {e:?}");
        // Every entry counts, folders and skipped ones included.
        let t = tempfile::tempdir().unwrap();
        let mut tar = tar::Builder::new(Vec::new());
        for i in 0..=MAX_ENTRIES {
            let mut h = tar::Header::new_gnu();
            h.set_size(0);
            h.set_mode(0o644);
            h.set_entry_type(tar::EntryType::Regular);
            tar.append_data(&mut h, format!("delta/{i}"), &b""[..])
                .unwrap();
        }
        let raw = tar.into_inner().unwrap();
        let mut packed = Vec::new();
        let params = brotli::enc::BrotliEncoderParams {
            quality: 1,
            ..Default::default()
        };
        brotli::BrotliCompress(&mut &raw[..], &mut packed, &params).unwrap();
        let pkg = t.path().join("p.distro");
        fs::write(&pkg, packed).unwrap();
        let e = unpack(&pkg, &t.path().join("out"), &AtomicBool::new(false));
        assert!(matches!(e, Err(Error::Unpack(_))), "entry count: {e:?}");
    }

    #[test]
    fn a_tampered_or_unmarked_staged_build_is_never_installed() {
        let t = tempfile::tempdir().unwrap();
        let (data, app) = (t.path().join("data"), t.path().join("DiscordPhoenix/app"));
        fs::create_dir_all(&app).unwrap();
        let exe = pe_version::fake_pe(Some((0, 1, 0, 2498)));
        let pkg = package(&[("files/Discord.exe", &exe), ("files/m.dll", b"module")]);
        let d = distro(&pkg);
        let no = AtomicBool::new(false);
        let stage_it = |data: &Path| {
            stage(
                &Fake::new(pkg.clone()),
                &d,
                data,
                &no,
                Duration::ZERO,
                &mut |_| {},
            )
            .unwrap()
        };
        // Same size, different bytes: the marker's hashes refuse it in both directions.
        let ready = stage_it(&data);
        fs::write(ready.join("m.dll"), b"tamper").unwrap();
        assert!(apply(&data, &app).is_err(), "tampered module");
        assert!(install_beside(&data, &app).is_err(), "tampered module");
        assert!(!app.join("Discord.exe").exists());
        // An added reserved file is refused too.
        let ready = stage_it(&data);
        fs::write(ready.join("version.dll"), b"planted").unwrap();
        assert!(apply(&data, &app).is_err(), "planted version.dll");
        // No marker: refused, not installed.
        let ready = stage_it(&data);
        fs::remove_file(verified_marker(&data, &d.version)).unwrap();
        assert_eq!(staged(&data), None);
        assert!(apply(&data, &app).is_err(), "no marker");
        assert!(ready.join("Discord.exe").is_file(), "kept for re-staging");
        // A forged old-style `.chosen` in staging does not authorise a downgrade.
        stage_it(&data);
        fs::write(legacy_chosen_marker(&data, &d.version), b"").unwrap();
        fs::write(
            app.join("Discord.exe"),
            pe_version::fake_pe(Some((0, 1, 0, 3000))),
        )
        .unwrap();
        assert_eq!(
            apply(&data, &app).unwrap(),
            Applied::Kept("0.1.0.2498".into()),
            "the planted .chosen is ignored"
        );
    }

    #[test]
    fn a_package_reporting_another_version_or_channel_is_not_staged() {
        let t = tempfile::tempdir().unwrap();
        let no = AtomicBool::new(false);
        // The executable reports 2.0.2, the distro names 2.0.3.
        let exe = pe_version::fake_pe(Some((2, 0, 2, 0)));
        let pkg = package(&[("files/Discord.exe", &exe)]);
        let mut d = distro(&pkg);
        d.version = "2.0.3".into();
        d.url = "https://stable.dl2.discordapp.net/distro/full.distro".into();
        let e = stage(
            &Fake::new(pkg),
            &d,
            &t.path().join("data"),
            &no,
            Duration::ZERO,
            &mut |_| {},
        );
        assert!(matches!(e, Err(Error::Unpack(_))), "version: {e:?}");
        // A canary executable in a stable package.
        let exe = pe_version::fake_pe(Some((2, 0, 3, 0)));
        let pkg = package(&[("files/DiscordCanary.exe", &exe)]);
        let mut d = distro(&pkg);
        d.version = "2.0.3".into();
        d.url = "https://stable.dl2.discordapp.net/distro/full.distro".into();
        let e = stage(
            &Fake::new(pkg),
            &d,
            &t.path().join("data2"),
            &no,
            Duration::ZERO,
            &mut |_| {},
        );
        assert!(matches!(e, Err(Error::Unpack(_))), "channel: {e:?}");
    }

    #[test]
    fn nothing_automatic_goes_below_the_version_floor() {
        let t = tempfile::tempdir().unwrap();
        let (data, app) = (t.path().join("data"), t.path().join("DiscordPhoenix/app"));
        fs::create_dir_all(&app).unwrap();
        let no = AtomicBool::new(false);
        let stage_version = |version: (u16, u16, u16, u16), text: &str| {
            let exe = pe_version::fake_pe(Some(version));
            let pkg = package(&[("files/Discord.exe", &exe)]);
            let mut d = distro(&pkg);
            d.version = text.into();
            d.url = "https://stable.dl2.discordapp.net/distro/full.distro".into();
            stage(&Fake::new(pkg), &d, &data, &no, Duration::ZERO, &mut |_| {}).unwrap();
        };
        stage_version((2, 0, 3, 0), "2.0.3");
        install_beside(&data, &app).unwrap().unwrap();
        remove_beside(&app, "2.0.3").unwrap();
        // The floor stays after the build is removed: 2.0.2 beside is a downgrade.
        stage_version((2, 0, 2, 0), "2.0.2");
        assert!(install_beside(&data, &app).is_err(), "below the floor");
        assert!(beside_builds(&app).is_empty());
        // The user's explicit pick, bound to this staged build, is the only way back.
        mark_chosen(&data, "2.0.2").unwrap();
        let (version, _) = install_beside(&data, &app).unwrap().unwrap();
        assert_eq!(version, "2.0.2");
        // And applying below the floor without a pick keeps the installed build.
        stage_version((2, 0, 2, 0), "2.0.2");
        fs::write(
            app.join("Discord.exe"),
            pe_version::fake_pe(Some((2, 0, 1, 0))),
        )
        .unwrap();
        assert_eq!(apply(&data, &app).unwrap(), Applied::Kept("2.0.2".into()));
    }

    #[test]
    fn manifest_redirects_stay_on_discords_hosts() {
        let first = "https://discord.com/api/updates/distributions/phoenix/manifests/latest";
        assert!(redirect_allowed(first, first));
        assert!(redirect_allowed(
            first,
            "https://canary.discord.com/manifest"
        ));
        assert!(redirect_allowed(
            first,
            "https://stable.dl2.discordapp.net/full.distro"
        ));
        for bad in [
            "https://example.com/manifest",
            "https://discord.com.example.com/manifest",
            "https://evildiscord.com/manifest",
            "http://discord.com/manifest",
            "https://discord.com@evil.example/manifest",
            "https://discord.com:8443/manifest",
        ] {
            assert!(!redirect_allowed(first, bad), "{bad}");
        }
        // The compiled-in manifest URL may only stay on its own host.
        assert!(redirect_allowed(
            supported::MANIFEST_URL,
            supported::MANIFEST_URL
        ));
        assert!(!redirect_allowed(
            supported::MANIFEST_URL,
            "https://discord.com/manifest"
        ));
        assert_eq!(
            resolve_redirect(first, "/api/other").as_deref(),
            Some("https://discord.com/api/other")
        );
        assert_eq!(resolve_redirect(first, "//evil.example/x"), None);
        assert_eq!(resolve_redirect(first, "relative"), None);
    }

    #[cfg(unix)]
    #[test]
    fn marks_are_never_written_through_a_symlink() {
        let t = tempfile::tempdir().unwrap();
        let victim = t.path().join("victim.txt");
        fs::write(&victim, b"mine").unwrap();
        let mark = t.path().join(".phoecord-auto");
        std::os::unix::fs::symlink(&victim, &mark).unwrap();
        write_mark_new(&mark).unwrap();
        assert_eq!(fs::read(&victim).unwrap(), b"mine");
        assert!(!is_symlink(&mark) && mark.is_file());
        let cache = t.path().join("cache");
        std::os::unix::fs::symlink(&victim, &cache).unwrap();
        write_atomic(&cache, b"result").unwrap();
        assert_eq!(fs::read(&victim).unwrap(), b"mine");
        assert_eq!(fs::read(&cache).unwrap(), b"result");
    }
}

#[cfg(test)]
mod linux_tests {
    use super::*;

    #[test]
    fn the_manifest_url_names_the_platform() {
        let url = latest_url_for(Release::Stable, Platform::Linux);
        assert!(url.contains("channel=stable&platform=linux&arch="), "{url}");
        assert!(latest_url_for(Release::Canary, Platform::Osx).contains("platform=osx"));
        assert!(latest_url_for(Release::Ptb, Platform::Win).contains("platform=win"));
        assert_eq!(
            latest_url(Release::Stable),
            latest_url_for(Release::Stable, Platform::current())
        );
    }

    #[test]
    fn linux_build_has_its_client_in_bin() {
        let t = tempfile::tempdir().unwrap();
        assert!(client(t.path()).is_none());
        fs::create_dir_all(t.path().join("bin")).unwrap();
        fs::write(t.path().join(LINUX_CLIENT), b"\x7fELF").unwrap();
        assert_eq!(client(t.path()), Some(t.path().join("bin/discord-phoenix")));
    }

    #[cfg(unix)]
    #[test]
    fn unpack_masks_modes_and_refuses_links() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let build = |mode: u32, link: bool| {
            let mut tar = tar::Builder::new(Vec::new());
            let mut h = tar::Header::new_gnu();
            h.set_size(3);
            h.set_mode(mode);
            h.set_entry_type(tar::EntryType::Regular);
            tar.append_data(&mut h, "files/bin/discord-phoenix", &b"elf"[..])
                .unwrap();
            if link {
                // Even a link that stays inside the build is refused, on every OS.
                let mut l = tar::Header::new_gnu();
                l.set_entry_type(tar::EntryType::Symlink);
                l.set_size(0);
                tar.append_link(&mut l, "files/libx.so", "bin/discord-phoenix")
                    .unwrap();
            }
            let raw = tar.into_inner().unwrap();
            let mut packed = Vec::new();
            brotli::BrotliCompress(&mut &raw[..], &mut packed, &Default::default()).unwrap();
            packed
        };
        let pkg = t.path().join("p.distro");
        fs::write(&pkg, build(0o777, false)).unwrap();
        let out = t.path().join("out");
        unpack(&pkg, &out, &AtomicBool::new(false)).unwrap();
        let mode = fs::metadata(out.join("bin/discord-phoenix"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o7777,
            0o755,
            "group/other write and setuid are masked"
        );
        assert!(client(&out).is_some());
        fs::write(&pkg, build(0o4755, false)).unwrap();
        let out = t.path().join("out2");
        unpack(&pkg, &out, &AtomicBool::new(false)).unwrap();
        let mode = fs::metadata(out.join("bin/discord-phoenix"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o7777, 0o755);
        fs::write(&pkg, build(0o755, true)).unwrap();
        assert!(matches!(
            unpack(&pkg, &t.path().join("out3"), &AtomicBool::new(false)),
            Err(Error::Unpack(_))
        ));
    }

    #[test]
    fn floor_takes_the_highest_of_duplicate_keys() {
        let t = tempfile::tempdir().unwrap();
        let app = t.path().join("DiscordPhoenix").join("app");
        std::fs::create_dir_all(app.parent().unwrap()).unwrap();
        std::fs::write(
            t.path().join("DiscordPhoenix").join(VERSION_FLOOR),
            "stable 2.0.100\nstable 2.0.200\nstable 2.0.150\n",
        )
        .unwrap();
        assert_eq!(
            version_floor(&app, Some(Release::Stable)).as_deref(),
            Some("2.0.200")
        );
        raise_floor(&app, Some(Release::Stable), "2.0.180");
        assert_eq!(
            version_floor(&app, Some(Release::Stable)).as_deref(),
            Some("2.0.200")
        );
    }

    #[test]
    fn forget_staged_refuses_a_traversing_version() {
        let t = tempfile::tempdir().unwrap();
        let victim = t.path().join("victim");
        std::fs::create_dir_all(&victim).unwrap();
        std::fs::write(victim.join("keep.txt"), "keep").unwrap();
        forget_staged(t.path(), "../victim");
        assert!(victim.join("keep.txt").exists());
    }

    #[test]
    fn read_regular_refuses_oversized_files() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("big");
        std::fs::write(&f, vec![b'x'; (READ_REGULAR_LIMIT + 1) as usize]).unwrap();
        assert!(read_regular(&f).is_none());
    }

    #[test]
    fn swap_failure_does_not_resurrect_a_stale_copy() {
        let t = tempfile::tempdir().unwrap();
        let staged = t.path().join("staged");
        let app = t.path().join("app");
        std::fs::create_dir_all(&staged).unwrap();
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(staged.join("a.txt"), "new a").unwrap();
        std::fs::write(staged.join("b.txt"), "new b").unwrap();
        // A stale moved-aside copy of a file that is not installed, and a
        // folder where b.txt must land so the swap fails after a.txt moved.
        std::fs::write(app.join(format!("a.txt{OLD_SUFFIX}")), "stale a").unwrap();
        std::fs::create_dir_all(app.join("b.txt")).unwrap();
        assert!(swap(&staged, &app).is_err());
        assert!(!app.join("a.txt").exists(), "stale copy resurrected");
        assert_eq!(
            std::fs::read_to_string(staged.join("a.txt")).unwrap(),
            "new a"
        );
    }
}
