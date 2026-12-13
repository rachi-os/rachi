//! ImageMagick helpers (`imaging.py`): sniff, identify, previews and the average hash. Colours are not
//! computed here. `magick` is a maintainer prerequisite; the pure parts (`sniff`, `hamming`) need nothing.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rachi_agent::AgentError;

use crate::error::{image_unusable, io_failure};

pub const MAGICK_TIMEOUT: Duration = Duration::from_secs(120);
const PROGRAM: &str = "magick";
const POLL: Duration = Duration::from_millis(20);
const HASH_SIDE: usize = 8;

/// What the first bytes of a file say: the extension to keep and the `magick` coder to read it with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sniffed {
    pub extension: &'static str,
    pub coder: &'static str,
}

const MAGIC: [(&[u8], Sniffed); 4] = [
    (
        &[0xff, 0xd8, 0xff],
        Sniffed {
            extension: "jpg",
            coder: "jpeg",
        },
    ),
    (
        b"\x89PNG\r\n\x1a\n",
        Sniffed {
            extension: "png",
            coder: "png",
        },
    ),
    (
        b"GIF87a",
        Sniffed {
            extension: "gif",
            coder: "gif",
        },
    ),
    (
        b"GIF89a",
        Sniffed {
            extension: "gif",
            coder: "gif",
        },
    ),
];

const WEBP: Sniffed = Sniffed {
    extension: "webp",
    coder: "webp",
};

/// The format of the bytes at the start of a file; only JPEG, PNG, GIF and WebP are kept.
pub fn sniff_bytes(head: &[u8]) -> Result<Sniffed, AgentError> {
    if let Some((_, found)) = MAGIC.iter().find(|(prefix, _)| head.starts_with(prefix)) {
        return Ok(*found);
    }
    if head.get(..4) == Some(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        return Ok(WEBP);
    }
    Err(image_unusable(
        "downloaded file is not a JPEG, PNG, WebP or GIF image",
    ))
}

pub fn sniff(path: &Path) -> Result<Sniffed, AgentError> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(16).read_to_end(&mut head))
        .map_err(|error| io_failure(path, error))?;
    sniff_bytes(&head)
}

/// The number of differing bits of two average hashes.
pub fn hamming(first: u64, second: u64) -> u32 {
    (first ^ second).count_ones()
}

/// What the fetcher needs from an image tool; [`Magick`] is the real one, tests bring a fake.
pub trait Imaging {
    fn identify(&self, path: &Path, coder: &str) -> Result<(u32, u32), AgentError>;
    fn make_preview(
        &self,
        path: &Path,
        coder: &str,
        destination: &Path,
        width: u32,
        quality: u32,
    ) -> Result<(), AgentError>;
    /// 8x8 average hash as 64 bits.
    fn average_hash(&self, path: &Path) -> Result<u64, AgentError>;
}

pub struct Magick {
    program: OsString,
    timeout: Duration,
}

impl Default for Magick {
    fn default() -> Self {
        Self {
            program: PROGRAM.into(),
            timeout: MAGICK_TIMEOUT,
        }
    }
}

impl Magick {
    pub fn with_program(program: impl Into<OsString>, timeout: Duration) -> Self {
        Self {
            program: program.into(),
            timeout,
        }
    }

    /// Whether the program can be started at all.
    pub fn is_installed(&self) -> bool {
        Command::new(&self.program)
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn run(&self, arguments: &[OsString]) -> Result<String, AgentError> {
        run_program(&self.program, arguments, self.timeout)
    }
}

fn coded(coder: &str, path: &Path) -> OsString {
    let mut address = OsString::from(format!("{coder}:"));
    address.push(path);
    address.push("[0]");
    address
}

impl Imaging for Magick {
    fn identify(&self, path: &Path, coder: &str) -> Result<(u32, u32), AgentError> {
        let output = self.run(&[
            "identify".into(),
            "-format".into(),
            "%w %h".into(),
            coded(coder, path),
        ])?;
        parse_size(&output)
    }

