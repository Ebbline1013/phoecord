//! The theme's background picture over loopback HTTP (task 3.1.4).
//!
//! The client's image element loads a picture from a URL with the client's own HTTP stack
//! ([`crate::hooks::image`]); it has no way to read a file. So the loader serves the one picture
//! `theme.toml`'s `[background]` names on `127.0.0.1`, on a port the system picks, and draws
//! `http://127.0.0.1:<port>/phoecord/background/<token>.<ext>` behind the client
//! ([`crate::hooks::background`]).
//!
//! - Only the current picture's path is answered (`404` for anything else). The token changes
//!   with every picture, so the client's image cache, keyed by URL, never shows an old one.
//! - Only `GET` and `HEAD`, one request per connection, a short read timeout, a request line of
//!   at most [`MAX_REQUEST`] bytes. The listener is bound to `127.0.0.1` only, answers a `Host`
//!   of `127.0.0.1:<port>` only (a name that resolves here is not this server), and takes
//!   [`MAX_CONNECTIONS`] connections at a time, each on a thread of its own, so one slow or
//!   silent connection cannot hold the picture up. The icons and previews are under a token of
//!   the same kind, so knowing the port is not knowing their URLs.
//! - A picture larger than [`MAX_PICTURE`] is refused.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The largest picture served.
pub const MAX_PICTURE: u64 = 32 * 1024 * 1024;
/// The largest frame of an animated picture that is played, in pixels: 4K. A frame of it is 32 MB.
pub const MAX_ANIMATION_PIXELS: u64 = 3840 * 2160;
/// The longest request head read.
pub const MAX_REQUEST: usize = 8 * 1024;
/// The most connections answered at once; the rest are turned away at once.
pub const MAX_CONNECTIONS: usize = 32;
/// The whole request head, however slowly it arrives: a connection trickling
/// a byte at a time inside each read's own timeout still ends here.
const READ_DEADLINE: Duration = Duration::from_secs(5);

/// The wait after a failed accept, from the wait before it: doubling from
/// 10 ms to a second at most, and reset by the next accept that succeeds.
fn next_backoff(before: Duration) -> Duration {
    if before.is_zero() {
        Duration::from_millis(10)
    } else {
        (before * 2).min(Duration::from_secs(1))
    }
}
const PREFIX: &str = "/phoecord/background/";
/// Where [`serve_icons`] answers.
const ICONS: &str = "/phoecord/icons/";

#[derive(Clone)]
struct Served {
    /// The URL path, `PREFIX<token>.<ext>`.
    path: String,
    mime: &'static str,
    bytes: Arc<Vec<u8>>,
}

/// The served picture and the URL it is drawn from.
#[derive(Clone)]
pub struct PictureServer {
    port: u16,
    current: Arc<Mutex<Option<Served>>>,
}

/// The `Content-Type` of a picture file, by its extension.
pub fn mime_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" | "apng" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return None,
    })
}

/// A token nobody can guess: 128 bits from the system, written in hex. The clock, the
/// process and a count are mixed in only when the system gives nothing, which is still no
/// worse than the time-based token this replaced.
pub(crate) fn random_token() -> String {
    let mut bytes = [0u8; 16];
    if !system_random(&mut bytes) {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let seed = nanos
            ^ u128::from(std::process::id()) << 64
            ^ u128::from(COUNT.fetch_add(1, Ordering::Relaxed)) << 32
            ^ (bytes.as_ptr() as usize as u128) << 96;
        bytes = seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835)
            .rotate_left(23)
            .to_le_bytes();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(unix)]
fn system_random(bytes: &mut [u8]) -> bool {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(bytes))
        .is_ok()
}

#[cfg(windows)]
fn system_random(bytes: &mut [u8]) -> bool {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        /// `BCryptGenRandom` with no algorithm handle and the system-preferred generator.
        fn BCryptGenRandom(
            algorithm: *mut std::ffi::c_void,
            buffer: *mut u8,
            len: u32,
            flags: u32,
        ) -> i32;
    }
    // `BCRYPT_USE_SYSTEM_PREFERRED_RNG`.
    // SAFETY: the buffer is the caller's and `len` is its length.
    unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            0x0000_0002,
        ) == 0
    }
}

#[cfg(not(any(unix, windows)))]
fn system_random(_bytes: &mut [u8]) -> bool {
    false
}

impl PictureServer {
    /// Binds `127.0.0.1:0` and answers on a thread of its own, serving nothing until
    /// [`PictureServer::set`].
    pub fn start() -> std::io::Result<PictureServer> {
        let current: Arc<Mutex<Option<Served>>> = Arc::default();
        let served = current.clone();
        let port = listen("phoecord-background", move |target| {
            served
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
                .filter(|s| s.path == target)
        })?;
        Ok(PictureServer { port, current })
    }

