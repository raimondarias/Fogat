//! Small pictures of what is made of textured boxes, the way Minecraft shows
//! its blocks in an inventory: seen from above and from one corner.

use crate::CoreError;
use base64::Engine as _;

pub type Point = [f32; 3];

/// Nothing Minecraft draws items with is larger; a file made to break us could.
const MAX_SIDE: u32 = 4096;
/// Each pixel is the average of this many by this many.
const SMOOTH: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

impl Picture {
    pub fn empty(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0; 4]; width * height],
        }
    }

    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        let (width, height) = reader.info().size();
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return None;
        }
        let mut raw = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut raw).ok()?;
        let raw = raw.get(..info.buffer_size())?;
        let pixels: Vec<[u8; 4]> = match info.color_type {
            png::ColorType::Rgba => raw
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| [p[0], p[1], p[2], p[3]])
                .collect(),
            png::ColorType::Rgb => raw
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
            png::ColorType::Grayscale => raw.iter().map(|p| [*p, *p, *p, 255]).collect(),
            png::ColorType::Indexed => return None,
        };
        let (width, height) = (width as usize, height as usize);
        (pixels.len() == width * height).then_some(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn at(&self, x: usize, y: usize) -> [u8; 4] {
        if x < self.width && y < self.height {
            self.pixels[y * self.width + x]
        } else {
            [0; 4]
        }
    }

    /// An animated texture has its frames one below another: the first one.
    pub fn first_frame(mut self) -> Self {
        if self.height > self.width && self.height.is_multiple_of(self.width) {
            self.height = self.width;
            self.pixels.truncate(self.width * self.width);
        }
        self
    }

    pub fn tinted(mut self, [r, g, b]: [u8; 3]) -> Self {
        let mix = |a: u8, b: u8| (u16::from(a) * u16::from(b) / 255) as u8;
        for pixel in &mut self.pixels {
            *pixel = [
                mix(pixel[0], r),
                mix(pixel[1], g),
                mix(pixel[2], b),
                pixel[3],
            ];
        }
        self
    }

    /// Puts another one on top, stretched to the size of this one.
    pub fn cover(&mut self, top: &Picture) {
        for y in 0..self.height {
            for x in 0..self.width {
                let above = top.at(x * top.width / self.width, y * top.height / self.height);
                let below = &mut self.pixels[y * self.width + x];
                *below = over(above, *below);
            }
        }
    }

    pub fn png(&self) -> Result<Vec<u8>, CoreError> {
        let failed = |err: png::EncodingError| {
            CoreError::message(format!("Could not draw the image: {err}"))
        };
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(failed)?;
        writer
            .write_image_data(self.pixels.as_flattened())
            .map_err(failed)?;
        writer.finish().map_err(failed)?;
        Ok(out)
    }
}

/// For an `<img>`, which cannot read files of the PC.
pub fn data_url(png: &[u8]) -> String {
    let text = base64::engine::general_purpose::STANDARD.encode(png);
    format!("data:image/png;base64,{text}")
}

fn over(above: [u8; 4], below: [u8; 4]) -> [u8; 4] {
    let (a, b) = (f32::from(above[3]) / 255.0, f32::from(below[3]) / 255.0);
    let alpha = a + b * (1.0 - a);
    if alpha <= 0.0 {
        return [0; 4];
    }
    let mix = |i: usize| {
        ((f32::from(above[i]) * a + f32::from(below[i]) * b * (1.0 - a)) / alpha).round() as u8
    };
    [mix(0), mix(1), mix(2), (alpha * 255.0).round() as u8]
}

/// One side of a box. Its corners go around it, from the top left one as
/// seen from outside, like those of its texture (from 0 to 1).
#[derive(Debug, Clone)]
pub struct Side {
    pub corners: [Point; 4],
    pub uv: [[f32; 2]; 4],
    /// Which of the pictures.
    pub picture: usize,
    /// Darker the more it looks away from the light.
    pub shaded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Up,
    Down,
    North,
    South,
    West,
    East,
}

impl Face {
    pub const ALL: [Face; 6] = [
        Face::Up,
        Face::Down,
        Face::North,
        Face::South,
        Face::West,
        Face::East,
    ];

    pub fn corners(self, [x0, y0, z0]: Point, [x1, y1, z1]: Point) -> [Point; 4] {
        match self {
            Face::Up => [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
            Face::Down => [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]],
            Face::North => [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]],
            Face::South => [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]],
            Face::West => [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]],
            Face::East => [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]],
        }
    }
}

pub fn square_uv(u0: f32, v0: f32, u1: f32, v1: f32) -> [[f32; 2]; 4] {
    [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
}

/// From where it is seen: degrees, and pixels per unit once centred.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub turn: Point,
    pub centre: Point,
    /// Moves it on the picture: to the right and up, in units.
    pub shift: [f32; 2],
    pub scale: f32,
    pub width: usize,
    pub height: usize,
}

