// SPDX-License-Identifier: GPL-3.0-or-later
//! Image data blocks on disk.
//!
//! Names come only from `blob_name` (a decimal hash), so no device-supplied
//! text ever reaches the file system. Writes go to a temporary file in the same
//! directory and are then renamed, so a reader never observes a partial block.

use std::io::Read;
use std::path::{Path, PathBuf};

use clipnote_sync_protocol::{blob_name, parse_blob_name};

fn path_for(dir: &Path, hash: i64) -> PathBuf {
    dir.join(format!("{}.blob", blob_name(hash)))
}

pub fn exists(dir: &Path, hash: i64) -> bool {
    path_for(dir, hash).is_file()
}

pub fn read(dir: &Path, hash: i64) -> std::io::Result<Vec<u8>> {
    std::fs::read(path_for(dir, hash))
}

/// Store a block from a reader, refusing anything over `max_bytes` before it is
/// buffered in full.
pub fn write_from<R: Read>(dir: &Path, hash: i64, mut reader: R, max_bytes: usize) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("create {dir:?}: {e}"))?;
    let final_path = path_for(dir, hash);
    let tmp_path = dir.join(format!("{}.{}.tmp", blob_name(hash), uuid::Uuid::new_v4()));

    let mut tmp = std::fs::File::create(&tmp_path).map_err(|e| format!("create temp: {e}"))?;
    let mut buf = [0u8; 64 * 1024];
    let mut total: usize = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("read body: {e}"))?;
        if n == 0 {
            break;
        }
        total += n;
        if total > max_bytes {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("data block exceeds {max_bytes} bytes"));
        }
        std::io::Write::write_all(&mut tmp, &buf[..n]).map_err(|e| format!("write temp: {e}"))?;
    }
    drop(tmp);

    // Rename over the target: content-addressed, so an existing file is the
    // same bytes by construction.
    if let Err(e) = std::fs::rename(&tmp_path, &final_path) {
        // Windows refuses a rename onto an existing file.
        if final_path.is_file() {
            let _ = std::fs::remove_file(&tmp_path);
            return Ok(());
        }
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("rename into place: {e}"));
    }
    Ok(())
}

/// Parse the `{hash}` path segment.
pub fn hash_from_segment(segment: &str) -> Option<i64> {
    parse_blob_name(segment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        write_from(dir.path(), -42, &b"hello"[..], 16).unwrap();
        assert!(exists(dir.path(), -42));
        assert_eq!(read(dir.path(), -42).unwrap(), b"hello");
    }

    #[test]
    fn refuses_oversized_bodies_without_leaving_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let err = write_from(dir.path(), 7, &b"0123456789"[..], 4).unwrap_err();
        assert!(err.contains("exceeds"), "{err}");
        assert!(!exists(dir.path(), 7));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn rewriting_the_same_block_is_fine() {
        let dir = tempfile::tempdir().unwrap();
        write_from(dir.path(), 1, &b"a"[..], 16).unwrap();
        write_from(dir.path(), 1, &b"a"[..], 16).unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn path_segments_are_validated() {
        assert_eq!(hash_from_segment("12"), Some(12));
        assert_eq!(hash_from_segment("-3"), Some(-3));
        assert_eq!(hash_from_segment("../etc/passwd"), None);
        assert_eq!(hash_from_segment("7.blob"), None);
    }
}
