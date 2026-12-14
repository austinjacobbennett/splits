//! 32-bit procedural pixel-art dungeon tiles, mossy stone obstacles, high-detail character &
//! zombie sprites, boss art, and beveled powerup card icons generated in memory.

use macroquad::miniquad::conf::Icon;
use macroquad::prelude::{FilterMode, Image, Texture2D};

use crate::domain::state::ObstacleKind;
use crate::domain::types::{BiomeKind, ClassId, EnemyKind, PowerupKind};

/// 16x16 neon zombie skull split by a cyan laser bolt (matches assets/splits.ico).
const ICON_GRID: [&str; 16] = [
    "..BBBBBBBBBBBB..",
    ".BKKKKKKKKKKKKB.",
    "BKKKOOOOOOKKCCKB",
    "BKKOGLLLLGOCWCKB",
    "BKOGGLLLLGOCWKKB",
    "BKOGGLLGGOCWKKPB",
    "BKOGEEGGOCWGGOKB",
    "BKOGEYGOCWGGDOKB",
    "BKOGGGOCWGEGDOKB",
    "BKODGOCWGGYGDOKB",
    "BKKOOCWGGDDGOKKB",
    "BPKOCWGOOGGGOKKB",
    "BKKCWKKOGOGGOKKB",
    "BKCCKKKOOOOOOKKB",
    ".BKKKKKKKKKKKKB.",
    "..BBBBBBBBBBBB..",
];

fn icon_color(ch: char) -> [u8; 4] {
    match ch {
        'K' => [14, 15, 26, 255],
        'B' => [48, 58, 96, 255],
        'O' => [20, 36, 24, 255],
        'G' => [92, 224, 96, 255],
        'L' => [168, 255, 134, 255],
        'D' => [46, 138, 62, 255],
        'E' => [255, 42, 92, 255],
        'Y' => [255, 220, 82, 255],
        'C' => [0, 240, 255, 255],
        'W' => [235, 255, 255, 255],
        'P' => [255, 62, 168, 255],
        _ => [0, 0, 0, 0],
    }
}

fn fill_scaled_icon<const N: usize>(size: usize) -> [u8; N] {
    let mut buf = [0u8; N];
    let scale = (size / 16).max(1);
    for (y, row) in ICON_GRID.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let rgba = icon_color(ch);
            for dy in 0..scale {
                for dx in 0..scale {
                    let py = y * scale + dy;
                    let px = x * scale + dx;
                    let idx = (py * size + px) * 4;
                    if idx + 4 <= N {
                        buf[idx..idx + 4].copy_from_slice(&rgba);
                    }
                }
            }
        }
    }
    buf
}

/// Builds a native multi-size window & taskbar icon for both the Launcher and Game windows.
#[must_use]
pub fn build_window_icon() -> Icon {
    Icon {
        small: fill_scaled_icon::<{ 16 * 16 * 4 }>(16),
        medium: fill_scaled_icon::<{ 32 * 32 * 4 }>(32),
        big: fill_scaled_icon::<{ 64 * 64 * 4 }>(64),
    }
}

/// Builds a crisp nearest-neighbor `Texture2D` of the 16x16 split-skull emblem.
#[must_use]
pub fn build_icon_texture() -> Texture2D {
    let bytes = fill_scaled_icon::<{ 16 * 16 * 4 }>(16);
    let img = Image {
        bytes: bytes.to_vec(),
        width: 16,
        height: 16,
    };
    let tex = Texture2D::from_image(&img);
    tex.set_filter(FilterMode::Nearest);
    tex
}

// ---------------------------------------------------------------------------
// 32-Bit Procedural RGBA Pixel Canvas & Shading Helpers
// ---------------------------------------------------------------------------

#[inline]
fn hash2d(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32)
        .wrapping_mul(0x27D4_EB2D)
        .wrapping_add((y as u32).wrapping_mul(0x1656_67B1))
        .wrapping_add(seed.wrapping_mul(0x9E37_79B9));
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^ (h >> 16)
}

#[inline]
fn shade_rgb(rgb: [u8; 3], delta: i16) -> [u8; 4] {
    [
        (i16::from(rgb[0]) + delta).clamp(0, 255) as u8,
        (i16::from(rgb[1]) + delta).clamp(0, 255) as u8,
        (i16::from(rgb[2]) + delta).clamp(0, 255) as u8,
        255,
    ]
}

#[inline]
fn lerp_rgba(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    [
        (f32::from(a[0]) * inv + f32::from(b[0]) * t).round() as u8,
        (f32::from(a[1]) * inv + f32::from(b[1]) * t).round() as u8,
        (f32::from(a[2]) * inv + f32::from(b[2]) * t).round() as u8,
        (f32::from(a[3]) * inv + f32::from(b[3]) * t).round() as u8,
    ]
}

struct PixelCanvas {
    w: usize,
    h: usize,
    bytes: Vec<u8>,
}

impl PixelCanvas {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            bytes: vec![0u8; w * h * 4],
        }
    }

    fn set(&mut self, x: i32, y: i32, rgba: [u8; 4]) {
        if x < 0 || y < 0 {
            return;
        }
        let (ux, uy) = (x as usize, y as usize);
        if ux >= self.w || uy >= self.h {
            return;
        }
        let idx = (uy * self.w + ux) * 4;
        self.bytes[idx..idx + 4].copy_from_slice(&rgba);
    }

    fn get(&self, x: i32, y: i32) -> [u8; 4] {
        if x < 0 || y < 0 {
            return [0, 0, 0, 0];
        }
        let (ux, uy) = (x as usize, y as usize);
        if ux >= self.w || uy >= self.h {
            return [0, 0, 0, 0];
        }
        let idx = (uy * self.w + ux) * 4;
        [
            self.bytes[idx],
            self.bytes[idx + 1],
            self.bytes[idx + 2],
            self.bytes[idx + 3],
        ]
    }

    fn blend(&mut self, x: i32, y: i32, src: [u8; 4]) {
        if src[3] == 0 {
            return;
        }
        if src[3] == 255 {
            self.set(x, y, src);
            return;
        }
        let dst = self.get(x, y);
        let sa = f32::from(src[3]) / 255.0;
        let da = f32::from(dst[3]) / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-4 {
            return;
        }
        let r = (f32::from(src[0]) * sa + f32::from(dst[0]) * da * (1.0 - sa)) / out_a;
        let g = (f32::from(src[1]) * sa + f32::from(dst[1]) * da * (1.0 - sa)) / out_a;
        let b = (f32::from(src[2]) * sa + f32::from(dst[2]) * da * (1.0 - sa)) / out_a;
        self.set(
            x,
            y,
            [
                r.clamp(0.0, 255.0) as u8,
                g.clamp(0.0, 255.0) as u8,
                b.clamp(0.0, 255.0) as u8,
                (out_a * 255.0).clamp(0.0, 255.0) as u8,
            ],
        );
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
        for py in y..(y + h) {
            for px in x..(x + w) {
                self.blend(px, py, rgba);
            }
        }
    }

    fn bevel_stone_rect(&mut self, x: i32, y: i32, w: i32, h: i32, base: [u8; 3], seed: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        for py in y..(y + h) {
            for px in x..(x + w) {
                let grain = ((hash2d(px, py, seed) % 15) as i16) - 7;
                let mut delta = grain;
                let lx = px - x;
                let ly = py - y;
                if lx == 0 || ly == 0 {
                    delta += 22;
                } else if lx == 1 || ly == 1 {
                    delta += 10;
                } else if lx == w - 1 || ly == h - 1 {
                    delta -= 24;
                } else if lx == w - 2 || ly == h - 2 {
                    delta -= 11;
                }
                self.set(px, py, shade_rgb(base, delta));
            }
        }
    }

    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rgba: [u8; 4]) {
        let min_x = (cx - rx - 1.0).floor() as i32;
        let max_x = (cx + rx + 1.0).ceil() as i32;
        let min_y = (cy - ry - 1.0).floor() as i32;
        let max_y = (cy + ry + 1.0).ceil() as i32;
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let dx = ((px as f32) + 0.5 - cx) / rx.max(0.1);
                let dy = ((py as f32) + 0.5 - cy) / ry.max(0.1);
                if dx * dx + dy * dy <= 1.0 {
                    self.blend(px, py, rgba);
                }
            }
        }
    }

    /// Renders a 32-bit top-left lit shaded ellipse with smooth highlight, shadow, and crisp outline.
    fn shaded_ellipse(
        &mut self,
        center: (f32, f32),
        radii: (f32, f32),
        tones: [[u8; 4]; 3],
        outline: [u8; 4],
    ) {
        let (cx, cy) = center;
        let (rx, ry) = radii;
        let [hi, mid, lo] = tones;
        let min_x = (cx - rx - 2.0).floor() as i32;
        let max_x = (cx + rx + 2.0).ceil() as i32;
        let min_y = (cy - ry - 2.0).floor() as i32;
        let max_y = (cy + ry + 2.0).ceil() as i32;
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let dx = ((px as f32) + 0.5 - cx) / rx.max(0.1);
                let dy = ((py as f32) + 0.5 - cy) / ry.max(0.1);
                let d = (dx * dx + dy * dy).sqrt();
                if d <= 1.0 {
                    // Directional light coming from top-left (-0.65, -0.75)
                    let light = (-dx * 0.62 - dy * 0.72 + 0.5).clamp(0.0, 1.0);
                    let col = if light >= 0.55 {
                        lerp_rgba(mid, hi, (light - 0.55) / 0.45)
                    } else {
                        lerp_rgba(lo, mid, light / 0.55)
                    };
                    self.set(px, py, col);
                } else if d <= 1.0 + (1.15 / rx.min(ry).max(1.5)) && outline[3] > 0 {
                    self.blend(px, py, outline);
                }
            }
        }
    }

    fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, rgba: [u8; 4]) {
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let mut x = x0;
        let mut y = y0;
        loop {
            self.blend(x, y, rgba);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// Paints dappled 32-bit moss pads with dark under-shadow and bright emerald tips.
    fn draw_moss_cluster(
        &mut self,
        center: (i32, i32),
        radius: i32,
        seed: u32,
        palette: [[u8; 3]; 3],
    ) {
        let (cx, cy) = center;
        let [dark, mid, bright] = palette;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let dist_sq = dx * dx + dy * dy;
                let h = hash2d(cx + dx, cy + dy, seed);
                let edge_jitter = (h % 3) as i32;
                if dist_sq <= (radius * radius) - edge_jitter {
                    let px = cx + dx;
                    let py = cy + dy;
                    let col = if dy > 0 && (h & 3) == 0 {
                        [dark[0], dark[1], dark[2], 235]
                    } else if dy < 0 && (h & 3) <= 1 {
                        [bright[0], bright[1], bright[2], 245]
                    } else {
                        [mid[0], mid[1], mid[2], 240]
                    };
                    self.blend(px, py, col);
                }
            }
        }
    }

    /// Draws an organic creeping green vine with tiny shaded leaves sprouting along its path.
    fn draw_vine(
        &mut self,
        start: (i32, i32),
        dir: (i32, i32),
        steps: i32,
        seed: u32,
        palette: [[u8; 3]; 3],
    ) {
        let (start_x, start_y) = start;
        let (dx_step, dy_step) = dir;
        let [stem, leaf_dark, leaf_bright] = palette;
        let mut x = start_x;
        let mut y = start_y;
        for step in 0..steps {
            self.blend(x, y, [stem[0], stem[1], stem[2], 245]);
            let h = hash2d(x, y, seed.wrapping_add(step as u32));
            if step % 2 == 1 {
                let side = if (h & 1) == 0 { 1 } else { -1 };
                let lx = x + if dy_step != 0 { side } else { 0 };
                let ly = y + if dx_step != 0 { side } else { 0 };
                self.blend(lx, ly, [leaf_dark[0], leaf_dark[1], leaf_dark[2], 240]);
                self.blend(
                    lx,
                    ly - 1,
                    [leaf_bright[0], leaf_bright[1], leaf_bright[2], 235],
                );
            }
            if h.is_multiple_of(3) {
                x += dx_step;
                y += dy_step;
            } else if dx_step == 0 {
                y += dy_step;
                x += ((h % 3) as i32) - 1;
            } else {
                x += dx_step;
                y += ((h % 3) as i32) - 1;
            }
        }
    }

    /// Adds a subtle dark 1px silhouette outline around non-transparent pixels for 32-bit readability.
    fn add_outline(&mut self, outline: [u8; 4]) {
        let orig = self.bytes.clone();
        let uw = self.w;
        let w = uw as i32;
        let h = self.h as i32;
        let alpha_at = |x: i32, y: i32| -> u8 {
            if x < 0 || y < 0 || x >= w || y >= h {
                0
            } else {
                orig[((y as usize) * uw + (x as usize)) * 4 + 3]
            }
        };
        for y in 0..h {
            for x in 0..w {
                if alpha_at(x, y) > 40 {
                    continue;
                }
                let touches = alpha_at(x - 1, y) > 120
                    || alpha_at(x + 1, y) > 120
                    || alpha_at(x, y - 1) > 120
                    || alpha_at(x, y + 1) > 120;
                if touches {
                    self.set(x, y, outline);
                }
            }
        }
    }

    fn into_texture(self) -> Texture2D {
        let img = Image {
            bytes: self.bytes,
            width: self.w as u16,
            height: self.h as u16,
        };
        let tex = Texture2D::from_image(&img);
        tex.set_filter(FilterMode::Nearest);
        tex
    }

    /// Produces both the 32-bit shaded sprite texture and a pure-white silhouette mask of its
    /// opaque body pixels (excluding soft ground shadows) for pixel-accurate colored outlines!
    fn into_texture_and_mask(self) -> (Texture2D, Texture2D) {
        let mut mask_bytes = vec![0u8; self.bytes.len()];
        for i in (0..self.bytes.len()).step_by(4) {
            if self.bytes[i + 3] >= 200 {
                mask_bytes[i] = 255;
                mask_bytes[i + 1] = 255;
                mask_bytes[i + 2] = 255;
                mask_bytes[i + 3] = 255;
            }
        }
        let sprite = Image {
            bytes: self.bytes,
            width: self.w as u16,
            height: self.h as u16,
        };
        let mask = Image {
            bytes: mask_bytes,
            width: self.w as u16,
            height: self.h as u16,
        };
        let tex = Texture2D::from_image(&sprite);
        tex.set_filter(FilterMode::Nearest);
        let mask_tex = Texture2D::from_image(&mask);
        mask_tex.set_filter(FilterMode::Nearest);
        (tex, mask_tex)
    }
}