pub fn rotate([x, y, z]: Point, axis: usize, degrees: f32) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    match axis {
        0 => [x, y * cos - z * sin, y * sin + z * cos],
        1 => [x * cos + z * sin, y, z * cos - x * sin],
        _ => [x * cos - y * sin, x * sin + y * cos, z],
    }
}

/// Paints the sides that look this way, the nearest on top.
pub fn draw(sides: &[Side], pictures: &[Picture], view: &View) -> Picture {
    let (width, height) = (view.width * SMOOTH, view.height * SMOOTH);
    let scale = view.scale * SMOOTH as f32;
    let mut layers: Vec<Vec<(f32, [u8; 4])>> = vec![Vec::new(); width * height];
    for side in sides {
        let Some(picture) = pictures.get(side.picture) else {
            continue;
        };
        let turned = side.corners.map(|corner| {
            let mut p = [0, 1, 2].map(|i| corner[i] - view.centre[i]);
            for axis in [2, 1, 0] {
                p = rotate(p, axis, view.turn[axis]);
            }
            p
        });
        let light = if side.shaded { light(&turned) } else { 1.0 };
        let [a, b, c, d] = turned.map(|p| {
            [
                width as f32 / 2.0 + (p[0] + view.shift[0]) * scale,
                height as f32 / 2.0 - (p[1] + view.shift[1]) * scale,
                p[2],
            ]
        });
        // Opposite corners are never on the same place of a box's side.
        for (points, uv) in [
            ([a, b, c], [side.uv[0], side.uv[1], side.uv[2]]),
            ([a, c, d], [side.uv[0], side.uv[2], side.uv[3]]),
        ] {
            triangle(points, uv, picture, light, width, height, &mut layers);
        }
    }
    let mut big = Picture::empty(width, height);
    for (pixel, mut found) in big.pixels.iter_mut().zip(layers) {
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, colour) in found {
            *pixel = over(colour, *pixel);
        }
    }
    shrink(&big)
}

/// The light Minecraft gives to blocks in an inventory: the top is the
/// brightest, then the left and then the right.
fn light([a, b, _, d]: &[Point; 4]) -> f32 {
    let (across, down) = (
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        [d[0] - a[0], d[1] - a[1], d[2] - a[2]],
    );
    let normal = [
        down[1] * across[2] - down[2] * across[1],
        down[2] * across[0] - down[0] * across[2],
        down[0] * across[1] - down[1] * across[0],
    ];
    let length = normal.iter().map(|n| n * n).sum::<f32>().sqrt();
    if length <= 0.0 {
        return 1.0;
    }
    let towards = -0.141 * normal[0] + 0.371 * normal[1] + 1.358 * normal[2];
    (towards / length).clamp(0.4, 1.0)
}

