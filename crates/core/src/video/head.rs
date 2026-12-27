//! What a picture's file says about itself at its beginning. That is enough to know the
//! size of thousands of pictures without decoding one.

use super::{VideoError, shown_size};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Png,
    Jpeg,
    Bmp,
    Tiff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    pub kind: Kind,
    /// As stored, before it is turned.
    pub size: (usize, usize),
    /// How a camera says that it was held, from 1 to 8 as in Exif. 1 is upright.
    pub turn: u16,
}

impl Head {
    /// Read it. An error says in words what is wrong with the file.
    pub fn read(file: impl Read + Seek) -> Result<Self, String> {
        let mut file = BufReader::new(file);
        let start = file.fill_buf().map_err(|why| why.to_string())?;
        let begins = |with: &[u8]| start.starts_with(with);
        let read: fn(&mut BufReader<_>) -> io::Result<Option<Self>> = if start.is_empty() {
            return Err("it is empty".into());
        } else if begins(b"\x89PNG\r\n\x1a\n") {
            png
        } else if begins(b"\xff\xd8\xff") {
            jpeg
        } else if begins(b"BM") {
            bmp
        } else if begins(b"II*\0") || begins(b"MM\0*") {
            tiff
        } else {
            return Err("it is damaged, or no picture of a kind that can be read".into());
        };
        let head = match read(&mut file) {
            Ok(Some(head)) => head,
            Err(why) if why.kind() != io::ErrorKind::UnexpectedEof => return Err(why.to_string()),
            _ => return Err("it is damaged".into()),
        };
        let (width, height) = head.size;
        match shown_size(width, height, None) {
            Ok(_) => Ok(head),
            Err(VideoError::Unreadable(why)) => Err(why),
            Err(why) => Err(why.to_string()),
        }
    }

    /// The size once it is upright.
    pub fn shown(&self) -> (usize, usize) {
        let (width, height) = self.size;
        if self.turn >= 5 {
            (height, width)
        } else {
            (width, height)
        }
    }
}