    /// Serves the picture at `path` from now on (`None`: nothing), and returns its URL.
    pub fn set(&self, path: Option<&Path>) -> Result<Option<String>, String> {
        let served = match self.read_picture(path) {
            Ok(served) => served,
            Err(why) => {
                // Nothing is served for a picture that could not be read:
                // the one before it is not left up under its old URL.
                *self.current.lock().unwrap_or_else(PoisonError::into_inner) = None;
                return Err(why);
            }
        };
        let url = served.as_ref().map(|s| self.url_of(&s.path));
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = served;
        Ok(url)
    }

    fn read_picture(&self, path: Option<&Path>) -> Result<Option<Served>, String> {
        let served = match path {
            None => None,
            Some(path) => {
                let mime = mime_of(path).ok_or("not a png, jpg, webp or gif picture")?;
                // The cap is on the read itself, not on a size checked before it: a
                // picture that grows or is swapped between the two is still refused.
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .and_then(|file| file.take(MAX_PICTURE + 1).read_to_end(&mut bytes))
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                if bytes.len() as u64 > MAX_PICTURE {
                    return Err(format!(
                        "{}: larger than {} MB",
                        path.display(),
                        MAX_PICTURE / 1024 / 1024
                    ));
                }
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
                Some(Served {
                    path: format!("{PREFIX}{}.{}", random_token(), ext.to_ascii_lowercase()),
                    mime,
                    bytes: Arc::new(bytes),
                })
            }
        };
        Ok(served)
    }

    /// The URL of the picture served now.
    pub fn url(&self) -> Option<String> {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|s| self.url_of(&s.path))
    }

    fn url_of(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
}

/// Binds `127.0.0.1:0` and answers there, on a thread called `name`, with what `find` has for a
/// request's path. Returns the port.
fn listen(
    name: &str,
    find: impl Fn(&str) -> Option<Served> + Send + Sync + 'static,
) -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let find = Arc::new(find);
    let name = name.to_string();
    std::thread::Builder::new()
        .name(name.clone())
        .spawn(move || {
            let live = Arc::new(AtomicUsize::new(0));
            let mut backoff = Duration::ZERO;
            for stream in listener.incoming() {
                let stream = match stream {
                    Ok(stream) => {
                        backoff = Duration::ZERO;
                        stream
                    }
                    Err(_) => {
                        // A failed accept (out of handles) must not spin:
                        // wait, longer each time, until one succeeds.
                        backoff = next_backoff(backoff);
                        std::thread::sleep(backoff);
                        continue;
                    }
                };
                // One thread a connection, and only so many: a connection that says
                // nothing holds its own thread for its timeout, not the server.
                if live.fetch_add(1, Ordering::AcqRel) >= MAX_CONNECTIONS {
                    live.fetch_sub(1, Ordering::AcqRel);
                    let mut stream = stream;
                    let _ = stream.write_all(
                        b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\
                          Connection: close\r\n\r\n",
                    );
                    continue;
                }
                let (find, live, counted) = (find.clone(), live.clone(), live.clone());
                let spawned = std::thread::Builder::new()
                    .name(name.clone())
                    .spawn(move || {
                        let _ = answer(stream, port, &*find);
                        live.fetch_sub(1, Ordering::AcqRel);
                    });
                if spawned.is_err() {
                    counted.fetch_sub(1, Ordering::AcqRel);
                }
            }
        })?;
    Ok(port)
}

/// Serves the small pictures PhoeCord draws itself: `icon` makes the PNG of a file name, or
/// `None` (`404`). Returns what their URLs begin with.
pub fn serve_icons(
    icon: impl Fn(&str) -> Option<Vec<u8>> + Send + Sync + 'static,
) -> std::io::Result<String> {
    // Under a token, as the background picture is: the names (`we<id>.png`) are guessable,
    // and another program of this computer that finds the port must not fetch the previews.
    let prefix = format!("{ICONS}{}/", random_token());
    let under = prefix.clone();
    let port = listen("phoecord-icons", move |target| {
        let bytes = icon(target.strip_prefix(&under)?)?;
        Some(Served {
            path: target.to_string(),
            mime: "image/png",
            bytes: Arc::new(bytes),
        })
    })?;
    Ok(format!("http://127.0.0.1:{port}{prefix}"))
}

