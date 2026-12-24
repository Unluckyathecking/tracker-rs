//! From the picture a browser hands over to the one the tracker wants.
//!
//! Browsers differ: planes together or apart, eight bits or more, brightness from 0 to
//! 255 or from 16 to 235, or already turned into red, green and blue. The tracker is
//! given one kind: planar 4:2:0, eight bits, 16 to 235. That is also what ffmpeg gives,
//! but for clips recorded from 0 to 255. It leaves those alone, while a browser may not
//! say that the clip was one, so here they have a little less contrast.

use tracker_core::image::Yuv;

/// How a picture is laid out in memory, in the words of WebCodecs.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    kind: Kind,
    /// Bits a sample beyond eight, each sample then filling two bytes.
    extra_bits: u32,
    /// Brightness from 0 to 255.
    full_range: bool,
    /// Where each plane starts and the bytes from one row to the next.
    planes: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Separate colour planes, with how many pixels across and down share a colour.
    Planar(usize, usize),
    /// Both colours in one plane, two by two pixels sharing each.
    Paired,
    /// Four bytes a pixel.
    Rgb {
        red_first: bool,
        weights: &'static [[i32; 3]; 3],
    },
}

/// Brightness and the two colours from red, green and blue, in 65536ths. Which one a
/// browser used is only known for the first; the second is its usual guess.
const BT709: [[i32; 3]; 3] = [
    [11_966, 40_254, 4064],
    [-6596, -22_189, 28_784],
    [28_784, -26_145, -2639],
];
const BT601: [[i32; 3]; 3] = [
    [16_829, 33_039, 6416],
    [-9714, -19_071, 28_784],
    [28_784, -24_103, -4681],
];

impl Layout {
    /// From the frame's format and colour space. `None` for a format not known.
    /// The offset and stride of each plane follow each other in `places`.
    pub fn new(format: &str, matrix: &str, full_range: bool, places: &[u32]) -> Option<Self> {
        let (name, extra_bits) = match format.split_once('P') {
            Some((name, "10")) => (name, 2),
            Some((name, "12")) => (name, 4),
            Some(_) => return None,
            None => (format, 0),
        };
        let weights = if matrix == "bt709" { &BT709 } else { &BT601 };
        let (kind, count) = match name {
            "I420" | "I420A" => (Kind::Planar(2, 2), 3),
            "I422" | "I422A" => (Kind::Planar(2, 1), 3),
            "I444" | "I444A" => (Kind::Planar(1, 1), 3),
            "NV12" => (Kind::Paired, 2),
            "RGBA" | "RGBX" | "BGRA" | "BGRX" => {
                let red_first = name.starts_with('R');
                (Kind::Rgb { red_first, weights }, 1)
            }
            _ => return None,
        };
        let planes: Vec<_> = places
            .chunks_exact(2)
            .take(count)
            .map(|place| (place[0] as usize, place[1] as usize))
            .collect();
        (planes.len() == count).then_some(Self {
            kind,
            extra_bits,
            full_range,
            planes,
        })
    }

    /// `None` if there are too few bytes for the size.
    pub fn read(&self, data: &[u8], width: usize, height: usize) -> Option<Yuv> {
        if width == 0 || height == 0 {
            return None;
        }
        let (half_width, half_height) = (width.div_ceil(2), height.div_ceil(2));
        let bytes = match self.kind {
            Kind::Rgb { red_first, weights } => {
                let rows = Rows::new(data, self.planes[0], 4 * width, height)?;
                from_rgb(&rows, red_first, weights, width)
            }
            Kind::Paired => {
                let mut out = self.plane(data, 0, width, height)?;
                let pairs = self.plane(data, 1, 2 * half_width, half_height)?;
                out.extend(pairs.chunks_exact(2).map(|pair| pair[0]));
                out.extend(pairs.chunks_exact(2).map(|pair| pair[1]));
                self.narrowed(out, width * height)
            }
            Kind::Planar(across, down) => {
                let mut out = self.plane(data, 0, width, height)?;
                for plane in 1..3 {
                    let (w, h) = (width.div_ceil(across), height.div_ceil(down));
                    let colour = self.plane(data, plane, w, h)?;
                    out.extend(shrink(colour, w, 2 / across, 2 / down));
                }
                self.narrowed(out, width * height)
            }
        };
        Yuv::new(width, height, bytes)
    }

