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
    pub boss_pyre: Texture2D,
    pub boss_archon: Texture2D,
    pub powerups: [Texture2D; PowerupKind::COUNT],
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
        let boss_pyre = sprite_from_grid(
            &[
                ".OYY..OYYO..YYO.",
                "OYYAOOYAAYOOAYYO",
                ".OARROAAAAORRAO.",
                "..ORRRRRRRRRRO..",
                ".ORRAAYYYYAARRO.",
                ".ORRAWYRRWYAARRO",
                ".ORRRRRRRRRRRRO.",
                "OORRSSTTTTSRRROO",
                "OARRSTAAAASTRRAO",
                "OARRSTAWWASTRRAO",
                "OARRSTAAAASTRRAO",
                ".OORRRAAAARRROO.",
                ".OORRRRRRRRRROO.",
                "..OORRO..ORROO..",
                "..OYYO....OYYO..",
                "................",
            ],
            common_palette,
        );
        let boss_archon = sprite_from_grid(
            &[
                "...OOCWWWWCOO...",
                "..OCPPWWWWPPCO..",
                ".OPPPPPPPPPPPPO.",
                ".OPPMMMMMMMMPPO.",
                "OPPMWCCMMCCWMPPO",
                "OPPMWYYMMYYWMPPO",
                "OPPMMMMMMMMMMPPO",
                ".OPPPPOOOOPPPPO.",
                "OOPPPPCWWCPPPPOO",
                "OOPPPMWWWWMPPPOO",
                ".OPPPPCWWCPPPPO.",
                "..OPPPPPPPPPPO..",
                ".OPPMMPPPPMMPPO.",
                "..OPPM....MPPO..",
                "...OO......OO...",
                "................",
            ],
            common_palette,
        );

        let powerups = [
            // 0: RED — Crimson Fury
            sprite_from_grid(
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
            sprite_from_grid(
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
            sprite_from_grid(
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
            sprite_from_grid(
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
            sprite_from_grid(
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
            sprite_from_grid(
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
            sprite_from_grid(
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
            sprite_from_grid(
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
            // 8: BLOOD SCYTHES — Whirling Crimson Crescent Scythe dripping blood!
            sprite_from_grid(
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
            // 9: RAZOR SAW VOLLEY — Gleaming blood-stained toothed circular sawblade!
            sprite_from_grid(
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
            // 10: HELLFIRE NAPALM — Roaring multi-tone flame core!
            sprite_from_grid(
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
            // 11: INFERNO NOVA — Blazing radial starburst flame ring!
            sprite_from_grid(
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
            // 12: SOLAR CROWN (VERY RARE LIGHT RELIC) — Radiant golden sun crown!
            sprite_from_grid(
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
            // 13: DAWNBREAKER (MYTHIC RARE LIGHT RELIC) — Celestial white-gold dawn lantern!
            sprite_from_grid(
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
            // 14: SEEKER MICRO-MISSILES (TRACKING) — Cyan homing warhead & exhaust plume!
            sprite_from_grid(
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
            // 15: SMART-LOCK OPTICS (TRACKING) — Glowing emerald tactical reticle!
            sprite_from_grid(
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
            // 16: HUNTER-SEEKER DRONES (TRACKING) — Autonomous glowing scout quad-drone!
            sprite_from_grid(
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
            // 17: PHANTOM STRIDE (MOVEMENT) — Winged cyan speed boot with afterimage streaks!
            sprite_from_grid(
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
            // 18: PHASE BLINK DASH (MOVEMENT) — Violet warp bolt & phase afterimages!
            sprite_from_grid(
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
            // 19: SLIPSTREAM AFTERBURNER (MOVEMENT) — Blazing twin jet thruster!
            sprite_from_grid(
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
            // 20: HOLLOW-POINT ROUNDS (FIREARM) — Heavy brass & crimson magnum shell!
            sprite_from_grid(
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
            // 21: ROTARY GATLING BARREL (FIREARM) — Multi-barrel minigun cluster + muzzle glow!
            sprite_from_grid(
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
            // 22: TRENCH BUCKSHOT CHOKE (FIREARM) — Twin crimson shotgun shells!
            sprite_from_grid(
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
            // 23: HYPER-VELOCITY RAIL SLUG (FIREARM) — Glowing sapphire railgun capacitor beam!
            sprite_from_grid(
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
            boss_pyre,
            boss_archon,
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
            EnemyKind::BossPyreJuggernaut => &self.boss_pyre,
            EnemyKind::BossPlagueArchon => &self.boss_archon,
        }
    }

    #[must_use]
    pub fn powerup_sprite(&self, kind: PowerupKind) -> &Texture2D {
        &self.powerups[kind.index()]
    }
}
