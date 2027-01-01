//! Reads single values of a Bedrock world. It is kept in a LevelDB database
//! with Mojang's compression; here it is only looked at, never opened as its
//! owner nor written, so the server can be running meanwhile.

use crate::CoreError;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAGIC: u64 = 0xdb47_7524_8b80_fb57;
const FOOTER: usize = 48;
/// Each block ends with how it is compressed and its checksum.
const TRAILER: usize = 5;
const LOG_BLOCK: usize = 32 * 1024;
/// Far above any block, log or value the game writes.
const LARGEST_BLOCK: u64 = 64 * 1024 * 1024;
const LARGEST_LOG: u64 = 512 * 1024 * 1024;
/// The server tidies its files while it runs: how many times to look again.
const TRIES: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub value: Vec<u8>,
    /// When the file that has it was last written.
    pub written: Option<SystemTime>,
}

/// The newest value seen so far: the highest sequence wins, wherever it is.
#[derive(Default)]
struct Newest {
    sequence: Option<u64>,
    /// Nothing if it was deleted.
    found: Option<Found>,
}

impl Newest {
    fn offer(&mut self, sequence: u64, value: Option<&[u8]>, written: Option<SystemTime>) {
        if self.sequence.is_none_or(|seen| sequence >= seen) {
            self.sequence = Some(sequence);
            self.found = value.map(|value| Found {
                value: value.to_vec(),
                written,
            });
        }
    }
}

/// What the database in `db` has under `key`. `sizes` is how much of each
/// file, by name, can be trusted while the server holds its saves.
pub fn get(
    db: &Path,
    key: &[u8],
    sizes: Option<&BTreeMap<String, u64>>,
) -> Result<Option<Found>, CoreError> {
    let mut problem = None;
    for _ in 0..TRIES {
        match look(db, key, sizes) {
            Ok(found) => return Ok(found),
            // A file went away between seeing and opening it.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound && db.is_dir() => {
                problem = Some(err);
            }
            Err(err) => return Err(unreadable(&err)),
        }
    }
    match problem {
        Some(err) => Err(unreadable(&err)),
        None => Ok(None),
    }
}

fn unreadable(err: &std::io::Error) -> CoreError {
    CoreError::message(format!("Could not read the world: {err}"))
}

fn broken() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, "damaged file")
}

fn look(
    db: &Path,
    key: &[u8],
    sizes: Option<&BTreeMap<String, u64>>,
) -> std::io::Result<Option<Found>> {
    let mut logs: Vec<PathBuf> = Vec::new();
    let mut tables: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(db)? {
        let path = entry?.path();
        match path.extension().and_then(|end| end.to_str()) {
            Some("log") => logs.push(path),
            Some("ldb" | "sst") => tables.push(path),
            _ => {}
        }
    }
    let mut newest = Newest::default();
    for path in logs {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let good = sizes.and_then(|sizes| sizes.get(name.as_ref())).copied();
        let file = File::open(&path)?;
        let written = file.metadata()?.modified().ok();
        let mut data = Vec::new();
        file.take(good.unwrap_or(LARGEST_LOG).min(LARGEST_LOG))
            .read_to_end(&mut data)?;
        in_log(&data, key, written, &mut newest);
    }
    for path in tables {
        in_table(&path, key, &mut newest)?;
    }
    Ok(newest.found)
}

/// Goes through a slice without ever leaving it.
struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.data.split_at_checked(count)?;
        self.data = rest;
        Some(taken)
    }

    fn number(&mut self) -> Option<u64> {
        let mut number = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.take(1)?[0];
            number |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some(number);
            }
        }
        None
    }

    fn size(&mut self) -> Option<usize> {
        usize::try_from(self.number()?).ok()
    }

    fn sized(&mut self) -> Option<&'a [u8]> {
        let size = self.size()?;
        self.take(size)
    }
}

fn little(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .take(8)
        .rev()
        .fold(0, |all, byte| (all << 8) | u64::from(*byte))
}

/// What has not reached a table yet. It stops at the first thing that is not
/// whole: the server may be writing it right now.
fn in_log(data: &[u8], key: &[u8], written: Option<SystemTime>, newest: &mut Newest) {
    let mut batch: Vec<u8> = Vec::new();
    for block in data.chunks(LOG_BLOCK) {
        let mut block = Reader { data: block };
        while block.data.len() >= 7 {
            let Some(head) = block.take(7) else { return };
            let Some(piece) = block.take(little(&head[4..6]) as usize) else {
                return;
            };
            match head[6] {
                // Whole, or the first of several.
                1 | 2 => batch = piece.to_vec(),
                3 | 4 => batch.extend_from_slice(piece),
                _ => return,
            }
            if matches!(head[6], 1 | 4) {
                // An odd one is skipped; the next says its own length.
                let _ = in_batch(&batch, key, written, newest);
            }
        }
    }
}