/// Whether `url` is one [`PictureServer`] or [`serve_icons`] hands out: loopback HTTP on a port,
/// under its prefix.
pub fn is_served_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://127.0.0.1:") else {
        return false;
    };
    let Some((port, path)) = rest.split_once('/') else {
        return false;
    };
    let token = |text: &str| text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit());
    let path = format!("/{path}");
    let shaped = match path.strip_prefix(PREFIX) {
        // `<token>.<ext>` of the background picture.
        Some(rest) => rest
            .split_once('.')
            .is_some_and(|(made, ext)| token(made) && !ext.is_empty() && !ext.contains(['/', '.'])),
        // `<token>/<name>` of the icons and previews.
        None => path
            .strip_prefix(ICONS)
            .and_then(|rest| rest.split_once('/'))
            .is_some_and(|(made, name)| {
                token(made)
                    && !name.is_empty()
                    && !name.starts_with('.')
                    && !name.contains("..")
                    && !name.contains("//")
            }),
    };
    !port.is_empty()
        && port.len() <= 5
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u32>().is_ok_and(|n| (1..=65535).contains(&n))
        && shaped
        && url.len() <= 256
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
}

fn answer(
    stream: TcpStream,
    port: u16,
    find: &impl Fn(&str) -> Option<Served>,
) -> std::io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    // The whole head within one deadline, not a timeout per read: a
    // connection trickling a byte at a time would otherwise hold its
    // thread (and one of the few places) for as long as it likes.
    let deadline = Instant::now() + READ_DEADLINE;
    let mut reader = stream.try_clone()?;
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while head.len() < MAX_REQUEST
        && !head.windows(4).any(|w| w == b"\r\n\r\n")
        && !head.windows(2).any(|w| w == b"\n\n")
    {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        reader.set_read_timeout(Some(left))?;
        let room = (MAX_REQUEST - head.len()).min(chunk.len());
        match reader.read(&mut chunk[..room])? {
            0 => break,
            n => head.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&head);
    let mut lines = head.lines();
    let line = lines.next().unwrap_or_default().to_string();
    // The rest of the head, up to the blank line: only the `Host` is kept. It must be this
    // server's own address, so a page of another origin that points a name at 127.0.0.1
    // (DNS rebinding) is not answered with the picture.
    let mut host: Option<String> = None;
    for header in lines {
        if header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.trim().eq_ignore_ascii_case("host")
        {
            // A second `Host` is no host at all.
            host = match host {
                None => Some(value.trim().to_string()),
                Some(_) => Some(String::new()),
            };
        }
    }
    let mut stream = stream;
    if host.as_deref() != Some(format!("127.0.0.1:{port}").as_str()) {
        stream.write_all(
            b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )?;
        return stream.flush();
    }
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let found = target.starts_with('/').then(|| find(target)).flatten();
    match (method, found) {
        ("GET" | "HEAD", Some(s)) => {
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
                 X-Content-Type-Options: nosniff\r\n\
                 Cache-Control: max-age=31536000, immutable\r\nConnection: close\r\n\r\n",
                s.mime,
                s.bytes.len()
            )?;
            if method == "GET" {
                stream.write_all(&s.bytes)?;
            }
        }
        ("GET" | "HEAD", None) => {
            stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )?;
        }
        _ => {
            stream.write_all(
                b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )?;
        }
    }
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(url: &str, method: &str) -> (String, Vec<u8>) {
        let rest = url.strip_prefix("http://").unwrap();
        let (host, path) = rest.split_once('/').unwrap();
        let mut s = TcpStream::connect(host).unwrap();
        write!(s, "{method} /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        let split = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&all[..split]).into_owned();
        (head, all[split + 4..].to_vec())
    }

    fn temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phoecord-serve-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn serves_the_current_picture_only_and_a_new_one_gets_a_new_url() {
        let server = PictureServer::start().unwrap();
        assert_eq!(server.url(), None);
        let first = temp("a.png", b"\x89PNG first");
        let url = server.set(Some(&first)).unwrap().unwrap();
        assert!(is_served_url(&url), "{url}");
        assert_eq!(server.url().as_deref(), Some(url.as_str()));
        let (head, body) = get(&url, "GET");
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.contains("Content-Type: image/png"));
        assert_eq!(body, b"\x89PNG first");
        let (head, body) = get(&url, "HEAD");
        assert!(head.starts_with("HTTP/1.1 200"));
        assert!(body.is_empty());

        let second = temp("b.JPG", b"jpeg bytes");
        let next = server.set(Some(&second)).unwrap().unwrap();
        assert_ne!(next, url);
        assert!(next.ends_with(".jpg"));
        assert!(get(&url, "GET").0.starts_with("HTTP/1.1 404"));
        let (head, body) = get(&next, "GET");
        assert!(head.contains("image/jpeg"));
        assert_eq!(body, b"jpeg bytes");
        assert!(get(&next, "POST").0.starts_with("HTTP/1.1 405"));

        assert_eq!(server.set(None).unwrap(), None);
        assert!(get(&next, "GET").0.starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn icons_are_made_by_name_and_only_under_their_own_path() {
        let base = serve_icons(|name| (name == "a.png").then(|| b"icon".to_vec())).unwrap();
        let url = format!("{base}a.png");
        assert!(is_served_url(&url), "{url}");
        let (head, body) = get(&url, "GET");
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.contains("image/png"));
        assert_eq!(body, b"icon");
        for other in [
            format!("{base}b.png"),
            url.replace("/icons/", "/background/"),
        ] {
            assert!(get(&other, "GET").0.starts_with("HTTP/1.1 404"), "{other}");
        }
    }

    /// Only this server's own `Host` is answered, the icons need their token, and a
    /// connection that says nothing does not hold the next one up.
    #[test]
    fn another_host_is_refused_and_a_silent_connection_blocks_nothing() {
        let server = PictureServer::start().unwrap();
        let url = server.set(Some(&temp("c.png", b"png"))).unwrap().unwrap();
        let rest = url.strip_prefix("http://").unwrap();
        let (host, path) = rest.split_once('/').unwrap();
        for head in [
            format!("GET /{path} HTTP/1.1\r\nHost: example.com\r\n\r\n"),
            format!(
                "GET /{path} HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
                host.rsplit(':').next().unwrap()
            ),
            format!("GET /{path} HTTP/1.1\r\n\r\n"),
            format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nHost: {host}\r\n\r\n"),
        ] {
            let mut s = TcpStream::connect(host).unwrap();
            s.write_all(head.as_bytes()).unwrap();
            let mut all = Vec::new();
            s.read_to_end(&mut all).unwrap();
            assert!(
                String::from_utf8_lossy(&all).starts_with("HTTP/1.1 403"),
                "{head:?}"
            );
        }
        // Silent, and held open while a real request is answered.
        let _silent = TcpStream::connect(host).unwrap();
        assert_eq!(get(&url, "GET").1, b"png");

        let base = serve_icons(|name| (name == "a.png").then(|| b"icon".to_vec())).unwrap();
        let bare = base
            .split("/icons/")
            .next()
            .map(|head| format!("{head}/icons/a.png"))
            .unwrap();
        assert!(get(&bare, "GET").0.starts_with("HTTP/1.1 404"), "{bare}");
        assert_ne!(random_token(), random_token());
        assert_eq!(random_token().len(), 32);
    }

    #[test]
    fn a_failing_accept_waits_longer_each_time_up_to_a_second() {
        let mut wait = Duration::ZERO;
        let mut waits = Vec::new();
        for _ in 0..9 {
            wait = next_backoff(wait);
            waits.push(wait.as_millis());
        }
        assert_eq!(waits, [10, 20, 40, 80, 160, 320, 640, 1000, 1000]);
    }

    #[test]
    fn refuses_what_is_not_a_picture_or_missing() {
        let server = PictureServer::start().unwrap();
        assert!(server.set(Some(&temp("notes.txt", b"x"))).is_err());
        assert!(server.set(Some(Path::new("/nowhere/x.png"))).is_err());
        assert_eq!(server.url(), None);
    }

    #[test]
    fn a_picture_over_the_cap_is_refused_by_the_read() {
        let server = PictureServer::start().unwrap();
        let big = temp("big.png", b"");
        std::fs::File::options()
            .write(true)
            .open(&big)
            .unwrap()
            .set_len(MAX_PICTURE + 1)
            .unwrap();
        let why = server.set(Some(&big)).unwrap_err();
        assert!(why.contains("larger than"), "{why}");
        assert_eq!(server.url(), None);
    }

    #[test]
    fn only_its_own_urls_are_served_urls() {
        assert!(is_served_url(
            "http://127.0.0.1:51234/phoecord/background/0123456789abcdef0123456789abcdef.png"
        ));
        for bad in [
            "https://127.0.0.1:51234/phoecord/background/a.png",
            "http://127.0.0.1/phoecord/background/a.png",
            "http://127.0.0.1:51234/other/a.png",
            "http://localhost:51234/phoecord/background/a.png",
            "http://127.0.0.1:51234/phoecord/background/a b.png",
            "http://127.0.0.1:5a/phoecord/background/a.png",
            "http://127.0.0.1:51234/phoecord/background/a.png",
            "http://127.0.0.1:51234/phoecord/icons/we1.png",
        ] {
            assert!(!is_served_url(bad), "{bad}");
        }
    }
}