// ---------------------------------------------------------------------------
// 32-Bit Dungeon Floor Tiles (Stone Flagstones + Mortar + Moss + Vines + Cracks)
// ---------------------------------------------------------------------------

fn build_dungeon_floor_tile(biome: BiomeKind, variant: usize) -> Texture2D {
    let mut c = PixelCanvas::new(32, 32);
    let seed = (variant as u32)
        .wrapping_mul(101)
        .wrapping_add(match biome {
            BiomeKind::OvergrownGraveyard => 11,
            BiomeKind::FloodedCatacombs => 29,
            BiomeKind::AshenBog => 53,
            BiomeKind::CrystalOssuary => 79,
        });

    let (mortar, stone_a, stone_b, moss_d, moss_m, moss_b) = match biome {
        BiomeKind::OvergrownGraveyard => (
            [20, 26, 28, 255],
            [56, 64, 70],
            [68, 76, 80],
            [24, 74, 38],
            [44, 128, 56],
            [88, 186, 76],
        ),
        BiomeKind::FloodedCatacombs => (
            [14, 24, 34, 255],
            [46, 62, 76],
            [56, 74, 88],
            [20, 78, 72],
            [38, 126, 108],
            [74, 182, 152],
        ),
        BiomeKind::AshenBog => (
            [22, 18, 20, 255],
            [58, 52, 54],
            [70, 62, 60],
            [42, 72, 32],
            [72, 114, 44],
            [116, 158, 64],
        ),
        BiomeKind::CrystalOssuary => (
            [22, 22, 34, 255],
            [64, 62, 82],
            [76, 74, 96],
            [30, 86, 78],
            [54, 140, 126],
            [98, 204, 184],
        ),
    };

    // Deep recessed stone mortar backdrop
    c.fill_rect(0, 0, 32, 32, mortar);

    // Staggered 32-bit flagstone masonry blocks (4 rows, interlocking seams)
    let blocks: &[(i32, i32, i32, i32, bool)] = match variant % 4 {
        0 => &[
            (1, 1, 14, 14, true),
            (17, 1, 14, 14, false),
            (1, 17, 8, 14, false),
            (11, 17, 13, 14, true),
            (26, 17, 5, 14, false),
        ],
        1 => &[
            (1, 1, 19, 10, true),
            (22, 1, 9, 10, false),
            (1, 13, 11, 10, false),
            (14, 13, 17, 10, true),
            (1, 25, 15, 6, true),
            (18, 25, 13, 6, false),
        ],
        2 => &[
            (1, 1, 10, 15, false),
            (13, 1, 18, 15, true),
            (1, 18, 16, 13, true),
            (19, 18, 12, 13, false),
        ],
        _ => &[
            (1, 1, 15, 13, true),
            (18, 1, 13, 13, false),
            (1, 16, 12, 15, false),
            (15, 16, 16, 15, true),
        ],
    };

    for (bi, &(bx, by, bw, bh, alt)) in blocks.iter().enumerate() {
        let col = if alt { stone_a } else { stone_b };
        c.bevel_stone_rect(bx, by, bw, bh, col, seed.wrapping_add(bi as u32 * 17));
    }

    // Fine stone hairline cracks
    let crack_col = [18, 22, 26, 210];
    match variant % 4 {
        0 => {
            c.draw_line(5, 4, 9, 8, crack_col);
            c.draw_line(9, 8, 8, 12, crack_col);
            c.draw_line(22, 20, 26, 25, crack_col);
        }
        1 => {
            c.draw_line(16, 15, 22, 19, crack_col);
            c.draw_line(6, 5, 11, 7, crack_col);
        }
        2 => {
            c.draw_line(19, 6, 25, 11, crack_col);
            c.draw_line(7, 22, 12, 27, crack_col);
        }
        _ => {
            c.draw_line(4, 19, 9, 24, crack_col);
            c.draw_line(21, 5, 26, 9, crack_col);
        }
    }

    // Lush emerald moss pads creeping out of flagstone crevices
    match variant % 4 {
        0 => {
            c.draw_moss_cluster((16, 15), 4, seed + 3, [moss_d, moss_m, moss_b]);
            c.draw_moss_cluster((2, 16), 3, seed + 9, [moss_d, moss_m, moss_b]);
            c.draw_vine((15, 16), (1, 1), 10, seed + 13, [moss_d, moss_m, moss_b]);
        }
        1 => {
            c.draw_moss_cluster((20, 12), 4, seed + 5, [moss_d, moss_m, moss_b]);
            c.draw_moss_cluster((12, 24), 3, seed + 11, [moss_d, moss_m, moss_b]);
            c.draw_vine((21, 11), (-1, 1), 11, seed + 19, [moss_d, moss_m, moss_b]);
            c.draw_vine((2, 24), (1, 0), 8, seed + 23, [moss_d, moss_m, moss_b]);
        }
        2 => {
            c.draw_moss_cluster((12, 16), 5, seed + 7, [moss_d, moss_m, moss_b]);
            c.draw_moss_cluster((28, 3), 3, seed + 15, [moss_d, moss_m, moss_b]);
            c.draw_vine((11, 16), (1, -1), 9, seed + 27, [moss_d, moss_m, moss_b]);
        }
        _ => {
            c.draw_moss_cluster((14, 15), 4, seed + 13, [moss_d, moss_m, moss_b]);
            c.draw_moss_cluster((26, 28), 3, seed + 21, [moss_d, moss_m, moss_b]);
            c.draw_vine((16, 15), (1, 1), 10, seed + 31, [moss_d, moss_m, moss_b]);
        }
    }

    c.into_texture()
}

