//! Reading what ffmpeg prints about each frame.

/// A fraction such as a time base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ratio {
    pub top: i64,
    pub bottom: i64,
}

impl Ratio {
    pub fn parse(text: &str, separator: char) -> Option<Self> {
        let (top, bottom) = text.split_once(separator)?;
        let ratio = Self {
            top: top.trim().parse().ok()?,
            bottom: bottom.trim().parse().ok()?,
        };
        (ratio.top > 0 && ratio.bottom > 0).then_some(ratio)
    }

    pub fn value(self) -> f64 {
        self.top as f64 / self.bottom as f64
    }
}

/// One line of the `showinfo` filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// Units of the frame times that follow.
    TimeBase(Ratio),
    Frame(FrameInfo),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameInfo {
    /// Missing in a few raw streams.
    pub pts: Option<i64>,
    pub width: usize,
    pub height: usize,
    /// Whether the picture needs no other to decode it.
    pub whole: bool,
    /// Width of a pixel over its height. ffmpeg writes 0/1 for unknown.
    pub pixel_shape: Option<Ratio>,
}

pub fn parse(line: &str) -> Option<Line> {
    let line = line.strip_prefix("[Parsed_showinfo")?;
    let body = line.split_once(']')?.1;
    if let Some(rest) = body.trim_start().strip_prefix("config in time_base:") {
        return Ratio::parse(rest.split(',').next()?, '/').map(Line::TimeBase);
    }
    if !body.trim_start().starts_with("n:") {
        return None;
    }
    let (width, height) = field(body, " s:")?.split_once('x')?;
    Some(Line::Frame(FrameInfo {
        pts: field(body, " pts:")?.parse().ok(),
        width: width.parse().ok()?,
        height: height.parse().ok()?,
        whole: field(body, " iskey:") == Some("1"),
        pixel_shape: field(body, " sar:").and_then(|s| Ratio::parse(s, '/')),
    }))
}

/// The word after `name`, which may be padded with spaces.
fn field<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    body.split_once(name)?.1.split_whitespace().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_real_showinfo_lines() {
        let tag = "[Parsed_showinfo_0 @ 0000022a432dee80]";
        let base = parse(&format!(
            "{tag} config in time_base: 1/15360, frame_rate: 30/1"
        ));
        let ratio = |top, bottom| Ratio { top, bottom };
        assert_eq!(base, Some(Line::TimeBase(ratio(1, 15360))));
        let frame = parse(&format!(
            "{tag} n:   1 pts:    512 pts_time:0.0333333 duration:    512 \
             duration_time:0.0333333 fmt:yuv420p cl:left sar:1/1 s:320x240 i:P iskey:0 type:P "
        ));
        let expected = FrameInfo {
            pts: Some(512),
            width: 320,
            height: 240,
            whole: false,
            pixel_shape: Some(ratio(1, 1)),
        };
        assert_eq!(frame, Some(Line::Frame(expected)));
        let odd = parse(&format!(
            "{tag} n:   0 pts:NOPTS pts_time:NOPTS fmt:gray sar:0/1 s:8x6 i:P iskey:1 type:I"
        ));
        let expected = FrameInfo {
            pts: None,
            width: 8,
            height: 6,
            whole: true,
            pixel_shape: None,
        };
        assert_eq!(odd, Some(Line::Frame(expected)));
        assert_eq!(
            parse(&format!("{tag} color_range:unknown color_space:unknown")),
            None
        );
        assert_eq!(parse("[h264 @ 0x1] n: 1 pts: 2 s:4x4"), None);
    }
}
