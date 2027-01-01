//! Big downloads that fail on silence, not on the clock.
//!
//! A whole-request timeout kills a healthy download on a slow line (a 49 MB zip on 1 Mbit/s needs
//! 6 minutes) and still lets a dead one hang until it ends. Here a transfer may take as long as
//! bytes keep arriving: [`download`] fails when nothing came for `stall`, tries again once
//! (continuing from the bytes it already has; a server that ignores the range costs a
//! re-read), and says which of
//! the two things happened ([`Failure::Stalled`] vs [`Failure::Open`], whose text the caller
//! writes: "timed out", "refused", ...). The HTTP client stays the caller's; this module only
//! asks for a reader that starts at a byte offset.
//!
//! The stall is measured by a thread that does the blocking reads and sends each chunk over a
//! channel; a reader that stops answering is left behind (it ends with its socket) and the
//! caller moves on, so no client has to support per-read timeouts. Left-behind readers are
//! capped ([`MAX_READERS`]): a server that stalls every answer must not pile up a thread and
//! a socket per try for as long as the process lives, so past the cap a download fails at
//! once ([`Failure::TooManyStalled`]) instead of opening another connection it would also
//! have to abandon. Waiting for a left-behind reader instead could wait for its socket's
//! whole lifetime, which is the hang this module exists to escape.

use std::io::{self, Read};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::Duration;

/// Bytes handed over at once.
const CHUNK: usize = 64 * 1024;

/// Reader threads at once, the one being read and the stalled ones left behind together.
/// One download needs one (its retries one more per stalled try), so this leaves room for a
/// few downloads to stall and retry while still bounding what a hostile or dead server can
/// make the process hold.
pub const MAX_READERS: usize = 8;

/// The process-wide count behind [`MAX_READERS`].
fn readers() -> &'static Arc<PumpLimiter> {
    static READERS: OnceLock<Arc<PumpLimiter>> = OnceLock::new();
    READERS.get_or_init(|| Arc::new(PumpLimiter::new(MAX_READERS)))
}

/// How many reader threads may live at once. A slot is held from before the request is made
/// until the reader thread ends — which, for a stalled reader, is when its socket finally
/// does — so the count covers the threads nobody is waiting for any more.
struct PumpLimiter {
    live: AtomicUsize,
    cap: usize,
}

impl PumpLimiter {
    fn new(cap: usize) -> PumpLimiter {
        PumpLimiter {
            live: AtomicUsize::new(0),
            cap,
        }
    }

    /// A slot, or `None` when `cap` readers already live. Never waits.
    fn acquire(self: &Arc<Self>) -> Option<Slot> {
        let mut live = self.live.load(Ordering::Acquire);
        loop {
            if live >= self.cap {
                return None;
            }
            match self.live.compare_exchange_weak(
                live,
                live + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Some(Slot {
                        limiter: Arc::clone(self),
                    });
                }
                Err(now) => live = now,
            }
        }
    }
}

/// One reader's place under the cap, given back when the reader thread ends.
struct Slot {
    limiter: Arc<PumpLimiter>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.limiter.live.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What `open` of [`download`] returns for one attempt.
pub struct Opened {
    /// The body, from the requested offset when `resumed`, else from byte 0.
    pub reader: Box<dyn Read + Send>,
    /// The server answered the range (HTTP 206): the body continues the earlier bytes.
    pub resumed: bool,
    /// The whole body's size when the server said it (`Content-Range`'s total, or
    /// `Content-Length` of a body from byte 0): the download is checked against it, so a
    /// body that ends early or runs past it is a failure, not a short file taken as whole.
    pub total: Option<u64>,
    /// The server answered HTTP 416 (range not satisfiable) for the offset asked: the bytes
    /// already held are the whole body. `reader` is not read. Checked against `total` when
    /// the server gave one (`Content-Range: bytes */<total>`).
    pub already_complete: bool,
}

impl Opened {
    /// A body from byte 0, or a resumed one, with no total said.
    pub fn body(reader: Box<dyn Read + Send>, resumed: bool) -> Opened {
        Opened {
            reader,
            resumed,
            total: None,
            already_complete: false,
        }
    }
}

/// Why a download failed.
#[derive(Debug)]
pub enum Failure {
    /// No byte for `stall` (the connection hangs).
    Stalled(Duration),
    /// The request could not be made or was refused (connect, TLS, HTTP status): the caller's text.
    Open(String),
    /// The connection broke while reading.
    Read(String),
    /// The body is bigger than the limit.
    TooLarge(u64),
    /// The sink (a file, a hash) failed.
    Sink(io::Error),
    /// [`MAX_READERS`] reader threads already live, the stalled ones left behind included:
    /// no new request was made. Trying again once those sockets have ended is the way out;
    /// retrying at once would only queue behind the same dead connections.
    TooManyStalled(usize),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Stalled(d) => write!(f, "stalled: no data for {} s", d.as_secs()),
            Failure::Open(t) | Failure::Read(t) => f.write_str(t),
            Failure::TooLarge(n) => write!(f, "larger than {n} bytes"),
            Failure::Sink(e) => write!(f, "writing: {e}"),
            Failure::TooManyStalled(n) => {
                write!(
                    f,
                    "too many stalled downloads left behind ({n}); try again later"
                )
            }
        }
    }
}