// ---------------------------------------------------------------------------
// 32-Bit Solid Dungeon Obstacles (Pillars, Mossy Walls, Torch Columns, Sarcophagi)
// ---------------------------------------------------------------------------

fn build_obstacle_texture(kind: ObstacleKind, variant: usize) -> Texture2D {
    let seed = (variant as u32).wrapping_mul(37).wrapping_add(17);
    let moss_d = [22, 76, 36];
    let moss_m = [44, 138, 56];
    let moss_b = [96, 206, 82];
    let outline = [14, 18, 22, 255];

    match kind {
        ObstacleKind::StonePillar | ObstacleKind::TorchColumn => {
            let mut c = PixelCanvas::new(40, 40);
            // Soft cast floor shadow
            c.fill_ellipse(21.0, 29.0, 17.5, 10.5, [8, 10, 14, 145]);
            // Stepped 3D stone plinth base
            c.fill_rect(4, 16, 32, 20, outline);
            c.bevel_stone_rect(5, 17, 30, 18, [64, 72, 80], seed + 1);
            // Chiseled upper pillar face (front elevation depth)
            c.bevel_stone_rect(6, 21, 14, 13, [76, 84, 92], seed + 2);
            c.bevel_stone_rect(20, 21, 14, 13, [68, 76, 84], seed + 3);
            // Top capstone slab with bevels
            c.fill_rect(6, 4, 28, 20, outline);
            c.bevel_stone_rect(7, 5, 26, 18, [104, 114, 122], seed + 4);
            c.bevel_stone_rect(10, 8, 20, 12, [118, 128, 136], seed + 5);
            // Weathered cracks on capstone
            c.draw_line(11, 7, 16, 12, [34, 40, 46, 220]);
            c.draw_line(26, 15, 30, 20, [34, 40, 46, 220]);

            // Lush emerald moss & trailing vines draping down the stonework
            if variant.is_multiple_of(2) {
                c.draw_moss_cluster((11, 9), 4, seed + 11, [moss_d, moss_m, moss_b]);
                c.draw_moss_cluster((28, 18), 4, seed + 12, [moss_d, moss_m, moss_b]);
                c.draw_vine((10, 11), (0, 1), 19, seed + 13, [moss_d, moss_m, moss_b]);
                c.draw_vine((29, 17), (0, 1), 15, seed + 14, [moss_d, moss_m, moss_b]);
            } else {
                c.draw_moss_cluster((28, 9), 4, seed + 15, [moss_d, moss_m, moss_b]);
                c.draw_moss_cluster((11, 20), 4, seed + 16, [moss_d, moss_m, moss_b]);
                c.draw_vine((28, 10), (0, 1), 18, seed + 17, [moss_d, moss_m, moss_b]);
                c.draw_vine((13, 18), (1, 1), 13, seed + 18, [moss_d, moss_m, moss_b]);
            }

            if kind == ObstacleKind::TorchColumn {
                // Wrought-iron dungeon brazier sconce + glowing coal bed on top
                c.shaded_ellipse(
                    (20.0, 14.0),
                    (7.2, 5.6),
                    [[92, 98, 110, 255], [50, 54, 64, 255], [22, 24, 30, 255]],
                    outline,
                );
                c.shaded_ellipse(
                    (20.0, 13.5),
                    (5.0, 3.6),
                    [
                        [255, 228, 112, 255],
                        [255, 132, 34, 255],
                        [168, 38, 18, 255],
                    ],
                    [34, 16, 12, 255],
                );
                // Iron corner rivets
                for (rx, ry) in [(13, 14), (27, 14), (20, 9), (20, 19)] {
                    c.set(rx, ry, [148, 156, 168, 255]);
                }
            }
            c.into_texture()
        }
        ObstacleKind::MossyWall => {
            let mut c = PixelCanvas::new(64, 36);
            // Ground drop shadow
            c.fill_rect(4, 26, 58, 9, [8, 10, 14, 140]);
            // Dark outline frame
            c.fill_rect(2, 4, 60, 28, outline);
            // Front masonry wall elevation (2 staggered brick courses)
            c.bevel_stone_rect(3, 19, 18, 12, [68, 76, 84], seed + 1);
            c.bevel_stone_rect(22, 19, 20, 12, [74, 82, 90], seed + 2);
            c.bevel_stone_rect(43, 19, 18, 12, [64, 72, 80], seed + 3);
            // Top chiseled wall cap (3 hefty flagstones)
            c.bevel_stone_rect(3, 5, 21, 13, [104, 114, 122], seed + 4);
            c.bevel_stone_rect(25, 5, 17, 13, [114, 124, 132], seed + 5);
            c.bevel_stone_rect(43, 5, 18, 13, [100, 110, 118], seed + 6);
            // Cracks in stonework
            c.draw_line(14, 7, 19, 15, [32, 38, 44, 220]);
            c.draw_line(35, 19, 39, 28, [32, 38, 44, 220]);
            c.draw_line(49, 8, 54, 15, [32, 38, 44, 220]);

            // Heavy overhanging moss & cascading green ivy vines
            c.draw_moss_cluster((12, 8), 5, seed + 20, [moss_d, moss_m, moss_b]);
            c.draw_moss_cluster((34, 7), 4, seed + 21, [moss_d, moss_m, moss_b]);
            c.draw_moss_cluster((52, 10), 5, seed + 22, [moss_d, moss_m, moss_b]);
            c.draw_moss_cluster((24, 19), 4, seed + 23, [moss_d, moss_m, moss_b]);
            c.draw_vine((11, 10), (0, 1), 18, seed + 24, [moss_d, moss_m, moss_b]);
            c.draw_vine((33, 8), (0, 1), 20, seed + 25, [moss_d, moss_m, moss_b]);
            c.draw_vine((51, 12), (0, 1), 17, seed + 26, [moss_d, moss_m, moss_b]);
            if variant % 2 == 1 {
                c.draw_moss_cluster((43, 28), 4, seed + 27, [moss_d, moss_m, moss_b]);
            }
            c.into_texture()
        }
        ObstacleKind::Sarcophagus => {
            let mut c = PixelCanvas::new(56, 36);
            // Cast shadow
            c.fill_rect(5, 25, 48, 9, [8, 10, 14, 145]);
            // Outer base stone coffin
            c.fill_rect(3, 5, 50, 26, outline);
            c.bevel_stone_rect(4, 19, 48, 11, [66, 70, 82], seed + 1);
            // Beveled carved stone lid
            c.bevel_stone_rect(5, 6, 46, 13, [108, 112, 126], seed + 2);
            c.bevel_stone_rect(9, 8, 38, 9, [126, 130, 144], seed + 3);
            // Carved stone relief cross & skull motif on lid
            c.fill_rect(26, 9, 4, 7, [76, 80, 96, 255]);
            c.fill_rect(18, 11, 20, 3, [76, 80, 96, 255]);
            c.shaded_ellipse(
                (14.0, 12.5),
                (3.2, 3.0),
                [
                    [214, 212, 196, 255],
                    [158, 156, 146, 255],
                    [96, 94, 92, 255],
                ],
                outline,
            );
            c.set(13, 12, [34, 30, 38, 255]);
            c.set(15, 12, [34, 30, 38, 255]);
            // Ancient crack & creeping dungeon greenery
            c.draw_line(36, 7, 42, 17, [30, 34, 42, 230]);
            c.draw_moss_cluster((42, 9), 5, seed + 30, [moss_d, moss_m, moss_b]);
            c.draw_moss_cluster((10, 24), 4, seed + 31, [moss_d, moss_m, moss_b]);
            c.draw_vine((41, 10), (0, 1), 18, seed + 32, [moss_d, moss_m, moss_b]);
            c.draw_vine((18, 18), (-1, 1), 10, seed + 33, [moss_d, moss_m, moss_b]);
            c.into_texture()
        }
    }
}

// ---------------------------------------------------------------------------
// High-Detail 32x32 32-Bit Player Class Sprites
// ---------------------------------------------------------------------------

