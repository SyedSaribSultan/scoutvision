//! Small pictures of a film, for its cards. The same rules as the Apple engine's Still.swift.

use std::path::Path;

use jpeg_encoder::{ColorType, Encoder};

use crate::facts;
use crate::mpv::Node;

const WIDTH: usize = 544;
/// The average brightness, 0 to 255, from which one can tell what a small picture shows.
const ENOUGH_LIGHT: f64 = 45.0;

/// Blocks. Reads the film a second time on its own, so a film that plays goes on undisturbed.
pub fn write(path: &str, seconds: f64, to: &str) -> Result<(), String> {
    save(&image(path, seconds.max(0.0))?, to)
}

/// A picture that stands for the whole film: past the logos, before anything is given away, and not a dark one.
pub fn write_cover(path: &str, duration: f64, to: &str) -> Result<(), String> {
    let mut best: Result<(Image, f64), String> = Err("No picture could be made.".into());
    for part in [0.2, 0.25, 0.31, 0.38, 0.46] {
        let image = match image(path, duration * part) {
            Ok(image) => image,
            Err(error) => {
                best = best.or(Err(error));
                continue;
            }
        };
        let light = image.light();
        if best.as_ref().map_or(true, |(_, most)| light > *most) {
            best = Ok((image, light));
        }
        if light >= ENOUGH_LIGHT {
            break;
        }
    }
    save(&best?.0, to)
}

fn save(image: &Image, to: &str) -> Result<(), String> {
    let mut jpeg = vec![];
    Encoder::new(&mut jpeg, 80)
        .encode(&image.pixels, image.width as u16, image.height as u16, ColorType::Rgb)
        .map_err(|error| error.to_string())?;
    // Renamed when complete, so nobody ever reads half a picture.
    let unfinished = format!("{to}.{}.part", std::process::id());
    std::fs::write(&unfinished, jpeg).and_then(|()| std::fs::rename(&unfinished, to)).map_err(|error| {
        let _ = std::fs::remove_file(&unfinished);
        format!("The picture could not be written to {}: {error}", Path::new(to).display())
    })
}

fn image(path: &str, seconds: f64) -> Result<Image, String> {
    let start = format!("{seconds:.3}");
    // The nearest keyframe is good enough and comes at once. The picture under Dolby Vision is an ordinary one.
    let mpv = facts::open(path, &[("start", &start), ("hr-seek", "no"), ("aid", "no"), ("vf", "format:dolbyvision=no")])?;
    let track = mpv.get("current-tracks/video");
    if track.get("dolby-vision-profile").int() == Some(5) {
        // This one has nothing ordinary underneath, and its colours would come out green and violet.
        return Err("A film in Dolby Vision 5 gives no picture here yet.".into());
    }
    // mpv itself turns HDR into ordinary colours here.
    let shot = mpv.ask(&["screenshot-raw".into(), "video".into(), "rgba".into()])?;
    let params = mpv.get("video-params");
    Image::from(&shot, &params).ok_or_else(|| format!("No picture could be made at {start} s."))
}

struct Image {
    width: usize,
    height: usize,
    /// Red, green, blue, one byte each.
    pixels: Vec<u8>,
}

impl Image {
    fn from(shot: &Node, params: &Node) -> Option<Self> {
        let size = |key| shot.get(key).int().and_then(|value| usize::try_from(value).ok()).filter(|value| *value > 0);
        let (width, height, stride) = (size("w")?, size("h")?, size("stride")?);
        let Node::Bytes(data) = shot.get("data") else { return None };
        if data.len() < stride * (height - 1) + width * 4 {
            return None;
        }
        // The width as seen: a pixel is not always as wide as it is tall.
        let par = params.get("par").number().filter(|par| *par > 0.0).unwrap_or(1.0);
        let out_width = WIDTH.min(width);
        let out_height = ((out_width * height) as f64 / (width as f64 * par)).round().max(1.0) as usize;
        let out_height = out_height.min(height.max(1));
        let mut pixels = Vec::with_capacity(out_width * out_height * 3);
        for y in 0..out_height {
            let rows = y * height / out_height..((y + 1) * height / out_height).max(y * height / out_height + 1);
            for x in 0..out_width {
                let columns = x * width / out_width..((x + 1) * width / out_width).max(x * width / out_width + 1);
                let mut sum = [0usize; 3];
                for row in rows.clone() {
                    for column in columns.clone() {
                        let at = row * stride + column * 4;
                        for (channel, sum) in sum.iter_mut().enumerate() {
                            *sum += usize::from(data[at + channel]);
                        }
                    }
                }
                let count = rows.len() * columns.len();
                pixels.extend(sum.map(|sum| ((sum + count / 2) / count) as u8));
            }
        }
        let image = Self { width: out_width, height: out_height, pixels };
        Some(image.without_bars().unwrap_or(image))
    }

    fn brightness(&self, x: usize, y: usize) -> f64 {
        let at = (y * self.width + x) * 3;
        0.2126 * f64::from(self.pixels[at]) + 0.7152 * f64::from(self.pixels[at + 1]) + 0.0722 * f64::from(self.pixels[at + 2])
    }

    fn light(&self) -> f64 {
        let sum: f64 = (0..self.height).flat_map(|y| (0..self.width).map(move |x| (x, y))).map(|(x, y)| self.brightness(x, y)).sum();
        sum / (self.width * self.height) as f64
    }

    /// Bars come in equal pairs. Anything else that is black at an edge belongs to the scene.
    fn without_bars(&self) -> Option<Self> {
        let is_black = |x, y| self.brightness(x, y) < 8.0;
        let rows: Vec<_> = (0..self.height).map(|y| (0..self.width).all(|x| is_black(x, y))).collect();
        let columns: Vec<_> = (0..self.width).map(|x| (0..self.height).all(|y| is_black(x, y))).collect();
        let (top, side) = (bar(&rows), bar(&columns));
        if top + side == 0 {
            return None;
        }
        let (width, height) = (self.width - 2 * side, self.height - 2 * top);
        let pixels = (top..top + height).flat_map(|y| &self.pixels[(y * self.width + side) * 3..][..width * 3]).copied().collect();
        Some(Self { width, height, pixels })
    }
}

fn bar(lines: &[bool]) -> usize {
    let first = lines.iter().take_while(|black| **black).count();
    let last = lines.iter().rev().take_while(|black| **black).count();
    // One line more, because the edge of a bar is blurred.
    if first.min(last) > 2 && first.abs_diff(last) <= 4 && first < lines.len() / 3 { first.max(last) + 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars() {
        let mut pixels = vec![200u8; 60 * 30 * 3];
        pixels[..60 * 5 * 3].fill(0);
        pixels[60 * 25 * 3..].fill(0);
        let cut = Image { width: 60, height: 30, pixels }.without_bars().unwrap();
        assert_eq!((cut.width, cut.height), (60, 18));
        assert!(Image { width: 60, height: 30, pixels: vec![200; 60 * 30 * 3] }.without_bars().is_none());
    }
}