fn bytes<const N: usize>(file: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn upright(kind: Kind, width: u32, height: u32) -> Option<Head> {
    Some(Head {
        kind,
        size: (width as usize, height as usize),
        turn: 1,
    })
}

fn png(file: &mut (impl Read + Seek)) -> io::Result<Option<Head>> {
    file.seek(SeekFrom::Start(12))?;
    let [i, h, d, r] = bytes(file)?;
    let width = u32::from_be_bytes(bytes(file)?);
    let height = u32::from_be_bytes(bytes(file)?);
    let is_head = [i, h, d, r] == *b"IHDR";
    Ok(upright(Kind::Png, width, height).filter(|_| is_head))
}

fn bmp(file: &mut (impl Read + Seek)) -> io::Result<Option<Head>> {
    file.seek(SeekFrom::Start(14))?;
    if u32::from_le_bytes(bytes(file)?) == 12 {
        let width = u16::from_le_bytes(bytes(file)?);
        let height = u16::from_le_bytes(bytes(file)?);
        return Ok(upright(Kind::Bmp, width.into(), height.into()));
    }
    let width = i32::from_le_bytes(bytes(file)?);
    // Below zero if it is stored from the top.
    let height = i32::from_le_bytes(bytes(file)?);
    Ok(upright(
        Kind::Bmp,
        width.unsigned_abs(),
        height.unsigned_abs(),
    ))
}

fn jpeg(file: &mut (impl Read + Seek)) -> io::Result<Option<Head>> {
    file.seek(SeekFrom::Start(2))?;
    let mut turn = 1;
    loop {
        let [mark, mut kind] = bytes(file)?;
        if mark != 0xff {
            return Ok(None);
        }
        // Any number of these may stand before the kind.
        while kind == 0xff {
            [kind] = bytes(file)?;
        }
        let length = match kind {
            // These have no length.
            0x01 | 0xd0..=0xd7 => continue,
            // The picture has begun or ended without saying its size.
            0xd8..=0xda => return Ok(None),
            _ => u16::from_be_bytes(bytes(file)?),
        };
        let Some(length) = length.checked_sub(2) else {
            return Ok(None);
        };
        let is_size = matches!(kind, 0xc0..=0xcf) && !matches!(kind, 0xc4 | 0xc8 | 0xcc);
        if is_size {
            let [_, h1, h2, w1, w2] = bytes(file)?;
            let (width, height) = (u16::from_be_bytes([w1, w2]), u16::from_be_bytes([h1, h2]));
            let head = upright(Kind::Jpeg, width.into(), height.into());
            return Ok(head.map(|head| Head { turn, ..head }));
        }
        if kind == 0xe1 {
            let mut about = vec![0; length.into()];
            file.read_exact(&mut about)?;
            if let Some(exif) = about.strip_prefix(b"Exif\0\0") {
                let tags = tags(&mut io::Cursor::new(exif));
                turn = tags
                    .ok()
                    .flatten()
                    .and_then(|tags| tags.turn)
                    .unwrap_or(turn);
            }
        } else {
            file.seek_relative(length.into())?;
        }
    }
}

fn tiff(file: &mut (impl Read + Seek)) -> io::Result<Option<Head>> {
    let Some(tags) = tags(file)? else {
        return Ok(None);
    };
    let (Some(width), Some(height)) = (tags.width, tags.height) else {
        return Ok(None);
    };
    let head = upright(Kind::Tiff, width, height);
    let turn = tags.turn.unwrap_or(1);
    Ok(head.map(|head| Head { turn, ..head }))
}

struct Tags {
    width: Option<u32>,
    height: Option<u32>,
    turn: Option<u16>,
}

/// The list at the beginning of a TIFF, which is also how Exif is written.
fn tags(file: &mut (impl Read + Seek)) -> io::Result<Option<Tags>> {
    file.seek(SeekFrom::Start(0))?;
    let is_little = match bytes(file)? {
        [b'I', b'I', b'*', 0] => true,
        [b'M', b'M', 0, b'*'] => false,
        _ => return Ok(None),
    };
    let short = |b: [u8; 2]| {
        if is_little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        }
    };
    let long = |b: [u8; 4]| {
        if is_little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }
    };
    let list = long(bytes(file)?);
    file.seek(SeekFrom::Start(list.into()))?;
    let count = short(bytes(file)?);
    let mut tags = Tags {
        width: None,
        height: None,
        turn: None,
    };
    for _ in 0..count {
        let name = short(bytes(file)?);
        let size = short(bytes(file)?);
        let _: [u8; 4] = bytes(file)?;
        let value: [u8; 4] = bytes(file)?;
        let value = match size {
            3 => short([value[0], value[1]]).into(),
            4 => long(value),
            _ => continue,
        };
        match name {
            256 => tags.width = Some(value),
            257 => tags.height = Some(value),
            274 => {
                tags.turn = u16::try_from(value)
                    .ok()
                    .filter(|turn| (1..=8).contains(turn))
            }
            _ => {}
        }
    }
    Ok(Some(tags))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn read(file: &[u8]) -> Result<Head, String> {
        Head::read(Cursor::new(file))
    }

    fn head(kind: Kind, size: (usize, usize), turn: u16) -> Head {
        Head { kind, size, turn }
    }

    /// Width 5, height 3, and how it was held.
    fn list(turn: u8) -> Vec<u8> {
        let mut file = b"MM\0*\0\0\0\x08\0\x03".to_vec();
        for (name, value) in [(256_u16, 5), (257, 3), (274, turn)] {
            file.extend(name.to_be_bytes());
            file.extend([0, 3, 0, 0, 0, 1, 0, value, 0, 0]);
        }
        file
    }

    fn photo(turn: u8) -> Vec<u8> {
        let exif = [b"Exif\0\0".to_vec(), list(turn)].concat();
        let mut file = b"\xff\xd8\xff\xe0\0\x04ab\xff\xe1".to_vec();
        file.extend((exif.len() as u16 + 2).to_be_bytes());
        file.extend(exif);
        file.extend(b"\xff\xff\xc2\0\x0b\x08\0\x03\0\x05\x01\0\0\0");
        file
    }

    #[test]
    fn every_kind_tells_its_size() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x05\0\0\0\x03".to_vec();
        assert_eq!(read(&png), Ok(head(Kind::Png, (5, 3), 1)));
        png[12] = b'x';
        assert!(read(&png).is_err());
        let mut bmp = b"BM............\x28\0\0\0\x05\0\0\0".to_vec();
        bmp.extend((-3_i32).to_le_bytes());
        assert_eq!(read(&bmp), Ok(head(Kind::Bmp, (5, 3), 1)));
        assert_eq!(read(&list(1)), Ok(head(Kind::Tiff, (5, 3), 1)));
        assert_eq!(read(&photo(1)), Ok(head(Kind::Jpeg, (5, 3), 1)));
        let turned = read(&photo(6)).unwrap();
        assert_eq!((turned.turn, turned.shown()), (6, (3, 5)));
    }

    #[test]
    fn a_file_cut_short_anywhere_is_refused_and_never_a_panic() {
        for file in [photo(6), list(1)] {
            for end in 0..file.len() - 8 {
                assert!(read(&file[..end]).is_err(), "{end}");
            }
        }
        assert!(read(b"").unwrap_err().contains("empty"));
        assert!(read(b"hello").unwrap_err().contains("damaged"));
        let huge = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\x7f\0\0\x05\0\0\0\x03";
        assert!(read(huge).unwrap_err().contains("too large"));
    }
}
