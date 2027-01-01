//! The files of the game that Horizon reads, from a PC to a phone of the same
//! person. A PC takes them out of its own copy of Minecraft; a phone has none.
//! They go in pieces, through the same connection as everything else.

use crate::horizon::{is_files_name, not_ready, untar};
use crate::CoreError;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What goes at once, before the letters it is written with.
const PIECE: u64 = 192 * 1024;
/// More than this is not them.
const MOST: u64 = 256 * 1024 * 1024;
const ARRIVING: &str = "arriving.tar.gz";
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A server draws nothing, so most of what the game draws and says stays at
/// home. What is here it does look for, and complains without it.
fn is_needed(path: &Path) -> bool {
    const ASSETS: [&str; 4] = ["font", "textures/block", "textures/font", "lang/en_us.json"];
    path.strip_prefix("assets/minecraft").map_or_else(
        |_| !path.starts_with("assets"),
        |inside| ASSETS.iter().any(|one| inside.starts_with(one)),
    )
}

#[derive(Debug, Serialize)]
pub struct Piece {
    /// Of all of it.
    size: u64,
    sha256: String,
    data: String,
}

fn hash_of(path: &Path) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn add(tar: &mut tar::Builder<impl Write>, root: &Path, folder: &Path) -> std::io::Result<()> {
    let mut all: Vec<_> = std::fs::read_dir(folder)?.collect::<Result<_, _>>()?;
    all.sort_by_key(std::fs::DirEntry::file_name);
    for entry in all {
        let path = entry.path();
        let what = entry.file_type()?;
        if what.is_dir() {
            add(tar, root, &path)?;
        } else if let (true, Ok(name)) = (what.is_file(), path.strip_prefix(root)) {
            if is_needed(name) && name.extension().is_none_or(|end| end != "log") {
                tar.append_path_with_name(&path, name)?;
            }
        }
    }
    Ok(())
}

fn pack(files: &Path, to: &Path) -> std::io::Result<()> {
    let out = std::io::BufWriter::new(File::create(to)?);
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
        out,
        flate2::Compression::default(),
    ));
    add(&mut tar, files, files)?;
    tar.into_inner()?.finish()?.into_inner()?.sync_all()
}

/// What a PC answers. `shared` is where it keeps what its Horizon servers use.
pub fn piece(shared: &Path, name: &str, at: u64) -> Result<Piece, CoreError> {
    let files = shared.join(name);
    if !is_files_name(name) || !files.is_dir() {
        return Err(CoreError::message(
            "This PC does not have the files of the game that the phone needs. Update Fogat on it, create a Horizon server and try again.".to_string(),
        ));
    }
    let packed = shared.join(format!("for-phones-{name}.tar.gz"));
    let noted = shared.join(format!("for-phones-{name}.sha256"));
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|broken| broken.into_inner());
    if !packed.is_file() || !noted.is_file() {
        let draft = shared.join("for-phones.part");
        pack(&files, &draft).map_err(not_ready)?;
        std::fs::write(&noted, hash_of(&draft).map_err(not_ready)?).map_err(not_ready)?;
        std::fs::rename(&draft, &packed).map_err(not_ready)?;
    }
    let mut file = File::open(&packed).map_err(not_ready)?;
    let size = file.metadata().map_err(not_ready)?.len();
    let mut data = Vec::new();
    file.seek(SeekFrom::Start(at)).map_err(not_ready)?;
    file.take(PIECE).read_to_end(&mut data).map_err(not_ready)?;
    Ok(Piece {
        size,
        sha256: std::fs::read_to_string(&noted).map_err(not_ready)?,
        data: STANDARD.encode(data),
    })
}

