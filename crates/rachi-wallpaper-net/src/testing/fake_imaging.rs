use std::fs;
use std::path::Path;

use rachi_agent::AgentError;
use rachi_wallpaper::{Imaging, image_unusable, io_failure};

const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The bytes of a pretend PNG that [`FakeImaging`] reads back: size and average hash are written in the file.
/// Two images with the same arguments are the same bytes; `tag` tells otherwise equal images apart.
pub fn fake_image(width: u32, height: u32, ahash: u64, tag: &str) -> Vec<u8> {
    let mut bytes = PNG_HEAD.to_vec();
    bytes.extend_from_slice(format!("{width}x{height}:{ahash:016x}:{tag}").as_bytes());
    bytes
}

/// An [`Imaging`] that reads what [`fake_image`] wrote; no `magick` is run.
#[derive(Default)]
pub struct FakeImaging;

fn fields(path: &Path) -> Result<(u32, u32, u64), AgentError> {
    let bytes = fs::read(path).map_err(|error| io_failure(path, error))?;
    let text =
        String::from_utf8_lossy(bytes.get(PNG_HEAD.len()..).unwrap_or_default()).into_owned();
    let unreadable = || image_unusable("not a fake image");
    let mut parts = text.split(':');
    let (width, height) = parts
        .next()
        .and_then(|size| size.split_once('x'))
        .ok_or_else(unreadable)?;
    let ahash = parts.next().ok_or_else(unreadable)?;
    Ok((
        width.parse().map_err(|_| unreadable())?,
        height.parse().map_err(|_| unreadable())?,
        u64::from_str_radix(ahash, 16).map_err(|_| unreadable())?,
    ))
}

impl Imaging for FakeImaging {
    fn identify(&self, path: &Path, _coder: &str) -> Result<(u32, u32), AgentError> {
        let (width, height, _) = fields(path)?;
        Ok((width, height))
    }

    fn make_preview(
        &self,
        path: &Path,
        _coder: &str,
        destination: &Path,
        _width: u32,
        _quality: u32,
    ) -> Result<(), AgentError> {
        fs::copy(path, destination)
            .map(|_| ())
            .map_err(|error| io_failure(destination, error))
    }

    fn average_hash(&self, path: &Path) -> Result<u64, AgentError> {
        Ok(fields(path)?.2)
    }
}