impl std::error::Error for Failure {}

enum Piece {
    Data(Vec<u8>),
    End,
    Broke(String),
}

/// Reads `reader` on a thread of its own, so the caller can wait for a piece with a time limit.
/// The thread holds `slot` until it ends, however long after the caller gave up on it that is.
fn pump(mut reader: Box<dyn Read + Send>, slot: Slot) -> mpsc::Receiver<Piece> {
    let (tx, rx) = mpsc::sync_channel(4);
    std::thread::spawn(move || {
        let _slot = slot;
        loop {
            let mut buf = vec![0u8; CHUNK];
            let piece = loop {
                match reader.read(&mut buf) {
                    Ok(0) => break Piece::End,
                    Ok(n) => {
                        buf.truncate(n);
                        break Piece::Data(buf);
                    }
                    // A signal interrupting the read is not the connection breaking.
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => break Piece::Broke(e.to_string()),
                }
            };
            let last = !matches!(piece, Piece::Data(_));
            if tx.send(piece).is_err() || last {
                return;
            }
        }
    });
    rx
}

/// Downloads a body of at most `limit` bytes into `sink`, which sees every byte once, in order.
/// `open(from)` makes one request asking for the bytes from `from` on; at most `attempts`
/// requests are made (the second continues where the first broke). Returns the byte count.
/// `wait(n)` is called before each new attempt (for a pause; `n` counts from 1).
pub fn download(
    open: impl FnMut(u64) -> Result<Opened, String>,
    limit: u64,
    stall: Duration,
    attempts: u32,
    wait: impl FnMut(u32),
    sink: impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<u64, Failure> {
    download_under(readers(), open, limit, stall, attempts, wait, sink)
}

/// [`download`] under a given cap, so a test can fill a small one of its own instead of the
/// process-wide [`MAX_READERS`] other tests are also using.
fn download_under(
    limiter: &Arc<PumpLimiter>,
    mut open: impl FnMut(u64) -> Result<Opened, String>,
    limit: u64,
    stall: Duration,
    attempts: u32,
    mut wait: impl FnMut(u32),
    mut sink: impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<u64, Failure> {
    if attempts == 0 {
        return Err(Failure::Open("no download attempt was allowed".into()));
    }
    let mut got = 0u64;
    let mut tried = 0;
    loop {
        tried += 1;
        let error = match attempt(limiter, &mut open, &mut got, limit, stall, &mut sink) {
            Ok(()) => return Ok(got),
            Err(e) => e,
        };
        // A full disk, a too big body or a cap full of stalled readers will not
        // get better by trying again at once.
        if tried >= attempts
            || matches!(
                error,
                Failure::Sink(_) | Failure::TooLarge(_) | Failure::TooManyStalled(_)
            )
        {
            return Err(error);
        }
        wait(tried);
    }
}

fn attempt(
    limiter: &Arc<PumpLimiter>,
    open: &mut impl FnMut(u64) -> Result<Opened, String>,
    got: &mut u64,
    limit: u64,
    stall: Duration,
    sink: &mut impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<(), Failure> {
    // The slot is taken before the request, so a download refused by the cap
    // has opened no connection it would have to abandon unread.
    let slot = limiter
        .acquire()
        .ok_or(Failure::TooManyStalled(limiter.cap))?;
    let opened = open(*got).map_err(Failure::Open)?;
    if opened.already_complete {
        if opened.total.is_some_and(|total| total > limit) {
            return Err(Failure::TooLarge(limit));
        }
        // HTTP 416: what is held is the whole body, unless the server's total says otherwise.
        return match opened.total {
            Some(total) if total != *got => Err(Failure::Read(format!(
                "the server says the body is {total} bytes, {} were received",
                *got
            ))),
            _ => Ok(()),
        };
    }
    if let Some(total) = opened.total {
        if total > limit {
            return Err(Failure::TooLarge(limit));
        }
        if total < *got {
            return Err(Failure::Read(format!(
                "the server says the body is {total} bytes, {} were already received",
                *got
            )));
        }
    }
    // A server that ignores the range sends the body again from 0: what the sink has is skipped.
    let mut skip = if opened.resumed { 0 } else { *got };
    // Where this attempt's body ends, in whole-body bytes, when the server said the total.
    let total = opened.total;
    let rx = pump(opened.reader, slot);
    loop {
        match rx.recv_timeout(stall) {
            Ok(Piece::Data(chunk)) => {
                let mut chunk = &chunk[..];
                if skip > 0 {
                    let n = skip.min(chunk.len() as u64) as usize;
                    skip -= n as u64;
                    chunk = &chunk[n..];
                    if chunk.is_empty() {
                        continue;
                    }
                }
                if let Some(total) = total
                    && (*got).saturating_add(chunk.len() as u64) > total
                {
                    return Err(Failure::Read(format!(
                        "the body runs past the {total} bytes the server said"
                    )));
                }
                if (*got).saturating_add(chunk.len() as u64) > limit {
                    return Err(Failure::TooLarge(limit));
                }
                // Counted only once the sink has it, so a retry resumes from
                // bytes that were actually written.
                sink(chunk).map_err(Failure::Sink)?;
                *got += chunk.len() as u64;
            }
            Ok(Piece::End) => {
                if skip > 0 {
                    return Err(Failure::Read(format!(
                        "the body ended {skip} bytes before the part already received"
                    )));
                }
                if let Some(total) = total
                    && *got != total
                {
                    return Err(Failure::Read(format!(
                        "the body ended at {} of {total} bytes",
                        *got
                    )));
                }
                return Ok(());
            }
            Ok(Piece::Broke(e)) => return Err(Failure::Read(e)),
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(Failure::Stalled(stall)),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Failure::Read("the connection closed".into()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Gives `data` and then hangs (or breaks) like a dead connection.
    struct Cut {
        data: Cursor<Vec<u8>>,
        then: Then,
    }
    enum Then {
        Hang,
        Break,
    }
    impl Read for Cut {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.data.read(buf)?;
            if n > 0 {
                return Ok(n);
            }
            match self.then {
                Then::Hang => {
                    std::thread::sleep(Duration::from_secs(5));
                    Ok(0)
                }
                Then::Break => Err(io::Error::other("connection reset")),
            }
        }
    }

    fn body(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn a_whole_body_arrives_in_order() {
        let all = body(200_000);
        let mut out = Vec::new();
        let n = download(
            |from| {
                assert_eq!(from, 0);
                Ok(Opened {
                    reader: Box::new(Cursor::new(all.clone())),
                    resumed: false,
                    total: None,
                    already_complete: false,
                })
            },
            1 << 20,
            Duration::from_secs(1),
            2,
            |_| {},
            |c| {
                out.extend_from_slice(c);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(n, 200_000);
        assert_eq!(out, all);
    }

    #[test]
    fn a_stall_is_retried_from_where_it_stopped_and_progress_is_kept() {
        let all = body(150_000);
        let mut out = Vec::new();
        let mut opens = Vec::new();
        let n = download(
            |from| {
                opens.push(from);
                if from == 0 {
                    Ok(Opened {
                        reader: Box::new(Cut {
                            data: Cursor::new(all[..100_000].to_vec()),
                            then: Then::Hang,
                        }),
                        resumed: false,
                        total: None,
                        already_complete: false,
                    })
                } else {
                    Ok(Opened {
                        reader: Box::new(Cursor::new(all[from as usize..].to_vec())),
                        resumed: true,
                        total: None,
                        already_complete: false,
                    })
                }
            },
            1 << 20,
            Duration::from_millis(200),
            2,
            |_| {},
            |c| {
                out.extend_from_slice(c);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(opens, vec![0, 100_000]);
        assert_eq!(n, 150_000);
        assert_eq!(out, all);
    }

    #[test]
    fn a_server_that_ignores_the_range_is_skipped_to_where_the_sink_was() {
        let all = body(150_000);
        let mut out = Vec::new();
        let n = download(
            |from| {
                Ok(if from == 0 {
                    Opened {
                        reader: Box::new(Cut {
                            data: Cursor::new(all[..100_000].to_vec()),
                            then: Then::Break,
                        }),
                        resumed: false,
                        total: None,
                        already_complete: false,
                    }
                } else {
                    Opened {
                        reader: Box::new(Cursor::new(all.clone())),
                        resumed: false,
                        total: None,
                        already_complete: false,
                    }
                })
            },
            1 << 20,
            Duration::from_secs(1),
            2,
            |_| {},
            |c| {
                out.extend_from_slice(c);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(n, 150_000);
        assert_eq!(out, all);
    }

    #[test]
    fn a_hang_twice_says_stalled_and_a_reset_says_what_broke() {
        let stalled = download(
            |_| {
                Ok(Opened {
                    reader: Box::new(Cut {
                        data: Cursor::new(Vec::new()),
                        then: Then::Hang,
                    }),
                    resumed: false,
                    total: None,
                    already_complete: false,
                })
            },
            100,
            Duration::from_millis(100),
            2,
            |_| {},
            |_| Ok(()),
        );
        let text = stalled.unwrap_err().to_string();
        assert_eq!(text, "stalled: no data for 0 s");
        let broke = download(
            |_| {
                Ok(Opened {
                    reader: Box::new(Cut {
                        data: Cursor::new(Vec::new()),
                        then: Then::Break,
                    }),
                    resumed: false,
                    total: None,
                    already_complete: false,
                })
            },
            100,
            Duration::from_secs(1),
            1,
            |_| {},
            |_| Ok(()),
        );
        assert_eq!(broke.unwrap_err().to_string(), "connection reset");
    }

    #[test]
    fn too_big_and_a_failing_sink_are_not_retried() {
        let mut opens = 0;
        let r = download(
            |_| {
                opens += 1;
                Ok(Opened {
                    reader: Box::new(Cursor::new(body(1000))),
                    resumed: false,
                    total: None,
                    already_complete: false,
                })
            },
            10,
            Duration::from_secs(1),
            2,
            |_| {},
            |_| Ok(()),
        );
        assert!(matches!(r, Err(Failure::TooLarge(10))));
        assert_eq!(opens, 1);
        let r = download(
            |_| {
                Ok(Opened {
                    reader: Box::new(Cursor::new(body(10))),
                    resumed: false,
                    total: None,
                    already_complete: false,
                })
            },
            100,
            Duration::from_secs(1),
            2,
            |_| {},
            |_| Err(io::Error::other("disk full")),
        );
        assert!(matches!(r, Err(Failure::Sink(_))));
    }

    #[test]
    fn no_attempts_is_an_error_without_opening() {
        let r = download(
            |_| panic!("open must not be called"),
            100,
            Duration::from_secs(1),
            0,
            |_| {},
            |_| Ok(()),
        );
        assert!(matches!(r, Err(Failure::Open(_))));
    }

    #[test]
    fn a_body_that_ends_before_its_total_is_retried_not_taken() {
        let all = body(1000);
        let mut out = Vec::new();
        let n = download(
            |from| {
                let mut opened = Opened::body(
                    Box::new(Cursor::new(all[from as usize..].to_vec())),
                    from > 0,
                );
                opened.total = Some(all.len() as u64);
                if from == 0 {
                    // The first answer ends halfway although it said the whole total.
                    opened.reader = Box::new(Cursor::new(all[..400].to_vec()));
                }
                Ok(opened)
            },
            1 << 20,
            Duration::from_secs(1),
            2,
            |_| {},
            |c| {
                out.extend_from_slice(c);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(n, 1000);
        assert_eq!(out, all);
    }

    #[test]
    fn a_range_not_satisfiable_means_what_is_held_is_whole() {
        let all = body(1000);
        let mut out = Vec::new();
        let n = download(
            |from| {
                if from == 0 {
                    Ok(Opened::body(
                        Box::new(Cut {
                            data: Cursor::new(all.clone()),
                            then: Then::Break,
                        }),
                        false,
                    ))
                } else {
                    // HTTP 416 with the total: everything is already here.
                    let mut opened = Opened::body(Box::new(Cursor::new(Vec::new())), true);
                    opened.total = Some(all.len() as u64);
                    opened.already_complete = true;
                    Ok(opened)
                }
            },
            1 << 20,
            Duration::from_secs(1),
            2,
            |_| {},
            |c| {
                out.extend_from_slice(c);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(n, 1000);
        assert_eq!(out, all);
        // A 416 whose total is more than what is held is a failure, not a whole file.
        let r = download(
            |_| {
                let mut opened = Opened::body(Box::new(Cursor::new(Vec::new())), true);
                opened.total = Some(1000);
                opened.already_complete = true;
                Ok(opened)
            },
            1 << 20,
            Duration::from_secs(1),
            1,
            |_| {},
            |_| Ok(()),
        );
        assert!(matches!(r, Err(Failure::Read(_))));
    }

    /// Hangs in `read` until the test lets go, like a socket that never answers
    /// and never closes.
    struct Held(mpsc::Receiver<()>);
    impl Read for Held {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            let _ = self.0.recv();
            Ok(0)
        }
    }

    #[test]
    fn stalled_readers_are_capped_and_the_cap_frees_when_they_end() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let limiter = Arc::new(PumpLimiter::new(2));
        let held: Rc<RefCell<Vec<mpsc::Sender<()>>>> = Rc::new(RefCell::new(Vec::new()));
        let mut opens = 0;
        let r = download_under(
            &limiter,
            |_| {
                opens += 1;
                let (tx, rx) = mpsc::channel();
                held.borrow_mut().push(tx);
                Ok(Opened::body(Box::new(Held(rx)), false))
            },
            100,
            Duration::from_millis(50),
            // More tries than the cap: the third must be refused by the cap,
            // not opened and left behind like the first two.
            5,
            |_| {},
            |_| Ok(()),
        );
        assert!(matches!(r, Err(Failure::TooManyStalled(2))), "{r:?}");
        assert_eq!(opens, 2, "a refused download opened a connection anyway");
        assert_eq!(limiter.live.load(Ordering::Acquire), 2);

        // The left-behind readers end (their sockets finally do): the slots
        // come back and a download goes through under the same cap.
        held.borrow_mut().clear();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while limiter.live.load(Ordering::Acquire) != 0 {
            assert!(std::time::Instant::now() < deadline, "slots never freed");
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut out = Vec::new();
        let n = download_under(
            &limiter,
            |_| Ok(Opened::body(Box::new(Cursor::new(body(10))), false)),
            100,
            Duration::from_secs(1),
            1,
            |_| {},
            |c| {
                out.extend_from_slice(c);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(n, 10);
        assert_eq!(out, body(10));
    }

    #[test]
    fn an_interrupted_read_is_not_a_broken_connection() {
        struct Flaky {
            data: Cursor<Vec<u8>>,
            interrupted: bool,
        }
        impl Read for Flaky {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if !self.interrupted {
                    self.interrupted = true;
                    return Err(io::Error::from(io::ErrorKind::Interrupted));
                }
                self.data.read(buf)
            }
        }
        let mut out = Vec::new();
        let n = download(
            |_| {
                Ok(Opened::body(
                    Box::new(Flaky {
                        data: Cursor::new(body(10)),
                        interrupted: false,
                    }),
                    false,
                ))
            },
            100,
            Duration::from_secs(1),
            1,
            |_| {},
            |c| {
                out.extend_from_slice(c);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(n, 10);
        assert_eq!(out, body(10));
    }
}