fn triangle(
    [a, b, c]: [Point; 3],
    uv: [[f32; 2]; 3],
    picture: &Picture,
    light: f32,
    width: usize,
    height: usize,
    layers: &mut [Vec<(f32, [u8; 4])>],
) {
    let cross = |p: Point, q: Point, x: f32, y: f32| {
        (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
    };
    let area = cross(a, b, c[0], c[1]);
    // It looks the other way, or is seen edgewise.
    if area.is_nan() || area < 1e-3 {
        return;
    }
    let range = |i: usize, limit: usize| {
        let low = a[i].min(b[i]).min(c[i]).floor().max(0.0) as usize;
        let high = (a[i].max(b[i]).max(c[i]).ceil().max(0.0) as usize).min(limit);
        low..high
    };
    for y in range(1, height) {
        for x in range(0, width) {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (wa, wb, wc) = (
                cross(b, c, px, py) / area,
                cross(c, a, px, py) / area,
                cross(a, b, px, py) / area,
            );
            // The diagonal belongs to one of the two halves only.
            if wa < 0.0 || wb < 0.0 || wc <= 0.0 && wb <= 0.0 || wc < 0.0 {
                continue;
            }
            let mix = |i: usize| wa * uv[0][i] + wb * uv[1][i] + wc * uv[2][i];
            let pick = |part: f32, size: usize| {
                ((part * size as f32).max(0.0) as usize).min(size.saturating_sub(1))
            };
            let [r, g, b_, alpha] =
                picture.at(pick(mix(0), picture.width), pick(mix(1), picture.height));
            if alpha < 4 {
                continue;
            }
            let lit = |colour: u8| (f32::from(colour) * light).round() as u8;
            let depth = wa * a[2] + wb * b[2] + wc * c[2];
            let layer = &mut layers[y * width + x];
            // Both halves of a side share their edge: it counts once.
            if !layer.iter().any(|(other, _)| (other - depth).abs() < 1e-5) {
                layer.push((depth, [lit(r), lit(g), lit(b_), alpha]));
            }
        }
    }
}

fn shrink(big: &Picture) -> Picture {
    let mut small = Picture::empty(big.width / SMOOTH, big.height / SMOOTH);
    for y in 0..small.height {
        for x in 0..small.width {
            let mut sum = [0u32; 4];
            for dy in 0..SMOOTH {
                for dx in 0..SMOOTH {
                    let p = big.at(x * SMOOTH + dx, y * SMOOTH + dy);
                    let alpha = u32::from(p[3]);
                    for i in 0..3 {
                        sum[i] += u32::from(p[i]) * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            if sum[3] > 0 {
                let colour = |i: usize| (sum[i] / sum[3]) as u8;
                let alpha = (sum[3] / (SMOOTH * SMOOTH) as u32) as u8;
                small.pixels[y * small.width + x] = [colour(0), colour(1), colour(2), alpha];
            }
        }
    }
    small
}

/// A box whose texture is unfolded, as Minecraft does with creatures: `uv` is
/// its corner in a texture of `texture` pixels.
#[derive(Debug, Clone, Copy)]
pub struct Unfolded {
    pub from: Point,
    pub size: Point,
    pub uv: [f32; 2],
    pub texture: [f32; 2],
    /// Makes it larger without touching its texture.
    pub grow: f32,
    /// Chests have theirs upside down.
    pub flipped: bool,
    pub picture: usize,
}

impl Unfolded {
    pub fn sides(&self) -> Vec<Side> {
        let [w, h, d] = self.size;
        let [u, v] = self.uv;
        let from = self.from.map(|n| n - self.grow);
        let to = [0, 1, 2].map(|i| self.from[i] + self.size[i] + self.grow);
        Face::ALL
            .iter()
            .map(|face| {
                let (x, y, wide, high) = match (face, self.flipped) {
                    (Face::Up, false) | (Face::Down, true) => (u + d, v, w, d),
                    (Face::Down, false) | (Face::Up, true) => (u + d + w, v, w, d),
                    // It looks at us (south): its right is on the west.
                    (Face::West, _) => (u, v + d, d, h),
                    (Face::South, _) => (u + d, v + d, w, h),
                    (Face::East, _) => (u + d + w, v + d, d, h),
                    (Face::North, _) => (u + 2.0 * d + w, v + d, w, h),
                };
                let [tw, th] = self.texture;
                let (mut top, mut bottom) = (y / th, (y + high) / th);
                if self.flipped {
                    std::mem::swap(&mut top, &mut bottom);
                }
                Side {
                    corners: face.corners(from, to),
                    uv: square_uv(x / tw, top, (x + wide) / tw, bottom),
                    picture: self.picture,
                    shaded: true,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(colour: [u8; 4]) -> Picture {
        let mut picture = Picture::empty(4, 4);
        picture.pixels.fill(colour);
        picture
    }

    #[test]
    fn a_png_comes_back_the_same() {
        let mut picture = plain([10, 20, 30, 255]);
        picture.pixels[5] = [1, 2, 3, 40];
        assert_eq!(Picture::read(&picture.png().unwrap()).unwrap(), picture);
        assert!(Picture::read(b"not a picture").is_none());
    }

    #[test]
    fn a_block_shows_three_of_its_sides_and_has_no_holes() {
        let sides: Vec<Side> = Face::ALL
            .iter()
            .enumerate()
            .map(|(picture, face)| Side {
                corners: face.corners([0.0; 3], [16.0; 3]),
                uv: square_uv(0.0, 0.0, 1.0, 1.0),
                picture,
                shaded: false,
            })
            .collect();
        let colours: Vec<[u8; 4]> = (0..6).map(|i| [i * 40, 0, 0, 255]).collect();
        let pictures: Vec<Picture> = colours.iter().map(|c| plain(*c)).collect();
        let view = View {
            turn: [30.0, 225.0, 0.0],
            centre: [8.0; 3],
            shift: [0.0; 2],
            scale: 2.5,
            width: 64,
            height: 64,
        };
        let drawn = draw(&sides, &pictures, &view);
        assert_eq!(drawn.at(0, 0)[3], 0);
        assert_eq!(drawn.at(32, 14), colours[0]); // Up
        assert_eq!(drawn.at(42, 42), colours[2]); // North
        assert_eq!(drawn.at(22, 42), colours[5]); // East
        for y in 20..44 {
            assert!(
                (12..52).all(|x| drawn.at(x, y)[3] == 255),
                "hole in row {y}"
            );
        }
    }
}
