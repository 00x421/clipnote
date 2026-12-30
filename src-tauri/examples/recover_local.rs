// SPDX-License-Identifier: GPL-3.0-or-later
//! Merge trusted pre-cleanup snapshots from the same library. Requires an
//! explicit expected count, including for a no-op verification run.
#[path = "../src/infrastructure/repository/recovery.rs"]
mod recovery;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let target = args.next().ok_or("missing database")?;
    let expected = args.next().ok_or("missing expected count")?;
    let sources: Vec<_> = args.map(std::path::PathBuf::from).collect();
    if sources.is_empty() {
        return Err("missing snapshots in newest-first order".into());
    }
    recovery::merge(
        target.as_ref(),
        &sources,
        expected.to_string_lossy().parse()?,
    )
}
