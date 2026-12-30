// SPDX-License-Identifier: GPL-3.0-or-later
use std::io::{self, Read};
use std::path::Path;

// A failed download, write or flush must leave the last complete file intact.
pub fn replace(path: &Path, mut source: impl Read) -> io::Result<()> {
    let mut staged = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    io::copy(&mut source, &mut staged)?;
    staged.as_file().sync_all()?;
    staged.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[test]
fn failed_stream_preserves_previous_file() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("interrupted stream"))
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("attachment");
    replace(&file, &b"old"[..]).unwrap();
    assert!(replace(&file, (&b"partial"[..]).chain(Broken)).is_err());
    assert_eq!(std::fs::read(file).unwrap(), b"old");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
