//! Writing the files of a data pack (manifest, clubs, squads, leagues) as bytes, to a folder on
//! disk, or into a single `.zip` archive.

use std::io::{self, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;

use crate::format::{ClubFile, LeagueFile, MANIFEST, Manifest, PlayerRow, StateLeagueFile};
use crate::tree::FileTree;

fn toml_bytes<T: serde::Serialize>(value: &T) -> io::Result<Vec<u8>> {
    toml::to_string(value).map(String::into_bytes).map_err(io::Error::other)
}

pub fn manifest_bytes(manifest: &Manifest) -> io::Result<Vec<u8>> {
    toml_bytes(manifest)
}

pub fn club_bytes(club: &ClubFile) -> io::Result<Vec<u8>> {
    toml_bytes(club)
}

pub fn league_bytes(league: &LeagueFile) -> io::Result<Vec<u8>> {
    toml_bytes(league)
}

pub fn state_league_bytes(league: &StateLeagueFile) -> io::Result<Vec<u8>> {
    toml_bytes(league)
}

pub fn players_bytes(players: &[PlayerRow]) -> io::Result<Vec<u8>> {
    if players.is_empty() {
        return Ok(b"name,position,side,age,country,potential,starter,star,world_class,trait1,trait2\n".to_vec());
    }
    let mut writer = csv::Writer::from_writer(Vec::new());
    for player in players {
        writer.serialize(player).map_err(io::Error::other)?;
    }
    writer.into_inner().map_err(io::Error::other)
}

/// Packs `manifest` and every file of `tree` into a single `.zip` archive in memory.
pub fn to_zip(tree: &dyn FileTree, manifest: &Manifest) -> io::Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    let deflated = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    let stored = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);

    zip.start_file(MANIFEST, deflated).map_err(io::Error::other)?;
    zip.write_all(&manifest_bytes(manifest)?)?;

    for path in tree.files() {
        if path == MANIFEST {
            continue;
        }
        let options = if path.ends_with(".png") { stored } else { deflated };
        zip.start_file(path.as_str(), options).map_err(io::Error::other)?;
        zip.write_all(&tree.read(&path)?)?;
    }
    Ok(zip.finish().map_err(io::Error::other)?.into_inner())
}

/// Writes `manifest` and every file of `tree` into `dir` on disk.
pub fn write_dir(tree: &dyn FileTree, manifest: &Manifest, dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(MANIFEST), manifest_bytes(manifest)?)?;
    for path in tree.files() {
        if path == MANIFEST {
            continue;
        }
        let target = dir.join(&path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(target, tree.read(&path)?)?;
    }
    Ok(())
}