fn build_player_sprite(class: ClassId) -> (Texture2D, Texture2D) {
    let mut c = PixelCanvas::new(32, 32);
    let outline = [12, 14, 22, 255];

    // Subtle ground contact shadow
    c.fill_ellipse(16.0, 27.5, 8.5, 3.0, [6, 8, 12, 140]);

    match class {
        ClassId::Ranger => {
            // Hooded cobalt-and-emerald scout with glowing cyan tactical visor & carbine rifle
            // Flowing ranger cloak behind torso
            c.shaded_ellipse(
                (15.0, 18.5),
                (8.5, 8.8),
                [[56, 124, 152, 255], [34, 82, 112, 255], [18, 44, 68, 255]],
                outline,
            );
            // Armored boots
            c.fill_rect(11, 24, 4, 5, [38, 46, 62, 255]);
            c.fill_rect(17, 24, 4, 5, [30, 38, 52, 255]);
            c.fill_rect(11, 27, 4, 2, [22, 26, 36, 255]);
            c.fill_rect(17, 27, 4, 2, [22, 26, 36, 255]);
            // Layered tunic & leather chest rig
            c.shaded_ellipse(
                (16.0, 18.0),
                (6.2, 6.5),
                [[82, 186, 218, 255], [42, 126, 178, 255], [22, 66, 112, 255]],
                outline,
            );
            // Leather bandolier strap & silver buckle
            c.draw_line(11, 14, 20, 22, [126, 82, 48, 255]);
            c.draw_line(12, 14, 21, 22, [92, 58, 34, 255]);
            c.fill_rect(15, 17, 3, 3, [218, 232, 246, 255]);
            // Shoulder pauldrons
            c.shaded_ellipse(
                (9.8, 15.2),
                (3.2, 2.8),
                [[134, 176, 198, 255], [76, 114, 142, 255], [38, 62, 86, 255]],
                outline,
            );
            c.shaded_ellipse(
                (22.2, 15.2),
                (3.2, 2.8),
                [[134, 176, 198, 255], [76, 114, 142, 255], [38, 62, 86, 255]],
                outline,
            );
            // Hooded helmet + glowing cyan visor
            c.shaded_ellipse(
                (16.0, 9.2),
                (6.2, 5.8),
                [[88, 222, 240, 255], [42, 146, 184, 255], [20, 74, 112, 255]],
                outline,
            );
            c.fill_rect(11, 8, 10, 4, [18, 24, 38, 255]);
            c.fill_rect(12, 9, 8, 2, [78, 246, 255, 255]);
            c.fill_rect(13, 9, 4, 1, [235, 255, 255, 255]);
            // Held Carbine Rifle (right side)
            c.fill_rect(20, 16, 10, 3, [64, 74, 92, 255]);
            c.fill_rect(21, 16, 8, 1, [176, 194, 214, 255]);
            c.fill_rect(28, 16, 3, 2, [96, 246, 255, 255]);
        }
        ClassId::Breacher => {
            // Heavy steel-and-amber armored vanguard with double-barrel scattergun
            // Heavy steel greaves
            c.fill_rect(10, 23, 5, 6, [74, 82, 98, 255]);
            c.fill_rect(17, 23, 5, 6, [62, 70, 86, 255]);
            c.fill_rect(10, 23, 2, 5, [148, 162, 184, 255]);
            // Broad riveted armor chestplate
            c.shaded_ellipse(
                (16.0, 18.0),
                (8.2, 7.2),
                [
                    [198, 212, 228, 255],
                    [122, 134, 156, 255],
                    [56, 64, 82, 255],
                ],
                outline,
            );
            // Glowing amber blast-core emblem on chest
            c.fill_rect(13, 15, 6, 5, [255, 162, 46, 255]);
            c.fill_rect(14, 16, 4, 2, [255, 232, 146, 255]);
            // Massive steel shoulder pauldrons with amber stripes
            c.shaded_ellipse(
                (8.0, 15.0),
                (4.2, 4.0),
                [
                    [214, 224, 238, 255],
                    [136, 148, 168, 255],
                    [64, 72, 92, 255],
                ],
                outline,
            );
            c.shaded_ellipse(
                (24.0, 15.0),
                (4.2, 4.0),
                [
                    [214, 224, 238, 255],
                    [136, 148, 168, 255],
                    [64, 72, 92, 255],
                ],
                outline,
            );
            c.fill_rect(6, 14, 4, 2, [255, 162, 46, 255]);
            c.fill_rect(22, 14, 4, 2, [255, 162, 46, 255]);
            // Heavy juggernaut iron helm + amber visor slit
            c.shaded_ellipse(
                (16.0, 9.2),
                (6.8, 5.8),
                [[255, 198, 96, 255], [212, 128, 42, 255], [112, 58, 20, 255]],
                outline,
            );
            c.fill_rect(11, 8, 10, 3, [22, 20, 26, 255]);
            c.fill_rect(12, 9, 8, 2, [255, 236, 124, 255]);
            // Heavy Twin-Barrel Scattergun
            c.fill_rect(20, 17, 10, 4, [52, 58, 72, 255]);
            c.fill_rect(21, 17, 9, 1, [172, 186, 204, 255]);
            c.fill_rect(21, 19, 9, 1, [142, 154, 174, 255]);
            c.fill_rect(19, 18, 3, 3, [146, 86, 44, 255]);
        }
        ClassId::Pyro => {
            // Crimson-and-brass alchemist pyromancer with glowing fuel pack & flamethrower
            // Brass fuel tank peeking behind shoulder
            c.shaded_ellipse(
                (10.5, 16.0),
                (3.8, 5.6),
                [[255, 212, 96, 255], [206, 138, 36, 255], [112, 62, 16, 255]],
                outline,
            );
            // Scorched boots
            c.fill_rect(11, 24, 4, 5, [46, 28, 28, 255]);
            c.fill_rect(17, 24, 4, 5, [38, 22, 24, 255]);
            // Crimson fire-resistant coat
            c.shaded_ellipse(
                (16.0, 18.5),
                (7.2, 7.2),
                [[255, 108, 72, 255], [198, 44, 48, 255], [102, 18, 28, 255]],
                outline,
            );
            // Molten brass chest harness
            c.fill_rect(13, 14, 6, 7, [242, 168, 48, 255]);
            c.fill_rect(14, 15, 4, 4, [255, 232, 118, 255]);
            // Flame-crested hood & glowing golden goggles
            c.shaded_ellipse(
                (16.0, 9.5),
                (6.2, 5.6),
                [[255, 146, 62, 255], [214, 52, 46, 255], [116, 20, 26, 255]],
                outline,
            );
            // Flickering flame crest on crown
            c.fill_ellipse(16.0, 4.2, 3.2, 2.6, [255, 218, 78, 255]);
            c.fill_ellipse(16.0, 3.8, 1.8, 1.6, [255, 252, 214, 255]);
            // Goggles
            c.fill_rect(11, 8, 10, 4, [28, 18, 22, 255]);
            c.fill_rect(12, 9, 3, 2, [255, 236, 98, 255]);
            c.fill_rect(17, 9, 3, 2, [255, 236, 98, 255]);
            // Bronze Flamethrower nozzle with pilot flame
            c.fill_rect(20, 17, 9, 3, [148, 92, 44, 255]);
            c.fill_rect(21, 17, 7, 1, [238, 184, 96, 255]);
            c.fill_ellipse(29.5, 18.0, 2.2, 2.0, [255, 198, 56, 255]);
            c.set(29, 18, [255, 255, 224, 255]);
        }
        ClassId::Arcanist => {
            // Deep violet & cyan battlemage with pointed hood, glowing eyes, & volt coil staff
            // Flowing velvet mage robes
            c.shaded_ellipse(
                (16.0, 20.5),
                (7.6, 7.8),
                [[172, 104, 255, 255], [108, 46, 188, 255], [48, 18, 96, 255]],
                outline,
            );
            // Glowing cyan arcane stole down center
            c.fill_rect(14, 14, 4, 13, [48, 198, 242, 255]);
            c.fill_rect(15, 15, 2, 11, [168, 248, 255, 255]);
            // Pointed arcane hood + shadowed face
            c.shaded_ellipse(
                (16.0, 10.2),
                (6.2, 5.4),
                [
                    [198, 128, 255, 255],
                    [128, 56, 212, 255],
                    [56, 20, 108, 255],
                ],
                outline,
            );
            // Hood peak
            c.shaded_ellipse(
                (16.0, 5.2),
                (3.6, 3.2),
                [
                    [214, 148, 255, 255],
                    [136, 62, 220, 255],
                    [66, 24, 124, 255],
                ],
                outline,
            );
            // Shadowed hood cavity + piercing cyan mage eyes
            c.fill_ellipse(16.0, 10.6, 4.2, 3.0, [14, 12, 26, 255]);
            c.fill_rect(13, 10, 2, 2, [96, 248, 255, 255]);
            c.fill_rect(17, 10, 2, 2, [96, 248, 255, 255]);
            // Crackling Volt Coil Staff (right side)
            c.draw_line(24, 6, 24, 27, [156, 174, 204, 255]);
            c.draw_line(25, 6, 25, 27, [86, 98, 124, 255]);
            c.shaded_ellipse(
                (24.5, 7.0),
                (3.4, 3.4),
                [
                    [235, 255, 255, 255],
                    [68, 232, 255, 255],
                    [38, 106, 218, 255],
                ],
                outline,
            );
        }
    }

    c.add_outline(outline);
    c.into_texture_and_mask()
}

// ---------------------------------------------------------------------------
// High-Detail 32x32 32-Bit Regular Zombie Sprites
// ---------------------------------------------------------------------------

