//! Hand-crafted 8-bit pixel-art icon and nearest-neighbor sprite atlas generated in memory.

use macroquad::miniquad::conf::Icon;
use macroquad::prelude::{FilterMode, Image, Texture2D};

use crate::domain::types::{ClassId, EnemyKind, PowerupKind};

/// 16x16 8-bit neon zombie skull split by a cyan laser bolt (matches assets/splits.ico).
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

fn sprite_from_grid(grid: &[&str], palette: fn(char) -> [u8; 4]) -> Texture2D {
    let h = grid.len();
    let w = grid.first().map_or(1, |r| r.chars().count());
    let mut bytes = vec![0u8; w * h * 4];
    for (y, row) in grid.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let idx = (y * w + x) * 4;
            if idx + 4 <= bytes.len() {
                bytes[idx..idx + 4].copy_from_slice(&palette(ch));
            }
        }
    }
    let img = Image {
        bytes,
        width: w as u16,
        height: h as u16,
    };
    let tex = Texture2D::from_image(&img);
    tex.set_filter(FilterMode::Nearest);
    tex
}

fn common_palette(ch: char) -> [u8; 4] {
    match ch {
        'O' => [14, 15, 24, 255],
        'W' => [240, 248, 255, 255],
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
        'S' => [148, 162, 194, 255],
        'T' => [86, 96, 126, 255],
        'I' => [124, 224, 255, 255],
        'H' => [246, 238, 218, 255],
        _ => [0, 0, 0, 0],
    }
}

/// Collection of pre-baked crisp 8-bit textures loaded once on game startup.
pub struct SpriteAtlas {
    pub icon: Texture2D,
    pub ranger: Texture2D,
    pub breacher: Texture2D,
    pub pyro: Texture2D,
    pub arcanist: Texture2D,
    pub shambler: Texture2D,
    pub spitter: Texture2D,
    pub bloater: Texture2D,
    pub screamer: Texture2D,
    pub turret: Texture2D,
    pub boss: Texture2D,
    pub powerups: [Texture2D; 9],
}

