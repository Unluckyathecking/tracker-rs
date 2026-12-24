//! Decoded pictures.

/// A planar YUV 4:2:0 picture. Colour planes are half size, rounded up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Yuv {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Yuv {
    /// Bytes in a picture of this size.
    pub fn byte_len(width: usize, height: usize) -> usize {
        width * height + 2 * width.div_ceil(2) * height.div_ceil(2)
    }

    /// `None` if `data` is the wrong length for the size.
    pub fn new(width: usize, height: usize, data: Vec<u8>) -> Option<Self> {
        (width > 0 && height > 0 && data.len() == Self::byte_len(width, height)).then_some(Self {
            width,
            height,
            data,
        })
    }

    /// Plane 0 is brightness, 1 and 2 are colour. Returns the bytes, width and height.
    pub fn plane(&self, plane: usize) -> (&[u8], usize, usize) {
        let luma = self.width * self.height;
        let (cw, ch) = (self.width.div_ceil(2), self.height.div_ceil(2));
        match plane {
            0 => (&self.data[..luma], self.width, self.height),
            1 => (&self.data[luma..luma + cw * ch], cw, ch),
            _ => (&self.data[luma + cw * ch..], cw, ch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_sizes_round_colour_planes_up() {
        assert_eq!(Yuv::byte_len(5, 3), 15 + 2 * 3 * 2);
        let image = Yuv::new(5, 3, vec![0; 27]).unwrap();
        assert_eq!(image.plane(2).0.len(), 6);
        assert!(Yuv::new(5, 3, vec![0; 26]).is_none());
    }
}