fn build_enemy_sprite(kind: EnemyKind) -> (Texture2D, Texture2D) {
    match kind {
        EnemyKind::BossMarrowKing | EnemyKind::BossPyreJuggernaut | EnemyKind::BossPlagueArchon => {
            return build_boss_sprite(kind);
        }
        _ => {}
    }

    let mut c = PixelCanvas::new(32, 32);
    let outline = [14, 16, 20, 255];
    c.fill_ellipse(16.0, 27.5, 8.2, 2.8, [6, 8, 12, 135]);

    match kind {
        EnemyKind::Shambler => {
            // Hunched rotting crypt zombie with torn rags, exposed ribs, outstretched claws, glowing red eyes
            // Tattered dark-brown dungeon trousers & legs
            c.fill_rect(11, 22, 4, 6, [66, 52, 42, 255]);
            c.fill_rect(17, 22, 4, 6, [54, 42, 34, 255]);
            // Rotting torso + tattered tunic
            c.shaded_ellipse(
                (16.0, 18.0),
                (6.5, 6.5),
                [[124, 198, 108, 255], [72, 134, 68, 255], [36, 72, 38, 255]],
                outline,
            );
            // Torn rag patches + exposed ivory ribs!
            c.fill_rect(11, 16, 10, 6, [84, 66, 50, 255]);
            c.fill_rect(13, 16, 6, 5, [34, 24, 26, 255]);
            for ry in [16, 18, 20] {
                c.fill_rect(13, ry, 2, 1, [228, 220, 196, 255]);
                c.fill_rect(17, ry, 2, 1, [228, 220, 196, 255]);
            }
            // Outstretched rotting clawed arms
            c.shaded_ellipse(
                (8.2, 16.5),
                (3.8, 2.4),
                [[134, 210, 114, 255], [76, 146, 72, 255], [38, 80, 42, 255]],
                outline,
            );
            c.shaded_ellipse(
                (23.8, 16.5),
                (3.8, 2.4),
                [[134, 210, 114, 255], [76, 146, 72, 255], [38, 80, 42, 255]],
                outline,
            );
            // Mottled zombie head + glowing crimson eyes + bloody jaw
            c.shaded_ellipse(
                (16.0, 9.5),
                (6.2, 5.6),
                [[152, 228, 126, 255], [88, 168, 82, 255], [42, 92, 46, 255]],
                outline,
            );
            c.fill_rect(12, 8, 3, 2, [255, 48, 72, 255]);
            c.fill_rect(17, 8, 3, 2, [255, 48, 72, 255]);
            c.set(13, 8, [255, 220, 196, 255]);
            c.set(18, 8, [255, 220, 196, 255]);
            // Open bloody maw
            c.fill_rect(13, 12, 6, 2, [96, 18, 28, 255]);
            c.set(14, 12, [238, 232, 206, 255]);
            c.set(17, 12, [238, 232, 206, 255]);
        }
        EnemyKind::Spitter => {
            // Venomous acid ghoul with glowing toxic green-yellow bile sacs & tattered cowl
            c.fill_rect(11, 22, 4, 6, [44, 62, 46, 255]);
            c.fill_rect(17, 22, 4, 6, [36, 52, 38, 255]);
            // Hunched cloak body
            c.shaded_ellipse(
                (16.0, 18.5),
                (7.2, 6.8),
                [[98, 178, 74, 255], [52, 112, 48, 255], [24, 56, 28, 255]],
                outline,
            );
            // Glowing neon acid blisters on shoulders!
            c.shaded_ellipse(
                (9.0, 14.5),
                (3.8, 3.4),
                [
                    [238, 255, 134, 255],
                    [146, 242, 62, 255],
                    [62, 146, 36, 255],
                ],
                outline,
            );
            c.shaded_ellipse(
                (23.0, 14.5),
                (3.8, 3.4),
                [
                    [238, 255, 134, 255],
                    [146, 242, 62, 255],
                    [62, 146, 36, 255],
                ],
                outline,
            );
            // Acid-drenched head + swollen glowing yellow throat sac
            c.shaded_ellipse(
                (16.0, 9.5),
                (6.0, 5.4),
                [
                    [198, 255, 118, 255],
                    [116, 204, 66, 255],
                    [48, 108, 36, 255],
                ],
                outline,
            );
            c.shaded_ellipse(
                (16.0, 14.0),
                (4.2, 2.8),
                [
                    [255, 255, 152, 255],
                    [192, 246, 58, 255],
                    [94, 156, 34, 255],
                ],
                outline,
            );
            c.fill_rect(12, 8, 3, 2, [255, 62, 76, 255]);
            c.fill_rect(17, 8, 3, 2, [255, 62, 76, 255]);
            // Dripping toxic spit
            c.fill_rect(15, 16, 2, 4, [186, 255, 92, 255]);
        }
        EnemyKind::Bloater => {
            // Massive swollen grotesque dungeon bloater with pulsing magenta/amber pustules!
            c.fill_rect(10, 23, 5, 5, [62, 44, 58, 255]);
            c.fill_rect(17, 23, 5, 5, [52, 36, 48, 255]);
            // Huge distended belly & body
            c.shaded_ellipse(
                (16.0, 17.5),
                (10.8, 9.0),
                [[188, 164, 136, 255], [122, 92, 86, 255], [64, 42, 52, 255]],
                outline,
            );
            // Glowing volatile pustules across belly
            c.shaded_ellipse(
                (11.5, 16.5),
                (3.6, 3.2),
                [
                    [255, 236, 112, 255],
                    [255, 96, 148, 255],
                    [142, 32, 88, 255],
                ],
                outline,
            );
            c.shaded_ellipse(
                (20.5, 18.0),
                (3.8, 3.4),
                [
                    [255, 236, 112, 255],
                    [255, 96, 148, 255],
                    [142, 32, 88, 255],
                ],
                outline,
            );
            c.shaded_ellipse(
                (16.0, 21.0),
                (2.8, 2.4),
                [
                    [255, 244, 152, 255],
                    [255, 128, 62, 255],
                    [152, 42, 34, 255],
                ],
                outline,
            );
            // Sunken bloated skull-head
            c.shaded_ellipse(
                (16.0, 8.8),
                (6.2, 5.0),
                [[176, 198, 128, 255], [112, 138, 76, 255], [58, 72, 46, 255]],
                outline,
            );
            c.fill_rect(12, 8, 3, 2, [255, 232, 72, 255]);
            c.fill_rect(17, 8, 3, 2, [255, 232, 72, 255]);
            c.fill_rect(13, 11, 6, 2, [82, 16, 36, 255]);
        }
        EnemyKind::Screamer => {
            // Spectral violet banshee-zombie floating in tattered burial shrouds
            // Tattered floating wraith tail
            c.shaded_ellipse(
                (16.0, 19.0),
                (7.6, 8.6),
                [[198, 112, 255, 255], [122, 48, 196, 255], [48, 18, 92, 255]],
                outline,
            );
            // Wispy shroud ribs
            c.draw_line(10, 24, 8, 29, [142, 68, 224, 220]);
            c.draw_line(16, 25, 16, 30, [186, 112, 255, 220]);
            c.draw_line(22, 24, 24, 29, [142, 68, 224, 220]);
            // Skeletal outstretched arms
            c.draw_line(9, 15, 4, 12, [218, 212, 228, 255]);
            c.draw_line(23, 15, 28, 12, [218, 212, 228, 255]);
            // Pale screaming skull head + gaping shrieking jaw
            c.shaded_ellipse(
                (16.0, 10.0),
                (6.0, 6.2),
                [
                    [244, 238, 255, 255],
                    [186, 168, 212, 255],
                    [98, 78, 128, 255],
                ],
                outline,
            );
            c.fill_rect(12, 8, 3, 3, [255, 62, 186, 255]);
            c.fill_rect(17, 8, 3, 3, [255, 62, 186, 255]);
            c.set(13, 9, [255, 238, 255, 255]);
            c.set(18, 9, [255, 238, 255, 255]);
            // Wide howling mouth glowing cyan-magenta
            c.fill_ellipse(16.0, 14.2, 2.8, 3.0, [24, 10, 36, 255]);
            c.fill_ellipse(16.0, 14.2, 1.4, 1.8, [124, 244, 255, 255]);
        }
        EnemyKind::NecroTurret => {
            // Cursed carved stone-and-bone necromantic obelisk turret with glowing eye
            c.bevel_stone_rect(6, 20, 20, 9, [78, 84, 98], 41);
            c.bevel_stone_rect(9, 8, 14, 14, [96, 102, 118], 42);
            // Iron chains & horned bone crown
            c.draw_line(7, 8, 11, 13, [224, 216, 196, 255]);
            c.draw_line(25, 8, 21, 13, [224, 216, 196, 255]);
            c.shaded_ellipse(
                (16.0, 13.5),
                (6.2, 6.2),
                [
                    [238, 232, 212, 255],
                    [168, 162, 148, 255],
                    [92, 88, 84, 255],
                ],
                outline,
            );
            // Blazing golden-amber necromantic turret eye
            c.shaded_ellipse(
                (16.0, 13.5),
                (3.6, 3.6),
                [
                    [255, 250, 196, 255],
                    [255, 178, 42, 255],
                    [198, 52, 28, 255],
                ],
                outline,
            );
            c.fill_rect(15, 12, 2, 3, [28, 14, 18, 255]);
            // Glowing emerald runes on pedestal
            c.fill_rect(10, 23, 3, 2, [82, 248, 136, 255]);
            c.fill_rect(19, 23, 3, 2, [82, 248, 136, 255]);
        }
        EnemyKind::BossMarrowKing | EnemyKind::BossPyreJuggernaut | EnemyKind::BossPlagueArchon => {
            unreachable!()
        }
    }

    c.add_outline(outline);
    c.into_texture_and_mask()
}

// ---------------------------------------------------------------------------
// High-Detail 48x48 32-Bit Boss Sprites
// ---------------------------------------------------------------------------

