//! An animated picture (GIF, animated WebP, APNG) read frame by frame: the file and one frame are
//! held, never the whole animation. At the end it starts over from the bytes.

use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::{AnimationDecoder, Frames, ImageDecoder, Limits};
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// The largest file read, as the still background's.
pub const MAX_FILE: u64 = crate::theme::serve::MAX_PICTURE;
/// The largest frame, in pixels.
pub const MAX_PIXELS: u64 = crate::theme::serve::MAX_ANIMATION_PIXELS;

type Bytes = Cursor<Arc<[u8]>>;
/// The frames of an animation, and its size.
type Opened = (Frames<'static>, (u32, u32));

/// Whether the file at `path` is of a kind that can hold an animation, by its name.
pub fn may_move(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["gif", "webp", "png", "apng"]
            .iter()
            .any(|k| e.eq_ignore_ascii_case(k))
    })
}

/// A frame, `width * height` pixels of straight RGBA.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub delay: Duration,
}

pub struct Movie {
    bytes: Arc<[u8]>,
    frames: Frames<'static>,
    pub width: u32,
    pub height: u32,
    /// The frames read since the start or the last start over.
    read: usize,
}

/// The frames of `bytes` from the first one, and their size; `None` when it is one picture.
fn open(bytes: &Arc<[u8]>) -> Result<Option<Opened>, String> {
    let reader = || Bytes::new(bytes.clone());
    let text = |e: image::ImageError| e.to_string();
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4 * 4);
    let checked = |size: (u32, u32)| match u64::from(size.0) * u64::from(size.1) {
        0 => Err("an empty picture".to_string()),
        n if n > MAX_PIXELS => Err(format!("{}x{} is larger than 4K", size.0, size.1)),
        _ => Ok(size),
    };
    Ok(match image::guess_format(bytes).map_err(text)? {
        image::ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(reader()).map_err(text)?;
            let size = checked(decoder.dimensions())?;
            decoder.set_limits(limits).map_err(text)?;
            Some((decoder.into_frames(), size))
        }
        image::ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(reader()).map_err(text)?;
            let size = checked(decoder.dimensions())?;
            decoder.set_limits(limits).map_err(text)?;
            decoder
                .has_animation()
                .then(|| (decoder.into_frames(), size))
        }
        image::ImageFormat::Png => {
            let decoder = PngDecoder::with_limits(reader(), limits).map_err(text)?;
            let size = checked(decoder.dimensions())?;
            match decoder.is_apng().map_err(text)? {
                true => Some((decoder.apng().map_err(text)?.into_frames(), size)),
                false => None,
            }
        }
        _ => None,
    })
}

/// The file at `path`, at most [`MAX_FILE`] of it: the cap is on the read itself, not on
/// a size checked before it, so a file that grows or is swapped between the two is still
/// refused, and never read whole first.
fn read_capped(path: &Path) -> Result<Arc<[u8]>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_FILE + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(format!("larger than {} MB", MAX_FILE / 1024 / 1024));
    }
    Ok(bytes.into())
}

impl Movie {
    /// The animation in the file at `path`; `None` when it holds one frame only.
    pub fn load(path: &Path) -> Result<Option<Movie>, String> {
        Movie::of(read_capped(path)?)
    }