fn in_batch(
    batch: &[u8],
    key: &[u8],
    written: Option<SystemTime>,
    newest: &mut Newest,
) -> Option<()> {
    let mut batch = Reader { data: batch };
    let first = little(batch.take(8)?);
    let count = little(batch.take(4)?);
    for step in 0..count {
        let kind = batch.take(1)?[0];
        let own = batch.sized()?;
        let value = match kind {
            0 => None,
            1 => Some(batch.sized()?),
            _ => return None,
        };
        if own == key {
            newest.offer(first.checked_add(step)?, value, written);
        }
    }
    Some(())
}

/// Where a block is inside its file.
fn handle(from: &mut Reader) -> Option<(u64, u64)> {
    Some((from.number()?, from.number()?))
}

fn in_table(path: &Path, key: &[u8], newest: &mut Newest) -> std::io::Result<()> {
    let mut file = File::open(path)?;
    let about = file.metadata()?;
    if about.len() < FOOTER as u64 {
        // Still being written: what it will have is in the log too.
        return Ok(());
    }
    file.seek(SeekFrom::End(-(FOOTER as i64)))?;
    let mut footer = [0; FOOTER];
    file.read_exact(&mut footer)?;
    if little(&footer[FOOTER - 8..]) != MAGIC {
        return Ok(());
    }
    let mut ends = Reader { data: &footer };
    handle(&mut ends).ok_or_else(broken)?;
    let index = handle(&mut ends).ok_or_else(broken)?;
    let index = block(&mut file, index)?;
    let mut wanted = Vec::new();
    // Each entry of the index has the last key of its block.
    each(&index, |last, place| {
        let Some((last, _)) = last.split_last_chunk::<8>() else {
            return false;
        };
        if last >= key {
            wanted.extend(handle(&mut Reader { data: place }));
        }
        // The same key can go on in the next one.
        last <= key
    })
    .ok_or_else(broken)?;
    let written = about.modified().ok();
    for place in wanted {
        let data = block(&mut file, place)?;
        each(&data, |own, value| {
            let Some((own, tail)) = own.split_last_chunk::<8>() else {
                return false;
            };
            if own == key {
                let tail = u64::from_le_bytes(*tail);
                newest.offer(tail >> 8, (tail & 0xff == 1).then_some(value), written);
            }
            own <= key
        })
        .ok_or_else(broken)?;
    }
    Ok(())
}

fn block(file: &mut File, (start, size): (u64, u64)) -> std::io::Result<Vec<u8>> {
    if size > LARGEST_BLOCK {
        return Err(broken());
    }
    file.seek(SeekFrom::Start(start))?;
    let mut raw = vec![0; size as usize + TRAILER];
    file.read_exact(&mut raw)?;
    let kind = raw[size as usize];
    raw.truncate(size as usize);
    let mut data = Vec::new();
    match kind {
        0 => return Ok(raw),
        2 => flate2::read::ZlibDecoder::new(raw.as_slice())
            .take(LARGEST_BLOCK)
            .read_to_end(&mut data)?,
        4 => flate2::read::DeflateDecoder::new(raw.as_slice())
            .take(LARGEST_BLOCK)
            .read_to_end(&mut data)?,
        _ => return Err(broken()),
    };
    Ok(data)
}

