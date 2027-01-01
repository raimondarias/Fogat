//! What the file of a program says about itself.

#[cfg(test)]
const HEADER: usize = 64;
const PART: usize = 56;
const LOAD: u32 = 1;
const INTERPRETER: u32 = 3;
/// More than any real program.
const MOST: usize = 64;
/// What a program of 64 bits can use, in every processor of today.
const END: u64 = 1 << 47;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub read: bool,
    pub write: bool,
    pub execute: bool,
    pub offset: u64,
    pub address: u64,
    /// How much comes from the file. The rest, up to `memory`, is zeros.
    pub file: u64,
    pub memory: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Program {
    pub entry: u64,
    /// It does not mind where it is put.
    pub moves: bool,
    pub parts: Vec<Part>,
    /// Where its own table of parts ends up, and how many there are.
    pub table: u64,
    pub count: u64,
}

fn number<const N: usize>(bytes: &[u8], at: usize) -> Option<u64> {
    let mut all = [0; 8];
    all[..N].copy_from_slice(bytes.get(at..at.checked_add(N)?)?);
    Some(u64::from_le_bytes(all))
}

/// `start` is the beginning of a file of `size` bytes.
pub fn read(start: &[u8], size: u64, machine: u16) -> Result<Program, &'static str> {
    const BROKEN: &str = "the program is damaged";
    if start.get(..7) != Some(b"\x7fELF\x02\x01\x01") {
        return Err("it is not a program for Linux");
    }
    let field = |at| number::<8>(start, at).ok_or(BROKEN);
    let small = |at| number::<2>(start, at).ok_or(BROKEN);
    if small(18)? != u64::from(machine) {
        return Err("the program is for another processor");
    }
    let moves = match small(16)? {
        2 => false,
        3 => true,
        _ => return Err(BROKEN),
    };
    let (entry, place, count) = (field(24)?, field(32)?, small(56)?);
    if small(54)? != PART as u64 || count as usize > MOST {
        return Err(BROKEN);
    }
    let mut parts: Vec<Part> = Vec::new();
    for index in 0..count as usize {
        let at = usize::try_from(place).map_err(|_| BROKEN)?;
        let at = at.checked_add(index * PART).ok_or(BROKEN)?;
        let kind = number::<4>(start, at).ok_or(BROKEN)? as u32;
        if kind == INTERPRETER {
            return Err("the program needs libraries that are not here");
        }
        if kind != LOAD {
            continue;
        }
        let flags = number::<4>(start, at + 4).ok_or(BROKEN)?;
        let part = Part {
            execute: flags & 1 != 0,
            write: flags & 2 != 0,
            read: flags & 4 != 0,
            offset: field(at + 8)?,
            address: field(at + 16)?,
            file: field(at + 32)?,
            memory: field(at + 40)?,
        };
        let after = parts.last().map_or(0, |last| last.address + last.memory);
        let fits = part.address >= after
            && part.file <= part.memory
            && (part.offset.checked_add(part.file)).is_some_and(|end| end <= size)
            && (part.address.checked_add(part.memory)).is_some_and(|end| end < END);
        if !fits {
            return Err(BROKEN);
        }
        if part.memory > 0 {
            parts.push(part);
        }
    }
    let inside = |address: u64, file: bool| {
        parts.iter().find(|part| {
            let length = if file { part.file } else { part.memory };
            address >= part.address && address - part.address < length
        })
    };
    if !inside(entry, true).is_some_and(|part| part.execute) {
        return Err(BROKEN);
    }
    let table = parts
        .iter()
        .find(|part| place >= part.offset && place - part.offset < part.file)
        .map(|part| part.address + (place - part.offset))
        .ok_or(BROKEN)?;
    Ok(Program {
        entry,
        moves,
        parts,
        table,
        count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARM: u16 = 183;

    fn part(kind: u32, flags: u32, offset: u64, address: u64, file: u64, memory: u64) -> Vec<u8> {
        let mut all = [kind.to_le_bytes(), flags.to_le_bytes()].concat();
        for field in [offset, address, address, file, memory, 0x10000] {
            all.extend(field.to_le_bytes());
        }
        all
    }

    fn program(entry: u64, parts: &[Vec<u8>]) -> Vec<u8> {
        let mut all = b"\x7fELF\x02\x01\x01".to_vec();
        all.resize(16, 0);
        for field in [2_u16, ARM] {
            all.extend(field.to_le_bytes());
        }
        all.extend(1_u32.to_le_bytes());
        for field in [entry, 64, 0] {
            all.extend(field.to_le_bytes());
        }
        all.extend(0_u32.to_le_bytes());
        for field in [64, 56, parts.len() as u16, 0, 0, 0] {
            all.extend(field.to_le_bytes());
        }
        assert_eq!(all.len(), HEADER);
        all.extend(parts.concat());
        all
    }

    #[test]
    fn finds_the_parts_and_the_table() {
        let code = part(1, 5, 0, 0x100_0000, 0x2000, 0x2000);
        let data = part(1, 6, 0x2000, 0x101_2000, 0x100, 0x900);
        let file = program(0x100_0100, &[code, data, part(0x6474_e551, 6, 0, 0, 0, 0)]);
        let found = read(&file, 0x3000, ARM).unwrap();
        assert!(!found.moves);
        assert_eq!((found.entry, found.table), (0x100_0100, 0x100_0040));
        assert_eq!((found.parts.len(), found.count), (2, 3));
        assert!(found.parts[0].execute && !found.parts[0].write);
        assert_eq!((found.parts[1].file, found.parts[1].memory), (0x100, 0x900));
    }

    #[test]
    fn refuses_what_it_cannot_start() {
        let code = part(1, 5, 0, 0x100_0000, 0x2000, 0x2000);
        let good = program(0x100_0100, std::slice::from_ref(&code));
        assert!(read(&good, 0x2000, ARM).is_ok());
        // Of another processor, cut, or not a program.
        assert!(read(&good, 0x2000, 62).is_err());
        assert!(read(&good, 0x1fff, ARM).is_err());
        assert!(read(&good[..80], 0x2000, ARM).is_err());
        assert!(read(b"PK", 2, ARM).is_err());
        // It starts where there is no code.
        let data = part(1, 6, 0x2000, 0x101_2000, 0x100, 0x900);
        assert!(read(&program(0x101_2000, &[code.clone(), data]), 0x3000, ARM).is_err());
        // One part over another, or out of the memory there is.
        let over = part(1, 6, 0, 0x100_1000, 0x10, 0x10);
        assert!(read(&program(0x100_0100, &[code.clone(), over]), 0x3000, ARM).is_err());
        let far = part(1, 6, 0, u64::MAX - 8, 0, 0x10);
        assert!(read(&program(0x100_0100, &[code.clone(), far]), 0x3000, ARM).is_err());
        // It needs the libraries of a system that is not here.
        let needs = part(3, 4, 0, 0x100_0000, 0x10, 0x10);
        assert!(read(&program(0x100_0100, &[needs, code]), 0x3000, ARM).is_err());
    }
}