    /// Whether every frame of the animation at `path` together is at most `frames` frames
    /// and `pixels` pixels: for a player that expands the whole animation at once (macOS's
    /// `NSImage`), where one frame at a time here is no bound on what it holds. The frames
    /// are read one at a time and let go, and the count stops at the first over.
    pub fn expansion_within(path: &Path, frames: usize, pixels: u64) -> Result<bool, String> {
        let bytes = read_capped(path)?;
        let Some((frames_read, (width, height))) = open(&bytes)? else {
            return Ok(true);
        };
        let each = u64::from(width) * u64::from(height);
        let mut total = 0u64;
        for (count, frame) in frames_read.enumerate() {
            if count >= frames {
                return Ok(false);
            }
            frame.map_err(|e| e.to_string())?;
            total = total.checked_add(each).ok_or("too many pixels")?;
            if total > pixels {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn of(bytes: Arc<[u8]>) -> Result<Option<Movie>, String> {
        // One frame is a still picture, whatever its format says.
        let moves = open(&bytes)?
            .is_some_and(|(frames, _)| frames.take(2).filter(Result::is_ok).count() == 2);
        if !moves {
            return Ok(None);
        }
        Ok(open(&bytes)?.map(|(frames, (width, height))| Movie {
            bytes,
            frames,
            width,
            height,
            read: 0,
        }))
    }

    /// The next frame; after the last one, or after one that does not read, the first again.
    pub fn next_frame(&mut self) -> Result<Frame, String> {
        let next = match self.frames.next() {
            Some(Ok(frame)) => Some(frame),
            _ if self.read == 0 => None,
            _ => {
                (self.frames, _) = open(&self.bytes)?.ok_or("no animation")?;
                self.read = 0;
                self.frames.next().and_then(Result::ok)
            }
        };
        let frame = next.ok_or("its first frame does not read")?;
        self.read += 1;
        let (millis, parts) = frame.delay().numer_denom_ms();
        let pixels = frame.into_buffer();
        let (width, height) = pixels.dimensions();
        if (width, height) != (self.width, self.height) {
            return Err(format!("a frame of {width}x{height}"));
        }
        Ok(Frame {
            width,
            height,
            pixels: pixels.into_raw(),
            delay: super::pace::delay(Duration::from_millis(u64::from(millis / parts.max(1)))),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use image::{Delay, Rgba, RgbaImage, codecs::gif::GifEncoder};

    /// A GIF of one plain frame for each of `colours`, 50 ms each.
    pub(crate) fn gif(colours: &[[u8; 3]], width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut out);
            for [r, g, b] in colours {
                let picture = RgbaImage::from_pixel(width, height, Rgba([*r, *g, *b, 255]));
                let delay = Delay::from_numer_denom_ms(50, 1);
                encoder
                    .encode_frame(image::Frame::from_parts(picture, 0, 0, delay))
                    .unwrap();
            }
        }
        out
    }

    #[test]
    fn a_gif_plays_and_starts_over() {
        let bytes = gif(&[[255, 0, 0], [0, 255, 0], [0, 0, 255]], 4, 2);
        let mut movie = Movie::of(bytes.into()).unwrap().unwrap();
        assert_eq!((movie.width, movie.height), (4, 2));
        let seen: Vec<[u8; 3]> = (0..7)
            .map(|_| {
                let f = movie.next_frame().unwrap();
                assert_eq!(f.delay, Duration::from_millis(50));
                assert_eq!(f.pixels.len(), 4 * 2 * 4);
                [f.pixels[0], f.pixels[1], f.pixels[2]]
            })
            .collect();
        let brightest = |p: &[u8; 3]| (0..3).max_by_key(|&i| p[i]).unwrap();
        let order: Vec<usize> = seen.iter().map(brightest).collect();
        assert_eq!(order, [0, 1, 2, 0, 1, 2, 0]);
    }

    #[test]
    fn one_frame_is_no_animation_and_no_picture_is_an_error() {
        assert!(Movie::of(gif(&[[1, 2, 3]], 4, 4).into()).unwrap().is_none());
        let mut png = Vec::new();
        RgbaImage::new(3, 3)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert!(Movie::of(png.into()).unwrap().is_none());
        assert!(Movie::of(b"not a picture".to_vec().into()).is_err());
        assert!(Movie::load(Path::new("no-such-file.gif")).is_err());
    }

    #[test]
    fn an_apng_and_a_webp_are_known_by_their_bytes() {
        // Two 1x1 frames each, written by hand-run encoders.
        for (name, bytes) in [
            ("apng", &include_bytes!("testdata/two.png")[..]),
            ("webp", &include_bytes!("testdata/two.webp")[..]),
        ] {
            let mut movie = Movie::of(bytes.to_vec().into())
                .unwrap()
                .unwrap_or_else(|| panic!("{name} is animated"));
            let (a, b) = (movie.next_frame().unwrap(), movie.next_frame().unwrap());
            assert_ne!(a.pixels, b.pixels, "{name}");
        }
    }

    #[test]
    fn a_picture_over_the_limit_is_refused() {
        let mut bytes = gif(&[[1, 2, 3], [3, 2, 1]], 4, 4);
        // The canvas size in the GIF's header.
        bytes[6..10].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
        let why = Movie::of(bytes.into()).err().unwrap();
        assert!(why.contains("larger than 4K"), "{why}");
    }

    #[test]
    fn a_file_over_the_cap_is_refused_by_the_read() {
        let path =
            std::env::temp_dir().join(format!("phoecord-movie-big-{}.gif", std::process::id()));
        std::fs::File::create(&path)
            .unwrap()
            .set_len(MAX_FILE + 1)
            .unwrap();
        let why = Movie::load(&path).err().unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(why.contains("larger than"), "{why}");
    }

    #[test]
    fn the_whole_expansion_is_counted_before_it_is_handed_over() {
        let path = std::env::temp_dir().join(format!("phoecord-movie-{}.gif", std::process::id()));
        std::fs::write(&path, gif(&[[255, 0, 0], [0, 255, 0], [0, 0, 255]], 4, 2)).unwrap();
        // Three frames of 4x2: 24 pixels together.
        assert!(Movie::expansion_within(&path, 3, 24).unwrap());
        assert!(!Movie::expansion_within(&path, 2, 24).unwrap());
        assert!(!Movie::expansion_within(&path, 3, 23).unwrap());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_name_says_what_may_move() {
        for (name, moves) in [
            ("a.GIF", true),
            ("b.webp", true),
            ("c.png", true),
            ("d.jpg", false),
            ("e", false),
        ] {
            assert_eq!(may_move(Path::new(name)), moves, "{name}");
        }
    }
}