    fn make_preview(
        &self,
        path: &Path,
        coder: &str,
        destination: &Path,
        width: u32,
        quality: u32,
    ) -> Result<(), AgentError> {
        self.run(&[
            coded(coder, path),
            "-auto-orient".into(),
            "-resize".into(),
            format!("{width}x>").into(),
            "-quality".into(),
            quality.to_string().into(),
            destination.into(),
        ])
        .map(|_| ())
    }

    fn average_hash(&self, path: &Path) -> Result<u64, AgentError> {
        let output = self.run(&[
            path.into(),
            "-auto-orient".into(),
            "-resize".into(),
            "8x8!".into(),
            "-colorspace".into(),
            "Gray".into(),
            "-depth".into(),
            "8".into(),
            "txt:-".into(),
        ])?;
        hash_of(&parse_pixels(&output)?)
    }
}

fn parse_size(output: &str) -> Result<(u32, u32), AgentError> {
    let mut numbers = output.split_whitespace().map(str::parse::<u32>);
    match (numbers.next(), numbers.next()) {
        (Some(Ok(width)), Some(Ok(height))) => Ok((width, height)),
        _ => Err(image_unusable(format!(
            "ImageMagick gave no size: {}",
            output.trim()
        ))),
    }
}

/// The first number inside the parentheses of each `txt:` row after the header line.
fn parse_pixels(output: &str) -> Result<Vec<u32>, AgentError> {
    let values: Vec<u32> = output.lines().skip(1).filter_map(pixel_value).collect();
    if values.len() == HASH_SIDE * HASH_SIDE {
        Ok(values)
    } else {
        Err(image_unusable("could not compute the average hash"))
    }
}

fn pixel_value(line: &str) -> Option<u32> {
    let (_, inside) = line.split_once('(')?;
    let inside = inside.trim_start();
    let digits = inside.len()
        - inside
            .trim_start_matches(|symbol: char| symbol.is_ascii_digit())
            .len();
    let follower = inside[digits..].chars().next()?;
    if digits == 0 || !matches!(follower, ',' | ')') {
        return None;
    }
    inside[..digits].parse().ok()
}

fn hash_of(values: &[u32]) -> Result<u64, AgentError> {
    let total: u64 = values.iter().map(|&value| u64::from(value)).sum();
    let count = values.len() as u64;
    Ok(values.iter().fold(0_u64, |bits, &value| {
        // value >= total / count, without a fractional mean
        (bits << 1) | u64::from(u64::from(value) * count >= total)
    }))
}

/// Runs the program, capturing its output; kills it after `timeout`.
fn run_program(
    program: &OsStr,
    arguments: &[OsString],
    timeout: Duration,
) -> Result<String, AgentError> {
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => image_unusable(format!(
                "ImageMagick `{}` is not installed",
                program.to_string_lossy()
            )),
            _ => image_unusable(format!("cannot start ImageMagick: {error}")),
        })?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait().map_err(image_unusable)? {
            Some(status) => break status,
            None if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(image_unusable("ImageMagick timed out on the image"));
            }
            None => thread::sleep(POLL),
        }
    };
    let output = stdout.join().unwrap_or_default();
    if !status.success() {
        let message = String::from_utf8_lossy(&stderr.join().unwrap_or_default())
            .trim()
            .chars()
            .take(200)
            .collect::<String>();
        return Err(image_unusable(format!(
            "ImageMagick rejected the image: {message}"
        )));
    }
    Ok(String::from_utf8_lossy(&output).into_owned())
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/imaging")
    }

    #[test]
    fn sniff_formats() {
        let found =
            |head: &[u8]| sniff_bytes(head).map(|sniffed| (sniffed.extension, sniffed.coder));
        assert_eq!(found(b"\xff\xd8\xff\xe0JFIF").unwrap(), ("jpg", "jpeg"));
        assert_eq!(found(b"\x89PNG\r\n\x1a\n....").unwrap(), ("png", "png"));
        assert_eq!(found(b"GIF87a..").unwrap(), ("gif", "gif"));
        assert_eq!(found(b"GIF89a..").unwrap(), ("gif", "gif"));
        assert_eq!(
            found(b"RIFF\x00\x00\x00\x00WEBPVP8 ").unwrap(),
            ("webp", "webp")
        );
        assert!(found(b"RIFF\x00\x00\x00\x00WAVEfmt ").is_err());
    }

    #[test]
    fn sniff_rejects_html() {
        let folder = tempfile::tempdir().unwrap();
        let page = folder.path().join("x.bin");
        fs::write(&page, "<svg xmlns='http://www.w3.org/2000/svg'></svg>").unwrap();
        assert_eq!(sniff(&page).unwrap_err().id(), "wallpaper.image_unusable");
        fs::write(&page, "<!doctype html><html>").unwrap();
        assert!(sniff(&page).is_err());
        assert_eq!(
            sniff(&fixtures().join("gradient.png")).unwrap().extension,
            "png"
        );
    }

    #[test]
    fn hamming_distance() {
        assert_eq!(hamming(0, 0), 0);
        assert_eq!(hamming(0b1010, 0b0110), 2);
        assert_eq!(hamming(u64::MAX, 0), 64);
    }

    #[test]
    fn hash_follows_the_mean() {
        let mut values = vec![0_u32; 64];
        values[0] = 255;
        values[63] = 255;
        assert_eq!(hash_of(&values).unwrap(), (1_u64 << 63) | 1);
        assert_eq!(hash_of(&[7; 64]).unwrap(), u64::MAX);
    }

    #[test]
    fn txt_rows_give_the_first_number_in_parentheses() {
        assert_eq!(
            pixel_value("0,0: (255,255,255)  #FFFFFF  gray(255)"),
            Some(255)
        );
        assert_eq!(pixel_value("1,0: ( 12)  #0C0C0C  gray(12)"), Some(12));
        assert_eq!(
            pixel_value("# ImageMagick pixel enumeration: 8,8,255,gray"),
            None
        );
        assert!(parse_pixels("header\n0,0: (1)\n").is_err());
    }

    #[test]
    fn missing_program_is_a_clear_error() {
        let absent = Magick::with_program("rachi-no-such-magick", Duration::from_secs(1));
        assert!(!absent.is_installed());
        let error = absent.identify(Path::new("x.png"), "png").unwrap_err();
        assert_eq!(error.id(), "wallpaper.image_unusable");
        assert!(error.to_string().contains("not installed"));
    }

    #[test]
    fn a_slow_program_is_killed_at_the_timeout() {
        let error = run_program(
            OsStr::new("sleep"),
            &["5".into()],
            Duration::from_millis(100),
        )
        .unwrap_err();
        assert!(error.to_string().contains("timed out"));
    }

    #[test]
    fn ahash_matches_python_golden() {
        let magick = Magick::default();
        if !magick.is_installed() {
            eprintln!("skipped: ImageMagick `magick` is not installed");
            return;
        }
        let golden: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(fixtures().join("golden.json")).unwrap())
                .unwrap();
        for (name, expected) in golden.as_object().unwrap() {
            let hash = magick.average_hash(&fixtures().join(name)).unwrap();
            assert_eq!(hash, expected.as_u64().unwrap(), "{name}");
        }
    }

    #[test]
    fn identify_and_preview_with_magick() {
        let magick = Magick::default();
        if !magick.is_installed() {
            return;
        }
        let image = fixtures().join("gradient.png");
        assert_eq!(magick.identify(&image, "png").unwrap(), (320, 180));
        let folder = tempfile::tempdir().unwrap();
        let preview = folder.path().join("small.jpg");
        magick
            .make_preview(&image, "png", &preview, 160, 80)
            .unwrap();
        assert_eq!(magick.identify(&preview, "jpeg").unwrap(), (160, 90));
    }
}