impl SpriteAtlas {
    #[must_use]
    pub fn load() -> Self {
        let ranger = sprite_from_grid(
            &[
                "....OOOO....",
                "...OCCCCC...",
                "..OCWWWWCO..",
                "..OCOCOCOO..",
                "...OOOOOO...",
                "..OBBBBBBO..",
                ".OOBCCCBBOO.",
                ".OOBBBBBBOO.",
                "...OTTTTO...",
                "...OT..TO...",
                "..OOT..TOO..",
                "............",
            ],
            common_palette,
        );
        let breacher = sprite_from_grid(
            &[
                "...OOOOOO...",
                "..OAAAAAAO..",
                ".OAAWWWWAAO.",
                ".OAAOAAOAAO.",
                "..OOOOOOOO..",
                ".OSSSSSSSSO.",
                "OOSAAAASSSOO",
                "OOSSTTTSSSOO",
                "..OOTTTTOO..",
                "..OOT..TOO..",
                ".OOOT..TOOO.",
                "............",
            ],
            common_palette,
        );
        let pyro = sprite_from_grid(
            &[
                "....OYYO....",
                "...OYAAYO...",
                "..OARRRRAO..",
                "..OROYOROO..",
                "...OOOOOO...",
                "..ORRRRRRO..",
                ".OORAAARROO.",
                ".OORRRRRROO.",
                "...OTTTTO...",
                "...OT..TO...",
                "..OOT..TOO..",
                "............",
            ],
            common_palette,
        );
        let arcanist = sprite_from_grid(
            &[
                "....OPOO....",
                "...OPPPPO...",
                "..OPPPPPPO..",
                "..OPCWWCPO..",
                "...OOOOOO...",
                "..OPPPPPPO..",
                ".OOPCCCCPOO.",
                ".OOPPPPPPOO.",
                "..OPPPPPPO..",
                "...OP..PO...",
                "..OOP..POO..",
                "............",
            ],
            common_palette,
        );

        let shambler = sprite_from_grid(
            &[
                "...OOOOOO...",
                "..OGLLLLGO..",
                ".OGGRGGRGGO.",
                ".OGGDDDDGGO.",
                "..OOGGGGOO..",
                ".OODDDDDDOO.",
                "OOGODDDDOGOO",
                "OOG.DDDD.GOO",
                "...OTTTTO...",
                "...OT..TO...",
                "..OOT..TOO..",
                "............",
            ],
            common_palette,
        );
        let spitter = sprite_from_grid(
            &[
                "...OOOOOO...",
                "..OLLLLLLO..",
                ".OLLRLLRLLO.",
                ".OLLYYYYLLO.",
                "..OOGGGGOO..",
                ".OOLGGGGLLO.",
                "OOG.LGGLLGOO",
                "..O.DDDD.O..",
                "...OD..DO...",
                "..OOD..DOO..",
                "............",
                "............",
            ],
            common_palette,
        );
        let bloater = sprite_from_grid(
            &[
                "..OOOOOOOO..",
                ".OPPPPPPPPO.",
                "OPPRPPPPPRPO",
                "OPPMMPPMMPPO",
                "OPPPPPPPPPPO",
                "OPPMMMMMMPPO",
                "OPPPPPPPPPPO",
                "OPPDMMMMDPPO",
                ".OPDDDDDDPO.",
                "..OOD..DOO..",
                ".OOOD..DOOO.",
                "............",
            ],
            common_palette,
        );
        let screamer = sprite_from_grid(
            &[
                "...OOOOOO...",
                "..OMMMMMMO..",
                ".OMMWMMWMMO.",
                ".OMMOYYOMMO.",
                "..OMOOOOOO..",
                ".OOMPPPPPMOO",
                "OOM.PMMP.MOO",
                "..O.PPPP.O..",
                "...OM..MO...",
                "..OOM..MOO..",
                "............",
                "............",
            ],
            common_palette,
        );
        let turret = sprite_from_grid(
            &[
                "..OOAAAAOO..",
                ".OSSSSSSSSO.",
                "OSSAARRAAASO",
                "OSSARWWRASSO",
                "OSSAARRAAASO",
                "OSTTTTTTTTSO",
                "OSSSSSSSSSSO",
                "OSSAARRAAASO",
                ".OSSSSSSSSO.",
                "..OOAAAAOO..",
                "............",
                "............",
            ],
            common_palette,
        );
        let boss = sprite_from_grid(
            &[
                "..OY..OYYO..YO..",
                "..OYYOYYYYOYYO..",
                "..OOOOOOOOOOOO..",
                ".OHHHHHHHHHHHHO.",
                "OHHWWWWWWWWWWHO.",
                "OHHWRRWWWRRWWHO.",
                "OHHWRYWWWRYWWHO.",
                "OHHWWWWWWWWWWHO.",
                "OHHHWWOOOWWWWHHO",
                ".OHHWWWWWWWWHO..",
                ".OHHOHOHOHOHOHO.",
                "..OORRRRRRRROO..",
                ".OORRRYYYYRRROO.",
                ".OORRRRRRRRRROO.",
                "..OORRO..ORROO..",
                "................",
            ],
            common_palette,
        );

        let powerups = [
            // SplitShot
            sprite_from_grid(
                &[
                    ".OOOOOO.", "OCCCCCC0", "OCW..WCO", "OC.WW.CO", "OC.WW.CO", "OC.WW.CO",
                    "OCCCCCC0", ".OOOOOO.",
                ],
                common_palette,
            ),
            // Pierce
            sprite_from_grid(
                &[
                    ".OOOOOO.", "OYYYYYYO", "OY.W..YO", "OY..WWYO", "OYWWWWYO", "OY..WWYO",
                    "OYYYYYYO", ".OOOOOO.",
                ],
                common_palette,
            ),
            // ChainLightning
            sprite_from_grid(
                &[
                    ".OOOOOO.", "OBBBBBBO", "OB..WWBO", "OB.WW.BO", "OBWWWWBO", "OB..W.BO",
                    "OBBBBBBO", ".OOOOOO.",
                ],
                common_palette,
            ),
            // Ricochet
            sprite_from_grid(
                &[
                    ".OOOOOO.", "OLLLLLLO", "OL.WW.LO", "OLW..WLO", "OLW..WLO", "OL.WW.LO",
                    "OLLLLLLO", ".OOOOOO.",
                ],
                common_palette,
            ),
            // CryoRounds
            sprite_from_grid(
                &[
                    ".OOOOOO.", "OIIIIIIO", "OI.WW.IO", "OIWWWWIO", "OI.WW.IO", "OIW..WIO",
                    "OIIIIIIO", ".OOOOOO.",
                ],
                common_palette,
            ),
            // Overclock
            sprite_from_grid(
                &[
                    ".OOOOOO.", "OAAAAAAO", "OAW.W.AO", "OA.W.WAO", "OAW.W.AO", "OA.W.WAO",
                    "OAAAAAAO", ".OOOOOO.",
                ],
                common_palette,
            ),
            // OrbitalGuard
            sprite_from_grid(
                &[
                    ".OOOOOO.", "OPPPPPPO", "OP.WW.PO", "OPWPPWPO", "OPWPPWPO", "OP.WW.PO",
                    "OPPPPPPO", ".OOOOOO.",
                ],
                common_palette,
            ),
            // VampiricPulse
            sprite_from_grid(
                &[
                    ".OOOOOO.", "ORRRRRRO", "ORW..WRO", "ORWWWWRO", "ORWWWWRO", "OR.WW.RO",
                    "ORRRRRRO", ".OOOOOO.",
                ],
                common_palette,
            ),
            // Medkit
            sprite_from_grid(
                &[
                    ".OOOOOO.", "OGGGGGGO", "OG.WW.GO", "OGWWWWGO", "OGWWWWGO", "OG.WW.GO",
                    "OGGGGGGO", ".OOOOOO.",
                ],
                common_palette,
            ),
        ];

        Self {
            icon: build_icon_texture(),
            ranger,
            breacher,
            pyro,
            arcanist,
            shambler,
            spitter,
            bloater,
            screamer,
            turret,
            boss,
            powerups,
        }
    }

    #[must_use]
    pub fn class_sprite(&self, class: ClassId) -> &Texture2D {
        match class {
            ClassId::Ranger => &self.ranger,
            ClassId::Breacher => &self.breacher,
            ClassId::Pyro => &self.pyro,
            ClassId::Arcanist => &self.arcanist,
        }
    }

    #[must_use]
    pub fn enemy_sprite(&self, kind: EnemyKind) -> &Texture2D {
        match kind {
            EnemyKind::Shambler => &self.shambler,
            EnemyKind::Spitter => &self.spitter,
            EnemyKind::Bloater => &self.bloater,
            EnemyKind::Screamer => &self.screamer,
            EnemyKind::NecroTurret => &self.turret,
            EnemyKind::BossMarrowKing => &self.boss,
        }
    }

    #[must_use]
    pub fn powerup_sprite(&self, kind: PowerupKind) -> &Texture2D {
        &self.powerups[kind.index()]
    }
}