fn build_boss_sprite(kind: EnemyKind) -> (Texture2D, Texture2D) {
    let mut c = PixelCanvas::new(48, 48);
    let outline = [12, 12, 18, 255];
    c.fill_ellipse(24.0, 42.5, 16.5, 4.5, [6, 8, 12, 155]);

    match kind {
        EnemyKind::BossMarrowKing => {
            // Tattered crimson royal mantle
            c.shaded_ellipse(
                (24.0, 29.0),
                (16.5, 13.5),
                [[198, 46, 68, 255], [128, 24, 42, 255], [64, 12, 24, 255]],
                outline,
            );
            // Dark iron & gilded bone breastplate
            c.shaded_ellipse(
                (24.0, 27.5),
                (11.8, 11.0),
                [[152, 162, 182, 255], [82, 90, 112, 255], [38, 42, 56, 255]],
                outline,
            );
            // Exposed gilded ribcage across armor
            for ry in [23, 26, 29, 32] {
                c.fill_rect(18, ry, 5, 2, [242, 234, 208, 255]);
                c.fill_rect(25, ry, 5, 2, [242, 234, 208, 255]);
            }
            // Spiked shoulder pauldrons
            c.shaded_ellipse(
                (11.0, 23.5),
                (6.2, 5.4),
                [
                    [238, 228, 198, 255],
                    [156, 146, 124, 255],
                    [76, 70, 62, 255],
                ],
                outline,
            );
            c.shaded_ellipse(
                (37.0, 23.5),
                (6.2, 5.4),
                [
                    [238, 228, 198, 255],
                    [156, 146, 124, 255],
                    [76, 70, 62, 255],
                ],
                outline,
            );
            // Royal skull head + blazing crimson eyes
            c.shaded_ellipse(
                (24.0, 14.5),
                (9.2, 8.2),
                [
                    [252, 246, 226, 255],
                    [198, 190, 168, 255],
                    [112, 104, 92, 255],
                ],
                outline,
            );
            // Golden jagged crown
            c.fill_rect(15, 6, 18, 4, [248, 198, 52, 255]);
            for cx in [16, 21, 26, 31] {
                c.fill_rect(cx, 2, 3, 5, [255, 226, 98, 255]);
            }
            c.fill_rect(23, 7, 2, 2, [255, 48, 86, 255]);
            // Blazing eye sockets & skeletal teeth
            c.fill_rect(18, 13, 4, 3, [255, 38, 68, 255]);
            c.fill_rect(26, 13, 4, 3, [255, 38, 68, 255]);
            c.fill_rect(19, 14, 2, 1, [255, 240, 192, 255]);
            c.fill_rect(27, 14, 2, 1, [255, 240, 192, 255]);
            c.fill_rect(19, 19, 10, 3, [32, 24, 28, 255]);
            for tx in [20, 22, 24, 26, 28] {
                c.fill_rect(tx, 19, 1, 2, [246, 240, 220, 255]);
            }
            // Runeblade greatsword on right side
            c.draw_line(40, 8, 40, 36, [218, 232, 248, 255]);
            c.draw_line(41, 8, 41, 36, [132, 152, 178, 255]);
            c.draw_line(39, 12, 39, 32, [255, 76, 104, 255]);
            c.fill_rect(36, 32, 9, 3, [248, 198, 52, 255]);
        }
        EnemyKind::BossPyreJuggernaut => {
            // Colossal obsidian-and-magma furnace colossus with glowing lava veins & burning cleaver
            c.shaded_ellipse(
                (24.0, 28.5),
                (16.2, 13.5),
                [[108, 72, 68, 255], [56, 36, 40, 255], [24, 16, 22, 255]],
                outline,
            );
            // Blazing molten furnace core in chest!
            c.shaded_ellipse(
                (24.0, 28.0),
                (8.5, 7.2),
                [
                    [255, 252, 196, 255],
                    [255, 148, 34, 255],
                    [198, 38, 18, 255],
                ],
                outline,
            );
            // Iron furnace grate bars over molten chest
            for gx in [19, 23, 27] {
                c.fill_rect(gx, 21, 2, 14, [38, 32, 38, 255]);
            }
            // Colossal horned magma shoulders
            c.shaded_ellipse(
                (9.5, 22.0),
                (7.0, 6.5),
                [[255, 142, 48, 255], [152, 44, 34, 255], [48, 20, 24, 255]],
                outline,
            );
            c.shaded_ellipse(
                (38.5, 22.0),
                (7.0, 6.5),
                [[255, 142, 48, 255], [152, 44, 34, 255], [48, 20, 24, 255]],
                outline,
            );
            // Horned obsidian helm
            c.shaded_ellipse(
                (24.0, 13.5),
                (9.0, 7.8),
                [[112, 82, 78, 255], [58, 42, 46, 255], [26, 18, 24, 255]],
                outline,
            );
            // Swept bull-demon iron horns
            c.draw_line(15, 10, 7, 3, [255, 178, 62, 255]);
            c.draw_line(16, 11, 8, 4, [186, 68, 34, 255]);
            c.draw_line(33, 10, 41, 3, [255, 178, 62, 255]);
            c.draw_line(32, 11, 40, 4, [186, 68, 34, 255]);
            // Blazing molten visor eyes
            c.fill_rect(18, 12, 5, 3, [255, 238, 112, 255]);
            c.fill_rect(25, 12, 5, 3, [255, 238, 112, 255]);
            // Flaming butcher cleaver
            c.fill_rect(38, 10, 7, 22, [255, 122, 36, 255]);
            c.fill_rect(39, 11, 4, 20, [122, 118, 128, 255]);
            c.fill_rect(43, 11, 2, 20, [255, 244, 152, 255]);
        }
        _ => {
            // BossPlagueArchon: Winged eldritch violet-and-toxic-emerald arch-lich!
            // Sweeping spectral plague wings
            c.shaded_ellipse(
                (10.0, 22.0),
                (9.0, 13.0),
                [[146, 255, 112, 255], [64, 168, 72, 255], [24, 66, 42, 255]],
                outline,
            );
            c.shaded_ellipse(
                (38.0, 22.0),
                (9.0, 13.0),
                [[146, 255, 112, 255], [64, 168, 72, 255], [24, 66, 42, 255]],
                outline,
            );
            // Floating eldritch void robes
            c.shaded_ellipse(
                (24.0, 29.0),
                (11.8, 13.5),
                [[198, 104, 255, 255], [112, 42, 192, 255], [46, 16, 92, 255]],
                outline,
            );
            // Glowing emerald plague censer core
            c.shaded_ellipse(
                (24.0, 27.5),
                (5.6, 5.6),
                [
                    [226, 255, 168, 255],
                    [98, 244, 112, 255],
                    [34, 122, 62, 255],
                ],
                outline,
            );
            // Floating bone-and-violet halo behind skull
            c.draw_line(14, 6, 34, 6, [186, 255, 134, 255]);
            c.draw_line(16, 4, 32, 4, [186, 112, 255, 255]);
            // Horned archon mask with 4 glowing eyes
            c.shaded_ellipse(
                (24.0, 14.5),
                (8.8, 8.2),
                [
                    [242, 232, 255, 255],
                    [168, 146, 198, 255],
                    [82, 62, 112, 255],
                ],
                outline,
            );
            c.fill_rect(18, 12, 3, 2, [96, 255, 134, 255]);
            c.fill_rect(27, 12, 3, 2, [96, 255, 134, 255]);
            c.fill_rect(19, 15, 2, 2, [255, 78, 196, 255]);
            c.fill_rect(27, 15, 2, 2, [255, 78, 196, 255]);
        }
    }

    c.add_outline(outline);
    c.into_texture_and_mask()
}

// ---------------------------------------------------------------------------
// 32-Bit Beveled & Shaded Powerup Card Icons (24x24 from crisp hand-crafted art)
// ---------------------------------------------------------------------------

fn common_palette(ch: char) -> [u8; 4] {
    match ch {
        'O' => [14, 15, 24, 255],
        'W' => [244, 250, 255, 255],
        'C' => [48, 238, 255, 255],
        'B' => [34, 128, 224, 255],
        'G' => [94, 222, 98, 255],
        'L' => [176, 255, 132, 255],
        'D' => [42, 122, 56, 255],
        'R' => [255, 56, 86, 255],
        'A' => [255, 154, 48, 255],
        'Y' => [255, 224, 78, 255],
        'P' => [206, 98, 255, 255],
        'M' => [255, 76, 178, 255],
        'S' => [156, 172, 204, 255],
        'T' => [86, 96, 126, 255],
        'I' => [124, 224, 255, 255],
        'H' => [246, 238, 218, 255],
        _ => [0, 0, 0, 0],
    }
}

/// Renders a 2x-upscaled 32-bit beveled, specular-shaded icon texture from a hand-crafted grid.
fn sprite_32bit_from_grid(grid: &[&str], palette: fn(char) -> [u8; 4]) -> Texture2D {
    let gh = grid.len();
    let gw = grid.first().map_or(1, |r| r.chars().count());
    let mut c = PixelCanvas::new(gw * 2, gh * 2);
    for (y, row) in grid.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let base = palette(ch);
            if base[3] == 0 {
                continue;
            }
            let bx = (x * 2) as i32;
            let by = (y * 2) as i32;
            if ch == 'O' {
                c.fill_rect(bx, by, 2, 2, base);
            } else {
                // 32-bit micro-bevel shading per 2x2 subpixel cell (bright top-left, rich bottom-right)
                let hi = shade_rgb([base[0], base[1], base[2]], 28);
                let lo = shade_rgb([base[0], base[1], base[2]], -24);
                c.set(bx, by, hi);
                c.set(bx + 1, by, base);
                c.set(bx, by + 1, base);
                c.set(bx + 1, by + 1, lo);
            }
        }
    }
    c.into_texture()
}

/// Collection of pre-baked 32-bit dungeon textures, obstacles, detailed sprites, and card icons.
pub struct SpriteAtlas {
    pub icon: Texture2D,
    pub floor_tiles: [[Texture2D; 4]; 4],
    pub obs_pillar: [Texture2D; 2],
    pub obs_wall: [Texture2D; 2],
    pub obs_torch_column: [Texture2D; 2],
    pub obs_sarcophagus: [Texture2D; 2],
    pub ranger: (Texture2D, Texture2D),
    pub breacher: (Texture2D, Texture2D),
    pub pyro: (Texture2D, Texture2D),
    pub arcanist: (Texture2D, Texture2D),
    pub shambler: (Texture2D, Texture2D),
    pub spitter: (Texture2D, Texture2D),
    pub bloater: (Texture2D, Texture2D),
    pub screamer: (Texture2D, Texture2D),
    pub turret: (Texture2D, Texture2D),
    pub boss: (Texture2D, Texture2D),
    pub boss_pyre: (Texture2D, Texture2D),
    pub boss_archon: (Texture2D, Texture2D),
    pub powerups: [Texture2D; PowerupKind::COUNT],
}