    /// One plane with its rows together, in eight bits.
    fn plane(&self, data: &[u8], plane: usize, width: usize, height: usize) -> Option<Vec<u8>> {
        let deep = self.extra_bits > 0;
        let row_bytes = if deep { 2 * width } else { width };
        let rows = Rows::new(data, self.planes[plane], row_bytes, height)?;
        let mut out = Vec::with_capacity(width * height);
        if !deep {
            rows.iter().for_each(|row| out.extend_from_slice(row));
            return Some(out);
        }
        let half = 1 << (self.extra_bits - 1);
        let reduce = |pair: &[u8]| {
            let value = u32::from(u16::from_le_bytes([pair[0], pair[1]]));
            ((value + half) >> self.extra_bits).min(255) as u8
        };
        for row in rows.iter() {
            out.extend(row.chunks_exact(2).map(reduce));
        }
        Some(out)
    }

    /// Brightness and colour brought into the usual range.
    fn narrowed(&self, mut data: Vec<u8>, luma: usize) -> Vec<u8> {
        if self.full_range {
            // Brightness starts at 0 or 16, and colour is centred on 128 in both.
            let squeeze = |values: &mut [u8], size: f64, from: f64, to: f64| {
                let table: [u8; 256] =
                    std::array::from_fn(|v| ((v as f64 - from) * size / 255.0 + to).round() as u8);
                values.iter_mut().for_each(|v| *v = table[usize::from(*v)]);
            };
            let (bright, colour) = data.split_at_mut(luma);
            squeeze(bright, 219.0, 0.0, 16.0);
            squeeze(colour, 224.0, 128.0, 128.0);
        }
        data
    }
}

/// Rows of a plane that may have gaps between them.
struct Rows<'a> {
    data: &'a [u8],
    stride: usize,
    length: usize,
    count: usize,
}

impl<'a> Rows<'a> {
    fn new(data: &'a [u8], place: (usize, usize), length: usize, count: usize) -> Option<Self> {
        let (offset, stride) = place;
        let data = data.get(offset..)?;
        let end = stride.checked_mul(count - 1)?.checked_add(length)?;
        (stride >= length && end <= data.len()).then_some(Self {
            data,
            stride,
            length,
            count,
        })
    }

    fn iter(&self) -> impl Iterator<Item = &'a [u8]> {
        let rows = self.data.chunks(self.stride).take(self.count);
        rows.map(|row| &row[..self.length])
    }
}

/// Average each block of samples. Blocks cut short by the edge use what they have.
fn shrink(plane: Vec<u8>, width: usize, across: usize, down: usize) -> Vec<u8> {
    if (across, down) == (1, 1) {
        return plane;
    }
    let mut out = Vec::with_capacity(plane.len().div_ceil(across * down) + width);
    let mut totals = vec![0; width];
    for rows in plane.chunks(width * down) {
        // Down first, as going along whole rows is quicker.
        totals.fill(0);
        for row in rows.chunks_exact(width) {
            let both = totals.iter_mut().zip(row);
            both.for_each(|(total, value)| *total += u32::from(*value));
        }
        let height = rows.len() / width;
        out.extend(totals.chunks(across).map(|totals| {
            let count = (totals.len() * height) as u32;
            ((totals.iter().sum::<u32>() + count / 2) / count) as u8
        }));
    }
    out
}

