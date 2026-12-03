//! The small files AnyGear keeps: remembered settings and profiles. On a computer they are
//! files; in the browser they live in the site's local storage, under the same paths.

use std::io;
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
pub fn read_to_string(path: &Path) -> io::Result<String> {
    std::fs::read_to_string(path)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    std::fs::write(path, text)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::rename(from, to)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn create_dir_all(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

#[cfg(target_arch = "wasm32")]
fn key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(target_arch = "wasm32")]
pub fn read_to_string(path: &Path) -> io::Result<String> {
    let key = key(path);
    // SAFETY: the page writes at most `cap` bytes into the buffer.
    let bytes = crate::web::fetch(|out, cap| unsafe {
        crate::web::store_read(key.as_ptr(), key.len(), out, cap)
    })
    .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not stored"))?;
    String::from_utf8(bytes).map_err(io::Error::other)
}

#[cfg(target_arch = "wasm32")]
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    let key = key(path);
    // SAFETY: both buffers are valid for their lengths for the duration of the call.
    match unsafe { crate::web::store_write(key.as_ptr(), key.len(), text.as_ptr(), text.len()) } {
        0 => Ok(()),
        _ => Err(crate::web::error()),
    }
}

#[cfg(target_arch = "wasm32")]
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let text = read_to_string(from)?;
    write(to, &text)?;
    let from = key(from);
    // SAFETY: the buffer is valid for its length for the duration of the call.
    unsafe { crate::web::store_remove(from.as_ptr(), from.len()) };
    Ok(())
}

/// Nothing to make in the browser: keys need no folders.
#[cfg(target_arch = "wasm32")]
pub fn create_dir_all(_path: &Path) -> io::Result<()> {
    Ok(())
}