/// The entries of a block, in order, until told to stop. Each key only says
/// how it differs from the one before.
fn each(block: &[u8], mut see: impl FnMut(&[u8], &[u8]) -> bool) -> Option<()> {
    let (rest, count) = block.split_last_chunk::<4>()?;
    let restarts = (u32::from_le_bytes(*count) as usize).checked_mul(4)?;
    let mut entries = Reader {
        data: rest.get(..rest.len().checked_sub(restarts)?)?,
    };
    let mut key: Vec<u8> = Vec::new();
    while !entries.data.is_empty() {
        let (same, new, size) = (entries.size()?, entries.size()?, entries.size()?);
        if same > key.len() {
            return None;
        }
        key.truncate(same);
        key.extend_from_slice(entries.take(new)?);
        if !see(&key, entries.take(size)?) {
            break;
        }
    }
    Some(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write as _;

    fn number(mut value: usize, out: &mut Vec<u8>) {
        while value >= 0x80 {
            out.push(value as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }

    fn sized(bytes: &[u8], out: &mut Vec<u8>) {
        number(bytes.len(), out);
        out.extend_from_slice(bytes);
    }

    /// One batch with these changes, cut in records like the game does.
    pub(crate) fn log(first: u64, changes: &[(&[u8], Option<&[u8]>)]) -> Vec<u8> {
        let mut batch = first.to_le_bytes().to_vec();
        batch.extend((changes.len() as u32).to_le_bytes());
        for (key, value) in changes {
            batch.push(u8::from(value.is_some()));
            sized(key, &mut batch);
            if let Some(value) = value {
                sized(value, &mut batch);
            }
        }
        let pieces: Vec<&[u8]> = batch.chunks(LOG_BLOCK - 7).collect();
        let mut out = Vec::new();
        for (at, piece) in pieces.iter().enumerate() {
            let kind = match (at == 0, at + 1 == pieces.len()) {
                (true, true) => 1,
                (true, false) => 2,
                (false, false) => 3,
                (false, true) => 4,
            };
            out.extend([0; 4]);
            out.extend((piece.len() as u16).to_le_bytes());
            out.push(kind);
            out.extend_from_slice(piece);
        }
        out
    }

    fn packed(entries: &[(Vec<u8>, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut before: &[u8] = &[];
        for (key, value) in entries {
            let same = key.iter().zip(before).take_while(|(a, b)| a == b).count();
            number(same, &mut out);
            number(key.len() - same, &mut out);
            number(value.len(), &mut out);
            out.extend_from_slice(&key[same..]);
            out.extend_from_slice(value);
            before = key;
        }
        out.extend(0u32.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        out
    }

    /// A key, its sequence and its value, if it was not deleted.
    type Entry<'a> = (&'a [u8], u64, Option<&'a [u8]>);

    /// A table with one block for each entry.
    fn table(entries: &[Entry]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut add = |data: Vec<u8>| {
            let mut coder = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
            coder.write_all(&data).unwrap();
            let data = coder.finish().unwrap();
            let mut place = Vec::new();
            number(out.len(), &mut place);
            number(data.len(), &mut place);
            out.extend(data);
            out.extend([4, 0, 0, 0, 0]);
            place
        };
        let mut index = Vec::new();
        for (key, sequence, value) in entries {
            let mut own = key.to_vec();
            own.extend((sequence << 8 | u64::from(value.is_some())).to_le_bytes());
            let place = add(packed(&[(own.clone(), value.unwrap_or_default().to_vec())]));
            index.push((own, place));
        }
        let mut footer = vec![0, 0];
        footer.extend(add(packed(&index)));
        footer.resize(FOOTER - 8, 0);
        footer.extend(MAGIC.to_le_bytes());
        out.extend(footer);
        out
    }

    fn value(db: &Path, key: &[u8]) -> Option<Vec<u8>> {
        get(db, key, None).unwrap().map(|found| found.value)
    }

    #[test]
    fn the_newest_value_wins_wherever_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path();
        let long = vec![7; LOG_BLOCK * 2 + 5];
        std::fs::write(
            db.join("000005.ldb"),
            table(&[
                (b"player_a", 9, Some(b"new")),
                (b"player_a", 3, Some(b"old")),
                (b"player_b", 4, Some(b"table")),
                (b"player_c", 5, Some(b"table")),
            ]),
        )
        .unwrap();
        std::fs::write(
            db.join("000006.log"),
            log(
                20,
                &[
                    (b"player_b", Some(&long)),
                    (b"player_c", None),
                    (b"player_d", Some(b"one")),
                    (b"player_d", Some(b"two")),
                ],
            ),
        )
        .unwrap();
        assert_eq!(value(db, b"player_a").unwrap(), b"new");
        assert_eq!(value(db, b"player_b").unwrap(), long);
        assert_eq!(value(db, b"player_c"), None);
        assert_eq!(value(db, b"player_d").unwrap(), b"two");
        assert_eq!(value(db, b"player"), None);
        assert_eq!(value(db, b"zebra"), None);
    }

    #[test]
    fn what_is_cut_short_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let whole = log(1, &[(b"k", Some(b"safe"))]);
        let mut both = whole.clone();
        both.extend(log(2, &[(b"k", Some(b"later"))]));
        let path = dir.path().join("1.log");
        std::fs::write(&path, &both[..both.len() - 2]).unwrap();
        assert_eq!(value(dir.path(), b"k").unwrap(), b"safe");
        std::fs::write(&path, &both).unwrap();
        assert_eq!(value(dir.path(), b"k").unwrap(), b"later");
        let sizes = BTreeMap::from([("1.log".to_string(), whole.len() as u64)]);
        let found = get(dir.path(), b"k", Some(&sizes)).unwrap().unwrap();
        assert_eq!(found.value, b"safe");
    }

    #[test]
    fn damaged_files_do_not_break_it() {
        let dir = tempfile::tempdir().unwrap();
        let good = table(&[(b"k", 1, Some(b"value"))]);
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] ^= 0xff;
            std::fs::write(dir.path().join("1.ldb"), &bad).unwrap();
            let _ = get(dir.path(), b"k", None);
            std::fs::write(dir.path().join("1.ldb"), &good[..at]).unwrap();
            let _ = get(dir.path(), b"k", None);
        }
        assert!(get(&dir.path().join("none"), b"k", None).is_err());
    }
}