impl SpriteAtlas {
    #[must_use]
    pub fn load() -> Self {
        let floor_tiles = [
            [
                build_dungeon_floor_tile(BiomeKind::OvergrownGraveyard, 0),
                build_dungeon_floor_tile(BiomeKind::OvergrownGraveyard, 1),
                build_dungeon_floor_tile(BiomeKind::OvergrownGraveyard, 2),
                build_dungeon_floor_tile(BiomeKind::OvergrownGraveyard, 3),
            ],
            [
                build_dungeon_floor_tile(BiomeKind::FloodedCatacombs, 0),
                build_dungeon_floor_tile(BiomeKind::FloodedCatacombs, 1),
                build_dungeon_floor_tile(BiomeKind::FloodedCatacombs, 2),
                build_dungeon_floor_tile(BiomeKind::FloodedCatacombs, 3),
            ],
            [
                build_dungeon_floor_tile(BiomeKind::AshenBog, 0),
                build_dungeon_floor_tile(BiomeKind::AshenBog, 1),
                build_dungeon_floor_tile(BiomeKind::AshenBog, 2),
                build_dungeon_floor_tile(BiomeKind::AshenBog, 3),
            ],
            [
                build_dungeon_floor_tile(BiomeKind::CrystalOssuary, 0),
                build_dungeon_floor_tile(BiomeKind::CrystalOssuary, 1),
                build_dungeon_floor_tile(BiomeKind::CrystalOssuary, 2),
                build_dungeon_floor_tile(BiomeKind::CrystalOssuary, 3),
            ],
        ];

        let obs_pillar = [
            build_obstacle_texture(ObstacleKind::StonePillar, 0),
            build_obstacle_texture(ObstacleKind::StonePillar, 1),
        ];
        let obs_wall = [
            build_obstacle_texture(ObstacleKind::MossyWall, 0),
            build_obstacle_texture(ObstacleKind::MossyWall, 1),
        ];
        let obs_torch_column = [
            build_obstacle_texture(ObstacleKind::TorchColumn, 0),
            build_obstacle_texture(ObstacleKind::TorchColumn, 1),
        ];
        let obs_sarcophagus = [
            build_obstacle_texture(ObstacleKind::Sarcophagus, 0),
            build_obstacle_texture(ObstacleKind::Sarcophagus, 1),
        ];

        let powerups = [
            // 0: RED — Crimson Fury
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".ORRRRRRRRO.",
                    "ORRRWWWWWRRO",
                    "ORRWWWWWWRRO",
                    "ORRWW..WWRRO",
                    "ORRWWWWWWRRO",
                    "ORRRW..WRRRO",
                    "ORRRW..WRRRO",
                    ".ORRRRRRRRO.",
                    "..OOOOOOOO..",
                ],
                common_palette,
            ),
            // 1: ORANGE — Solar Split
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".OAAAAAAAAO.",
                    "OAW..WW..WAO",
                    "OAAW.WW.WAAO",
                    "OAAAWWWWAAAO",
                    "OAAAAWWAAAAO",
                    "OAAAAWWAAAAO",
                    "OAAAAWWAAAAO",
                    ".OAAAAAAAAO.",
                    "..OOOOOOOO..",
                ],
                common_palette,
            ),
            // 2: YELLOW — Arc Overdrive
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".OYYYYYYYYO.",
                    "OYYYYWWYYYYO",
                    "OYYYWWYYYYYO",
                    "OYYWWWWWWYYO",
                    "OYYYYWWYYYYO",
                    "OYYYWWYYYYYO",
                    "OYYWWYYYYYYO",
                    ".OYYYYYYYYO.",
                    "..OOOOOOOO..",
                ],
                common_palette,
            ),
            // 3: GREEN — Venom Pierce
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".OGGGGGGGGO.",
                    "OGGGGWWGGGGO",
                    "OGGGGGWWGGGO",
                    "OGWWWWWWWGOO",
                    "OGGGGGWWGGGO",
                    "OGGGGWWGGGGO",
                    "OGGGGGGGGGGO",
                    ".OGGGGGGGGO.",
                    "..OOOOOOOO..",
                ],
                common_palette,
            ),
            // 4: BLUE — Glacial Wave
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".OBBBBBBBBO.",
                    "OBBB.WW.BBBO",
                    "OBBWWIIWWBBO",
                    "OBWIIIIIIWBO",
                    "OBBWWIIWWBBO",
                    "OBBB.WW.BBBO",
                    "OBBBBBBBBBBO",
                    ".OBBBBBBBBO.",
                    "..OOOOOOOO..",
                ],
                common_palette,
            ),
            // 5: INDIGO — Astral Orbit
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".OPPPPPPPPO.",
                    "OPPPWWWWPPPO",
                    "OPPWPPPPWPPO",
                    "OPWPPWWPPWPO",
                    "OPWPPWWPPWPO",
                    "OPPWPPPPWPPO",
                    "OPPPWWWWPPPO",
                    ".OPPPPPPPPO.",
                    "..OOOOOOOO..",
                ],
                common_palette,
            ),
            // 6: VIOLET — Void Siphon
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".OMMMMMMMMO.",
                    "OMMWWMMWWMMO",
                    "OMWWWWWWWWMO",
                    "OMWWWWWWWWMO",
                    "OMMWWWWWWWMO",
                    "OMMMWWWWMMMO",
                    "OMMMMWWMMMMO",
                    ".OMMMMMMMMO.",
                    "..OOOOOOOO..",
                ],
                common_palette,
            ),
            // 7: PRISMATIC WHITE — Prismatic Medkit
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".OWWWWWWWWO.",
                    "OWWWCCCCWWWO",
                    "OWWWCCCCWWWO",
                    "OWCCCCCCCCWO",
                    "OWCCCCCCCCWO",
                    "OWWWCCCCWWWO",
                    "OWWWCCCCWWWO",
                    ".OWWWWWWWWO.",
                    "..OOOOOOOO..",
                ],
                common_palette,
            ),
            // 8: BLOOD SCYTHES
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".OOTTTTTTOO.",
                    "OT.SSWWWRRTO",
                    "OTSSWWWRRRTO",
                    "OTSWWR..RRTO",
                    "OTSW....R.TO",
                    "OT.S.TT...TO",
                    "OT..TT..R.TO",
                    ".OOTTTTTTOO.",
                    "..OOOOOOOO..",
                ],
                common_palette,
            ),
            // 9: RAZOR SAW VOLLEY
            sprite_32bit_from_grid(
                &[
                    "..OO.OO.OO..",
                    ".OARSSSSRAO.",
                    "OASSWWWWSSAO",
                    "OSWWSRRSWWSO",
                    "OSWSROORSWSO",
                    "OSWWSRRSWWSO",
                    "OASSWWWWSSAO",
                    ".OARSSSSRAO.",
                    "..OO.OO.OO..",
                    "............",
                ],
                common_palette,
            ),
            // 10: HELLFIRE NAPALM
            sprite_32bit_from_grid(
                &[
                    "....OYYO....",
                    "...OYAAYO...",
                    "..OAAYYAAO..",
                    ".ORAYWWYARO.",
                    "ORAAYWWYAARO",
                    "ORRAYWWYARRO",
                    "ORRRYYYYRRRO",
                    ".ORRRRRRRRO.",
                    "..OOOOOOOO..",
                    "............",
                ],
                common_palette,
            ),
            // 11: INFERNO NOVA
            sprite_32bit_from_grid(
                &[
                    "....OYYO....",
                    ".OA.OYYO.AO.",
                    "..OAAYYAAO..",
                    "OYYAYWWYAYYO",
                    "OYYWWWWWWYYO",
                    "OYYAYWWYAYYO",
                    "..OAAYYAAO..",
                    ".OA.OYYO.AO.",
                    "....OYYO....",
                    "............",
                ],
                common_palette,
            ),
            // 12: SOLAR CROWN
            sprite_32bit_from_grid(
                &[
                    ".OY..YY..YO.",
                    ".OYYOYYOYYO.",
                    ".OYYYYYYYYO.",
                    ".OYWWYYWWYO.",
                    ".OYYYYYYYYO.",
                    ".OAAYYYYAAO.",
                    "..OYYYYYYO..",
                    ".OY..YY..YO.",
                    "..OOOOOOOO..",
                    "............",
                ],
                common_palette,
            ),
            // 13: DAWNBREAKER
            sprite_32bit_from_grid(
                &[
                    "....OWWO....",
                    "..OYWWWWYO..",
                    ".OWWWYYWWWO.",
                    "OWWWYYYYWWWO",
                    "OWWYYWWYYWWO",
                    "OWWWYYYYWWWO",
                    ".OWWWYYWWWO.",
                    "..OYWWWWYO..",
                    "....OWWO....",
                    "............",
                ],
                common_palette,
            ),
            // 14: SEEKER MICRO-MISSILES
            sprite_32bit_from_grid(
                &[
                    ".....OO.....",
                    "....OCCO....",
                    "...OCWWCO...",
                    "...OCWWCO...",
                    "..OBCWWCBO..",
                    "..OBCCCCBO..",
                    ".OBBCCCCBBO.",
                    "..O.OAAO.O..",
                    "....OYYO....",
                    ".....OO.....",
                ],
                common_palette,
            ),
            // 15: SMART-LOCK OPTICS
            sprite_32bit_from_grid(
                &[
                    "....OGGO....",
                    "..OGGLLGGO..",
                    ".OG..LL..GO.",
                    ".G.O.LL.O.G.",
                    "OGLLLRRLLLGO",
                    "OGLLLRRLLLGO",
                    ".G.O.LL.O.G.",
                    ".OG..LL..GO.",
                    "..OGGLLGGO..",
                    "....OGGO....",
                ],
                common_palette,
            ),
            // 16: HUNTER-SEEKER DRONES
            sprite_32bit_from_grid(
                &[
                    ".OCC....CCO.",
                    "OCWCO..OCWCO",
                    ".OCCOOOOCCO.",
                    "...OTSSSTO..",
                    "..OTSCWCSTO.",
                    "..OTSCWCSTO.",
                    "...OTSSSTO..",
                    ".OCCOOOOCCO.",
                    "OCWCO..OCWCO",
                    ".OCC....CCO.",
                ],
                common_palette,
            ),
            // 17: PHANTOM STRIDE
            sprite_32bit_from_grid(
                &[
                    ".OO..OCCCCO.",
                    "OCCO.OCWWCO.",
                    "..OO.OCBCCO.",
                    "OCCO.OCBCCO.",
                    ".OO..OCBCCO.",
                    "....OCBBCCCO",
                    "...OCBBBBCCO",
                    "..OCWWWWWWCO",
                    "..OOOOOOOOOO",
                    "............",
                ],
                common_palette,
            ),
            // 18: PHASE BLINK DASH
            sprite_32bit_from_grid(
                &[
                    ".OP..OP..OO.",
                    ".OPP.OP.OPPO",
                    "..OP.OPOPWWP",
                    ".OPPOPOPWWPO",
                    "OPPPPPWWWWPO",
                    "OPPPPPWWWWPO",
                    ".OPPOPOPWWPO",
                    "..OP.OPOPWWP",
                    ".OPP.OP.OPPO",
                    ".OP..OP..OO.",
                ],
                common_palette,
            ),
            // 19: SLIPSTREAM AFTERBURNER
            sprite_32bit_from_grid(
                &[
                    "....OOOO....",
                    "...OSSSSO...",
                    "..OSTWWTSO..",
                    "..OSTTTTSO..",
                    ".OAAYYYYAAO.",
                    ".ORAYWWYARO.",
                    "..ORAYYARO..",
                    "...ORRRRO...",
                    "....ORRO....",
                    ".....OO.....",
                ],
                common_palette,
            ),
            // 20: HOLLOW-POINT ROUNDS
            sprite_32bit_from_grid(
                &[
                    "....OOOO....",
                    "...ORWWRO...",
                    "...ORRRRO...",
                    "..OARRRRRO..",
                    "..OAYWWYAO..",
                    "..OAYYYYAO..",
                    "..OAYYYYAO..",
                    "..OAAAAYAO..",
                    "..OSSSSSSO..",
                    "..OOOOOOOO..",
                ],
                common_palette,
            ),
            // 21: ROTARY GATLING BARREL
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".OTSSSSSSTO.",
                    "OTSOOYOOSSTO",
                    "OTOYWWWYOSTO",
                    "OTSOWWWWOSTO",
                    "OTOYWWWYOSTO",
                    "OTSOOYOOSSTO",
                    ".OTSSSSSSTO.",
                    "..OOOOOOOO..",
                    "............",
                ],
                common_palette,
            ),
            // 22: TRENCH BUCKSHOT CHOKE
            sprite_32bit_from_grid(
                &[
                    ".OOOO..OOOO.",
                    "ORWWROORWWRO",
                    "ORRRROORRRRO",
                    "ORRRROORRRRO",
                    "ORRRROORRRRO",
                    "OYYYYOOYYYYO",
                    "OAAAAOOAAAAO",
                    "OAAAAOOAAAAO",
                    ".OOOO..OOOO.",
                    "............",
                ],
                common_palette,
            ),
            // 23: HYPER-VELOCITY RAIL SLUG
            sprite_32bit_from_grid(
                &[
                    "....OOOO....",
                    "...OTIIIO...",
                    "..OTCIWCTO..",
                    ".OTCIWWICTO.",
                    "OTCIWWWWICTO",
                    "OTCIWWWWICTO",
                    ".OTCIWWICTO.",
                    "..OTCIWCTO..",
                    "...OTIIIO...",
                    "....OOOO....",
                ],
                common_palette,
            ),
            // 24: VITALITY HEART (HEALTH) — Glowing emerald-crimson vitality heart with white cross!
            sprite_32bit_from_grid(
                &[
                    ".OOOO..OOOO.",
                    "OGLLGOOGLLGO",
                    "OGWWGGGGGGGO",
                    "OGWGGWWGGGGO",
                    "OGGGWWWWGGGO",
                    ".OGGGWWGGGO.",
                    "..OGGGGGGO..",
                    "...OGGGGO...",
                    "....OGGO....",
                    ".....OO.....",
                ],
                common_palette,
            ),
            // 25: AEGIS BASTION (SHIELD) — Radiant cyan-blue riveted energy shield!
            sprite_32bit_from_grid(
                &[
                    "..OOOOOOOO..",
                    ".OCCCCCCCCO.",
                    "OCCWWCCWWCCO",
                    "OCCWCCCCWCCO",
                    "OCBCCCCCCBCO",
                    "OCBBWWWWBBCO",
                    ".OCBBCCBBCO.",
                    "..OCBBBBCO..",
                    "...OCBBCO...",
                    "....OOOO....",
                ],
                common_palette,
            ),
            // 26: IRON CARAPACE (ARMOR) — Gilded amber & steel fortified breastplate!
            sprite_32bit_from_grid(
                &[
                    ".OOOOOOOOOO.",
                    "OAAWWSSWWAAO",
                    "OAASSSSSSAAO",
                    "OASTTYYTTSAO",
                    "OASTYWWYTSAO",
                    "OASTTYYTTSAO",
                    ".OASTTTTSAO.",
                    "..OAAYYAAO..",
                    "...OAAAAO...",
                    "....OOOO....",
                ],
                common_palette,
            ),
        ];

        Self {
            icon: build_icon_texture(),
            floor_tiles,
            obs_pillar,
            obs_wall,
            obs_torch_column,
            obs_sarcophagus,
            ranger: build_player_sprite(ClassId::Ranger),
            breacher: build_player_sprite(ClassId::Breacher),
            pyro: build_player_sprite(ClassId::Pyro),
            arcanist: build_player_sprite(ClassId::Arcanist),
            shambler: build_enemy_sprite(EnemyKind::Shambler),
            spitter: build_enemy_sprite(EnemyKind::Spitter),
            bloater: build_enemy_sprite(EnemyKind::Bloater),
            screamer: build_enemy_sprite(EnemyKind::Screamer),
            turret: build_enemy_sprite(EnemyKind::NecroTurret),
            boss: build_enemy_sprite(EnemyKind::BossMarrowKing),
            boss_pyre: build_enemy_sprite(EnemyKind::BossPyreJuggernaut),
            boss_archon: build_enemy_sprite(EnemyKind::BossPlagueArchon),
            powerups,
        }
    }

    #[must_use]
    pub fn floor_tile(&self, biome: BiomeKind, tx: i32, ty: i32) -> &Texture2D {
        let b_idx = match biome {
            BiomeKind::OvergrownGraveyard => 0,
            BiomeKind::FloodedCatacombs => 1,
            BiomeKind::AshenBog => 2,
            BiomeKind::CrystalOssuary => 3,
        };
        let v_idx = (hash2d(tx, ty, 733) as usize) % 4;
        &self.floor_tiles[b_idx][v_idx]
    }

    #[must_use]
    pub fn obstacle_sprite(&self, kind: ObstacleKind, variant: u8) -> &Texture2D {
        let idx = usize::from(variant) % 2;
        match kind {
            ObstacleKind::StonePillar => &self.obs_pillar[idx],
            ObstacleKind::MossyWall => &self.obs_wall[idx],
            ObstacleKind::TorchColumn => &self.obs_torch_column[idx],
            ObstacleKind::Sarcophagus => &self.obs_sarcophagus[idx],
        }
    }

    #[must_use]
    pub fn class_sprite(&self, class: ClassId) -> &Texture2D {
        match class {
            ClassId::Ranger => &self.ranger.0,
            ClassId::Breacher => &self.breacher.0,
            ClassId::Pyro => &self.pyro.0,
            ClassId::Arcanist => &self.arcanist.0,
        }
    }

    #[must_use]
    pub fn class_mask(&self, class: ClassId) -> &Texture2D {
        match class {
            ClassId::Ranger => &self.ranger.1,
            ClassId::Breacher => &self.breacher.1,
            ClassId::Pyro => &self.pyro.1,
            ClassId::Arcanist => &self.arcanist.1,
        }
    }

    #[must_use]
    pub fn enemy_sprite(&self, kind: EnemyKind) -> &Texture2D {
        match kind {
            EnemyKind::Shambler => &self.shambler.0,
            EnemyKind::Spitter => &self.spitter.0,
            EnemyKind::Bloater => &self.bloater.0,
            EnemyKind::Screamer => &self.screamer.0,
            EnemyKind::NecroTurret => &self.turret.0,
            EnemyKind::BossMarrowKing => &self.boss.0,
            EnemyKind::BossPyreJuggernaut => &self.boss_pyre.0,
            EnemyKind::BossPlagueArchon => &self.boss_archon.0,
        }
    }

    #[must_use]
    pub fn enemy_mask(&self, kind: EnemyKind) -> &Texture2D {
        match kind {
            EnemyKind::Shambler => &self.shambler.1,
            EnemyKind::Spitter => &self.spitter.1,
            EnemyKind::Bloater => &self.bloater.1,
            EnemyKind::Screamer => &self.screamer.1,
            EnemyKind::NecroTurret => &self.turret.1,
            EnemyKind::BossMarrowKing => &self.boss.1,
            EnemyKind::BossPyreJuggernaut => &self.boss_pyre.1,
            EnemyKind::BossPlagueArchon => &self.boss_archon.1,
        }
    }

    #[must_use]
    pub fn powerup_sprite(&self, kind: PowerupKind) -> &Texture2D {
        &self.powerups[kind.index()]
    }
}