/// A piece that arrives at the phone. They come in order, from the beginning.
pub fn arrive(shared: &Path, at: u64, data: &str) -> Result<(), CoreError> {
    let data = STANDARD.decode(data).map_err(not_ready)?;
    if at.saturating_add(data.len() as u64) > MOST {
        return Err(not_ready("size"));
    }
    std::fs::create_dir_all(shared).map_err(not_ready)?;
    let path = shared.join(ARRIVING);
    let mut file = if at == 0 {
        File::create(&path)
    } else {
        File::options().append(true).open(&path)
    }
    .map_err(not_ready)?;
    if file.metadata().map_err(not_ready)?.len() != at {
        return Err(not_ready("order"));
    }
    file.write_all(&data).map_err(not_ready)
}

/// All of them are here: they are checked and put in their place.
pub fn settle(shared: &Path, name: &str, sha256: &str) -> Result<(), CoreError> {
    let arrived = Arrived(shared.join(ARRIVING), shared.join("arriving"));
    if !is_files_name(name) || hash_of(&arrived.0).map_err(not_ready)? != sha256 {
        return Err(CoreError::message(
            "The files of the game did not arrive well. Try again.".to_string(),
        ));
    }
    let _ = std::fs::remove_dir_all(&arrived.1);
    untar(&arrived.0, &arrived.1)?;
    if !arrived.1.join("horizon-resources.json").is_file() {
        return Err(not_ready("horizon-resources.json"));
    }
    let _ = std::fs::remove_dir_all(shared.join(name));
    std::fs::rename(&arrived.1, shared.join(name)).map_err(not_ready)
}

/// What came and where it is opened. Nothing of it is needed afterwards.
struct Arrived(PathBuf, PathBuf);

impl Drop for Arrived {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = "files-26.4.1-7-6";

    fn take_all(pc: &Path, phone: &Path) -> (u64, String) {
        let mut at = 0;
        loop {
            let one = piece(pc, NAME, at).unwrap();
            arrive(phone, at, &one.data).unwrap();
            at += STANDARD.decode(&one.data).unwrap().len() as u64;
            if at >= one.size {
                return (at, one.sha256);
            }
        }
    }

    /// With real ones: `FOGAT_HORIZON=<shared folder> FOGAT_PHONE=<folder>`.
    #[test]
    #[ignore = "needs the files of the game"]
    fn the_real_ones() {
        let of = |name| PathBuf::from(std::env::var_os(name).unwrap());
        let phone = of("FOGAT_PHONE");
        let (size, hash) = take_all(&of("FOGAT_HORIZON"), &phone);
        settle(&phone, NAME, &hash).unwrap();
        println!("{size} bytes");
    }

    #[test]
    fn from_a_pc_to_a_phone() {
        let (pc, phone) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (pc, phone) = (pc.path(), phone.path());
        let put = |name: &str, text: &[u8]| {
            let path = pc.join(NAME).join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        // Two pieces at least: what does not repeat does not shrink.
        let mut state = 1_u32;
        let big: Vec<u8> = std::iter::repeat_with(|| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .take(PIECE as usize * 2)
        .collect();
        put("horizon-resources.json", b"{}");
        put("data/big", &big);
        put("export.log", b"x");
        put("assets/minecraft/lang/es.json", b"x");
        put("assets/minecraft/font/default.json", b"x");

        assert!(piece(pc, "files-1-1-1", 0).is_err());
        assert!(piece(pc, "../files-1-1-1", 0).is_err());
        let (at, hash) = take_all(pc, phone);
        assert!(at > PIECE);
        assert!(arrive(phone, 5, "AAAA").is_err());
        settle(phone, NAME, &hash).unwrap();
        let there = |name: &str| phone.join(NAME).join(name).is_file();
        assert_eq!(
            std::fs::read(phone.join(NAME).join("data/big")).unwrap(),
            big
        );
        assert!(there("horizon-resources.json") && there("assets/minecraft/font/default.json"));
        assert!(!there("assets/minecraft/lang/es.json") && !there("export.log"));
        assert!(!phone.join(ARRIVING).exists());

        arrive(phone, 0, "AAAA").unwrap();
        assert!(settle(phone, NAME, &hash).is_err());
        assert!(there("horizon-resources.json"));
    }
}