fn from_rgb(rows: &Rows, red_first: bool, weights: &[[i32; 3]; 3], width: usize) -> Vec<u8> {
    let plane = |[r, g, b]: [i32; 3], zero: i32| {
        let [first, last] = if red_first { [r, b] } else { [b, r] };
        let value = |pixel: &[u8]| {
            let [x, y, z] = [pixel[0], pixel[1], pixel[2]].map(i32::from);
            let sum = first * x + g * y + last * z;
            (((sum + (1 << 15)) >> 16) + zero).clamp(0, 255) as u8
        };
        let mut out = Vec::with_capacity(width * rows.count);
        for row in rows.iter() {
            out.extend(row.chunks_exact(4).map(value));
        }
        out
    };
    let mut out = plane(weights[0], 16);
    for weights in &weights[1..] {
        out.extend(shrink(plane(*weights, 128), width, 2, 2));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Five by three, brightness 100 to 114, colours 60 to 65 and 200 to 205.
    fn expected() -> Vec<u8> {
        (100..115).chain(60..66).chain(200..206).collect()
    }

    fn read(format: &str, places: &[u32], data: &[u8]) -> Option<Vec<u8>> {
        let layout = Layout::new(format, "", false, places)?;
        layout.read(data, 5, 3).map(|image| image.data)
    }

    #[test]
    fn planes_apart_or_together_with_gaps_between_rows() {
        assert_eq!(
            read("I420", &[0, 5, 15, 3, 21, 3], &expected()),
            Some(expected())
        );
        let mut paired = vec![0; 8 * 3 + 7 * 2];
        for y in 0..3 {
            for x in 0..5 {
                paired[8 * y + x] = (100 + 5 * y + x) as u8;
            }
        }
        for y in 0..2 {
            for x in 0..3 {
                paired[24 + 7 * y + 2 * x] = (60 + 3 * y + x) as u8;
                paired[25 + 7 * y + 2 * x] = (200 + 3 * y + x) as u8;
            }
        }
        assert_eq!(read("NV12", &[0, 8, 24, 7], &paired), Some(expected()));
        // One byte short, rows that overlap, a plane missing, a format unheard of.
        assert_eq!(read("NV12", &[0, 8, 24, 7], &paired[..36]), None);
        assert_eq!(read("NV12", &[0, 4, 24, 7], &paired), None);
        assert_eq!(read("NV12", &[0, 8], &paired), None);
        assert_eq!(read("P016", &[0, 8, 24, 7], &paired), None);
    }

    #[test]
    fn ten_bits_are_rounded_to_eight() {
        let deep: Vec<u8> = expected()
            .iter()
            .flat_map(|v| (4 * u16::from(*v) + 1).to_le_bytes())
            .collect();
        let places = [0, 10, 30, 6, 42, 6];
        assert_eq!(read("I420P10", &places, &deep), Some(expected()));
        let brightest: Vec<u8> = [0xff, 0x03].repeat(27);
        assert_eq!(read("I420P10", &places, &brightest), Some(vec![255; 27]));
    }

    #[test]
    fn finer_colour_is_averaged() {
        let layout = Layout::new("I444", "", false, &[0, 2, 4, 2, 8, 2]).unwrap();
        let data = [50, 51, 52, 53, 10, 20, 30, 40, 200, 200, 201, 201];
        let image = layout.read(&data, 2, 2).unwrap();
        assert_eq!(image.data, [50, 51, 52, 53, 25, 201]);
        let layout = Layout::new("I422", "", false, &[0, 2, 4, 1, 6, 1]).unwrap();
        let image = layout.read(&[50, 51, 52, 53, 10, 20, 7, 9], 2, 2).unwrap();
        assert_eq!(image.data, [50, 51, 52, 53, 15, 8]);
    }

    #[test]
    fn full_range_is_brought_into_the_usual_one() {
        let layout = Layout::new("I420", "", true, &[0, 2, 4, 1, 5, 1]).unwrap();
        let image = layout.read(&[0, 255, 128, 64, 128, 255], 2, 2).unwrap();
        assert_eq!(image.data, [16, 235, 126, 71, 128, 240]);
    }

    #[test]
    fn red_green_and_blue_give_the_standard_values() {
        let read = |format, matrix, pixel: [u8; 4]| {
            let layout = Layout::new(format, matrix, false, &[0, 8]).unwrap();
            layout.read(&pixel.repeat(4), 2, 2).unwrap().data[3..].to_vec()
        };
        // Published values for white, black, and pure red and blue.
        assert_eq!(read("RGBA", "bt709", [255; 4]), [235, 128, 128]);
        assert_eq!(read("BGRX", "bt709", [0; 4]), [16, 128, 128]);
        assert_eq!(read("RGBA", "bt709", [255, 0, 0, 9]), [63, 102, 240]);
        assert_eq!(read("BGRA", "bt709", [255, 0, 0, 9]), [32, 240, 118]);
        assert_eq!(read("RGBX", "smpte170m", [255, 0, 0, 9]), [81, 90, 240]);
        assert_eq!(read("BGRX", "", [255, 0, 0, 9]), [41, 240, 110]);
    }
}
