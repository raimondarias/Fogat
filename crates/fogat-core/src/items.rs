//! What each item looks like and is called, taken from the game itself. None
//! of it comes with Fogat: it is downloaded from Mojang the first time, for
//! the version of the server, and stays in the PC.

use crate::downloads::{download_file, http_client_with_timeout};
use crate::mcjars::ProgressCallback;
use crate::picture::{draw, rotate, square_uv, Face, Picture, Point, Side, Unfolded, View};
use crate::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const VERSIONS: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const LOOKS: &str = "looks.zip";
const ROOT: &str = "assets/minecraft/";
/// The only things kept of the game's file.
const KEPT: &[&str] = &[
    "items/",
    "models/item/",
    "models/block/",
    "textures/item/",
    "textures/block/",
    "textures/items/",
    "textures/blocks/",
    "textures/entity/chest/",
    "textures/entity/shulker/",
    "textures/entity/bed/",
    "textures/entity/conduit/",
    "textures/entity/banner_base.png",
    "textures/entity/banner/banner_base.png",
    "textures/entity/shield_base_nopattern.png",
    "textures/entity/shield/shield_base_nopattern.png",
    "textures/entity/skeleton/skeleton.png",
    "textures/entity/skeleton/wither_skeleton.png",
    "textures/entity/zombie/zombie.png",
    "textures/entity/creeper/creeper.png",
    "textures/entity/piglin/piglin.png",
    "textures/entity/player/wide/steve.png",
    "lang/en_us.json",
];
/// Side of an icon, and of each pixel of the game in it.
const ICON: usize = 96;
const PIXEL: f32 = ICON as f32 / 16.0;
/// Texts of the game that Fogat shows.
const TEXTS: &[&str] = &["item.", "block.", "enchantment.", "effect."];
/// Neither a model nor what it is based on nests deeper than this.
const MAX_STEPS: usize = 24;

fn game_language(language: &str) -> Option<&'static str> {
    match language {
        "es" => Some("es_es"),
        "pt" => Some("pt_br"),
        "fr" => Some("fr_fr"),
        "de" => Some("de_de"),
        "it" => Some("it_it"),
        _ => None,
    }
}

/// Without `minecraft:`; nothing for the items of a mod.
fn own_name(id: &str) -> Option<&str> {
    let name = id.strip_prefix("minecraft:").unwrap_or(id);
    let valid = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_/.-".contains(&b))
        && !name.contains("..");
    valid.then_some(name)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemName {
    pub id: String,
    pub name: String,
}

/// The version whose files were downloaded last.
pub fn last_used(cache: &Path) -> Option<String> {
    std::fs::read_dir(cache)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let at = entry.path().join(LOOKS).metadata().ok()?.modified().ok()?;
            Some((at, entry.file_name().into_string().ok()?))
        })
        .max()
        .map(|(_, version)| version)
}

/// What Java calls the items that Bedrock calls differently.
const BEDROCK_NAMES: &[(&str, &str)] = &[
    ("bed", "red_bed"),
    ("boat", "oak_boat"),
    ("brick_block", "bricks"),
    ("banner", "white_banner"),
    ("chain", "iron_chain"),
    ("concretepowder", "white_concrete_powder"),
    ("darkoak_sign", "dark_oak_sign"),
    ("deadbush", "dead_bush"),
    ("end_brick_stairs", "end_stone_brick_stairs"),
    ("end_bricks", "end_stone_bricks"),
    ("fence_gate", "oak_fence_gate"),
    ("golden_rail", "powered_rail"),
    ("grass_path", "dirt_path"),
    ("hardened_clay", "terracotta"),
    ("frame", "item_frame"),
    ("glow_frame", "glow_item_frame"),
    ("lit_pumpkin", "jack_o_lantern"),
    ("magma", "magma_block"),
    ("melon_block", "melon"),
    ("mob_spawner", "spawner"),
    ("nether_brick", "nether_bricks"),
    ("netherbrick", "nether_brick"),
    ("noteblock", "note_block"),
    ("quartz_ore", "nether_quartz_ore"),
    ("red_nether_brick", "red_nether_bricks"),
    ("silver_glazed_terracotta", "light_gray_glazed_terracotta"),
    ("slime", "slime_block"),
    ("snow", "snow_block"),
    ("snow_layer", "snow"),
    ("stone_stairs", "cobblestone_stairs"),
    ("normal_stone_stairs", "stone_stairs"),
    ("stonecutter_block", "stonecutter"),
    ("trip_wire", "string"),
    ("trapdoor", "oak_trapdoor"),
    ("undyed_shulker_box", "shulker_box"),
    ("unlit_redstone_torch", "redstone_torch"),
    ("waterlily", "lily_pad"),
    ("web", "cobweb"),
    ("wooden_button", "oak_button"),
    ("wooden_door", "oak_door"),
    ("wooden_pressure_plate", "oak_pressure_plate"),
    ("appleenchanted", "enchanted_golden_apple"),
    ("fireworks", "firework_rocket"),
    ("horsearmorleather", "leather_horse_armor"),
    ("muttonraw", "mutton"),
    ("muttoncooked", "cooked_mutton"),
    ("turtle_shell_piece", "turtle_scute"),
    ("zombie_pigman_spawn_egg", "zombified_piglin_spawn_egg"),
    ("evocation_illager_spawn_egg", "evoker_spawn_egg"),
];

pub fn from_bedrock(id: &str) -> String {
    let name = id.strip_prefix("minecraft:").unwrap_or(id);
    BEDROCK_NAMES
        .iter()
        .find(|(theirs, _)| *theirs == name)
        .map_or_else(|| id.to_string(), |(_, java)| format!("minecraft:{java}"))
}

pub struct Items {
    looks: zip::ZipArchive<File>,
    texts: HashMap<String, String>,
}

impl Items {
    /// Uses what is already in `cache`, or downloads it.
    pub fn open(
        cache: &Path,
        version: &str,
        language: &str,
        progress: ProgressCallback<'_>,
    ) -> Result<Self, CoreError> {
        // Two at once would write the same files.
        static DOWNLOADING: Mutex<()> = Mutex::new(());
        let _one = DOWNLOADING
            .lock()
            .map_err(|_| CoreError::message("Data is locked; try again.".to_string()))?;
        let valid = !version.is_empty()
            && !version.contains("..")
            && version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._- ".contains(&b));
        if !valid {
            return Err(unknown_version(version));
        }
        let dir = cache.join(version);
        let looks = dir.join(LOOKS);
        let words = game_language(language).map(|code| (code, dir.join(format!("{code}.json"))));
        let words_missing = words.as_ref().is_some_and(|(_, path)| !path.is_file());
        if !looks.is_file() || words_missing {
            let game = GameFiles::find(version, &dir)?;
            if !looks.is_file() {
                game.save_looks(&looks, progress)?;
            }
            if let Some((code, path)) = words.as_ref().filter(|_| words_missing) {
                game.save_texts(code, path)?;
            }
        }
        let file = File::open(&looks).map_err(unreadable)?;
        let mut items = Self {
            looks: zip::ZipArchive::new(file).map_err(unreadable)?,
            texts: HashMap::new(),
        };
        let english = items.file("lang/en_us.json").unwrap_or_default();
        items.texts = chosen_texts(&english);
        if let Some((_, path)) = words {
            let translated = std::fs::read(path).map_err(unreadable)?;
            items.texts.extend(chosen_texts(&translated));
        }
        Ok(items)
    }

    /// Every item there is in this version, by name.
    pub fn all(&self) -> Vec<ItemName> {
        let new_folder = format!("{ROOT}items/");
        let old_folder = format!("{ROOT}models/item/");
        let has_new = self
            .looks
            .file_names()
            .flatten()
            .any(|n| n.starts_with(&new_folder));
        let folder = if has_new { new_folder } else { old_folder };
        let mut all: Vec<ItemName> = self
            .looks
            .file_names()
            .flatten()
            .filter_map(|path| {
                let name = path.strip_prefix(&folder)?.strip_suffix(".json")?;
                (name != "air").then(|| name.to_string())
            })
            .filter_map(|name| {
                Some(ItemName {
                    id: format!("minecraft:{name}"),
                    name: self.name(&name)?,
                })
            })
            .collect();
        all.sort_by_key(|item| item.name.to_lowercase());
        all
    }

    pub fn name(&self, id: &str) -> Option<String> {
        let name = own_name(id)?;
        ["item", "block"]
            .iter()
            .find_map(|kind| self.texts.get(&format!("{kind}.minecraft.{name}")))
            .cloned()
    }

    pub fn enchantment(&self, id: &str) -> Option<String> {
        let name = own_name(id)?;
        self.texts
            .get(&format!("enchantment.minecraft.{name}"))
            .cloned()
    }

    /// Its icon as PNG; nothing if this version does not say how it looks.
    pub fn icon(&mut self, id: &str) -> Option<Vec<u8>> {
        let name = own_name(id)?;
        let parts = match self.json(&format!("items/{name}.json")) {
            Some(described) => {
                let mut parts = Vec::new();
                gather(described.get("model")?, [0.0; 3], &mut parts, 0);
                parts
            }
            None => vec![Part {
                model: format!("item/{name}"),
                tints: old_tints(name),
                ..Part::default()
            }],
        };
        let picture = self
            .flat(&parts)
            .or_else(|| self.solid(&parts))
            .or_else(|| self.creature(name, &parts))?;
        picture.png().ok()
    }

    fn file(&mut self, path: &str) -> Option<Vec<u8>> {
        let mut entry = self.looks.by_name(&format!("{ROOT}{path}")).ok()?;
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }

    fn json(&mut self, path: &str) -> Option<Value> {
        serde_json::from_slice(&self.file(path)?).ok()
    }

    fn texture(&mut self, name: &str) -> Option<Picture> {
        let bytes = self.file(&format!("textures/{}.png", own_name(name)?))?;
        Picture::read(&bytes).map(Picture::first_frame)
    }

    /// A model with everything it takes from those it is based on.
    fn model(&mut self, name: &str) -> Model {
        let mut model = Model::default();
        let mut next = Some(name.to_string());
        for _ in 0..MAX_STEPS {
            let Some(json) = next
                .as_deref()
                .and_then(own_name)
                .and_then(|name| self.json(&format!("models/{name}.json")))
            else {
                break;
            };
            for (key, value) in json
                .get("textures")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                let value = value.get("sprite").unwrap_or(value);
                if let Some(value) = value.as_str() {
                    let texture = model.textures.entry(key.clone());
                    texture.or_insert_with(|| value.to_string());
                }
            }
            if model.elements.is_none() {
                model.elements = json.get("elements").and_then(Value::as_array).cloned();
            }
            if model.gui.is_none() {
                model.gui = json.pointer("/display/gui").cloned();
            }
            if model.lit_from_front.is_none() {
                model.lit_from_front = json.get("gui_light").map(|light| light == "front");
            }
            next = json
                .get("parent")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        model
    }

    /// One picture on top of another.
    fn flat(&mut self, parts: &[Part]) -> Option<Picture> {
        let mut icon: Option<Picture> = None;
        for part in parts {
            let model = self.model(&part.model);
            if model.elements.is_some() {
                return None;
            }
            for layer in 0.. {
                let Some(texture) = model.texture(&format!("layer{layer}")) else {
                    break;
                };
                let mut picture = self.texture(&texture)?;
                if let Some(tint) = part.tints.get(layer).copied().flatten() {
                    picture = picture.tinted(tint);
                }
                match &mut icon {
                    Some(icon) => icon.cover(&picture),
                    None => icon = Some(picture),
                }
            }
        }
        icon
    }

    fn solid(&mut self, parts: &[Part]) -> Option<Picture> {
        let mut pictures = Vec::new();
        let mut known: HashMap<(String, Option<[u8; 3]>), usize> = HashMap::new();
        let mut sides = Vec::new();
        let mut gui = None;
        for part in parts {
            let model = self.model(&part.model);
            let shaded = !model.lit_from_front.unwrap_or(false);
            for element in model.elements.iter().flatten() {
                let (from, to) = (point(element.get("from"))?, point(element.get("to"))?);
                for (name, face) in element.get("faces")?.as_object()? {
                    let (Some(kind), Some(texture)) = (
                        face_called(name),
                        face.get("texture")
                            .and_then(Value::as_str)
                            .and_then(|name| model.texture(name)),
                    ) else {
                        continue;
                    };
                    let tint = face
                        .get("tintindex")
                        .and_then(Value::as_u64)
                        .and_then(|index| part.tints.get(index as usize).copied().flatten());
                    let key = (texture, tint);
                    let picture = match known.get(&key) {
                        Some(index) => *index,
                        None => {
                            let Some(mut picture) = self.texture(&key.0) else {
                                continue;
                            };
                            if let Some(tint) = tint {
                                picture = picture.tinted(tint);
                            }
                            pictures.push(picture);
                            known.insert(key, pictures.len() - 1);
                            pictures.len() - 1
                        }
                    };
                    let corners = kind.corners(from, to).map(|corner| {
                        let corner = turned(corner, element.get("rotation"));
                        [0, 1, 2].map(|i| corner[i] + part.moved[i] * 16.0)
                    });
                    sides.push(Side {
                        corners,
                        uv: face_uv(kind, face, from, to),
                        picture,
                        shaded,
                    });
                }
            }
            gui = gui.or(model.gui);
        }
        (!sides.is_empty()).then(|| draw(&sides, &pictures, &view(gui.as_ref())))
    }

    /// What the game draws as it does with creatures: its shape is not in its
    /// files, only its texture.
    fn creature(&mut self, name: &str, parts: &[Part]) -> Option<Picture> {
        let gui = parts
            .first()
            .and_then(|part| self.model(&part.model).gui)
            .or_else(|| self.model(&format!("item/{name}")).gui);
        let unfolded = |from, size, uv, texture| Unfolded {
            from,
            size,
            uv,
            texture,
            grow: 0.0,
            flipped: false,
            picture: 0,
        };
        let square = [64.0, 64.0];
        let colour = |suffix: &str| name.strip_suffix(suffix).map(|c| c.trim_end_matches('_'));
        let entity = |path: &str| format!("entity/{path}");

        if name.ends_with("chest") {
            let plain = name.strip_prefix("waxed_").unwrap_or(name);
            let texture = match plain {
                "chest" => "normal".to_string(),
                "trapped_chest" => "trapped".to_string(),
                "ender_chest" => "ender".to_string(),
                "copper_chest" => "copper".to_string(),
                _ => format!("copper_{}", plain.strip_suffix("_copper_chest")?),
            };
            let picture = self.texture(&entity(&format!("chest/{texture}")))?;
            let boxes = [
                unfolded([1.0, 0.0, 1.0], [14.0, 10.0, 14.0], [0.0, 19.0], square),
                unfolded([1.0, 9.0, 1.0], [14.0, 5.0, 14.0], [0.0, 0.0], square),
                unfolded([7.0, 7.0, 15.0], [2.0, 4.0, 1.0], [0.0, 0.0], square),
            ];
            let sides: Vec<Side> = boxes
                .into_iter()
                .flat_map(|b| Unfolded { flipped: true, ..b }.sides())
                .collect();
            return Some(draw(&sides, &[picture], &view(gui.as_ref())));
        }
        if let Some(colour) = colour("shulker_box") {
            let file = if colour.is_empty() {
                "shulker/shulker".to_string()
            } else {
                format!("shulker/shulker_{colour}")
            };
            let picture = self.texture(&entity(&file))?;
            let boxes = [
                unfolded([0.0; 3], [16.0, 8.0, 16.0], [0.0, 28.0], square),
                unfolded([0.0, 4.0, 0.0], [16.0, 12.0, 16.0], [0.0, 0.0], square),
            ];
            let sides: Vec<Side> = boxes.iter().flat_map(Unfolded::sides).collect();
            return Some(draw(&sides, &[picture], &view(gui.as_ref())));
        }
        if name.ends_with("_head") || name.ends_with("_skull") {
            let (file, short) = match name {
                "skeleton_skull" => ("skeleton/skeleton", true),
                "wither_skeleton_skull" => ("skeleton/wither_skeleton", true),
                "creeper_head" => ("creeper/creeper", true),
                "zombie_head" => ("zombie/zombie", false),
                "piglin_head" => ("piglin/piglin", false),
                "player_head" => ("player/wide/steve", false),
                _ => return None,
            };
            let texture = if short { [64.0, 32.0] } else { square };
            let wide = if name == "piglin_head" { 10.0 } else { 8.0 };
            let from = [8.0 - wide / 2.0, 0.0, 4.0];
            let picture = self.texture(&entity(file))?;
            let sides = unfolded(from, [wide, 8.0, 8.0], [0.0; 2], texture).sides();
            return Some(draw(&sides, &[picture], &view(gui.as_ref())));
        }
        if let Some(colour) = colour("_banner") {
            let picture = self
                .texture(&entity("banner_base"))
                .or_else(|| self.texture(&entity("banner/banner_base")))?;
            let flag = picture.clone().tinted(dye(colour)?);
            let boxes = [
                unfolded([7.0, 0.0, 7.0], [2.0, 42.0, 2.0], [44.0, 0.0], square),
                unfolded([-2.0, 42.0, 7.0], [20.0, 2.0, 2.0], [0.0, 42.0], square),
                Unfolded {
                    picture: 1,
                    ..unfolded([-2.0, 4.0, 9.0], [20.0, 40.0, 1.0], [0.0; 2], square)
                },
            ];
            let sides: Vec<Side> = boxes.iter().flat_map(Unfolded::sides).collect();
            let view = View {
                centre: [8.0, 22.0, 8.0],
                shift: [0.0; 2],
                scale: PIXEL * 0.33,
                ..view(gui.as_ref())
            };
            return Some(draw(&sides, &[picture, flag], &view));
        }
        if name == "shield" {
            let picture = self
                .texture(&entity("shield_base_nopattern"))
                .or_else(|| self.texture(&entity("shield/shield_base_nopattern")))?;
            let sides = unfolded([2.0, -3.0, 7.5], [12.0, 22.0, 1.0], [0.0; 2], square).sides();
            let view = View {
                turn: [15.0, 25.0, 0.0],
                centre: [8.0; 3],
                shift: [0.0; 2],
                scale: PIXEL * 0.65,
                ..view(None)
            };
            return Some(draw(&sides, &[picture], &view));
        }
        if let Some(colour) = colour("_bed") {
            let picture = self.texture(&entity(&format!("bed/{colour}")))?;
            return Some(draw(&bed(), &[picture], &view(gui.as_ref())));
        }
        if name == "conduit" {
            let picture = self.texture(&entity("conduit/base"))?;
            let sides = unfolded([5.0; 3], [6.0; 3], [0.0; 2], [32.0, 16.0]).sides();
            return Some(draw(&sides, &[picture], &view(gui.as_ref())));
        }
        None
    }
}

/// A bed before 26: two mattresses whose texture is unfolded standing up.
fn bed() -> Vec<Side> {
    let uv = |x: f32, y: f32, w: f32, h: f32| {
        square_uv(x / 64.0, y / 64.0, (x + w) / 64.0, (y + h) / 64.0)
    };
    // A quarter turn: what is on its side goes lying down.
    let lying = |mut uv: [[f32; 2]; 4], by: usize| {
        uv.rotate_right(by);
        uv
    };
    let mut sides = Vec::new();
    for (z, v) in [(-16.0, 0.0), (0.0, 22.0)] {
        let (from, to) = ([0.0, 3.0, z], [16.0, 9.0, z + 16.0]);
        for (face, uv) in [
            (Face::Up, uv(6.0, v + 6.0, 16.0, 16.0)),
            (Face::West, lying(uv(0.0, v + 6.0, 6.0, 16.0), 3)),
            (Face::East, lying(uv(22.0, v + 6.0, 6.0, 16.0), 1)),
            (Face::North, uv(6.0, v, 16.0, 6.0)),
            (Face::South, uv(22.0, v, 16.0, 6.0)),
        ] {
            sides.push(Side {
                corners: face.corners(from, to),
                uv,
                picture: 0,
                shaded: true,
            });
        }
    }
    sides
}

#[derive(Debug, Default)]
struct Model {
    textures: HashMap<String, String>,
    elements: Option<Vec<Value>>,
    gui: Option<Value>,
    lit_from_front: Option<bool>,
}

impl Model {
    /// A texture can be the name of another one.
    fn texture(&self, name: &str) -> Option<String> {
        let mut found = self.textures.get(name.trim_start_matches('#'))?;
        for _ in 0..MAX_STEPS {
            match found.strip_prefix('#') {
                Some(other) => found = self.textures.get(other)?,
                None => return Some(found.clone()),
            }
        }
        None
    }
}

/// One of the models an item is made of.
#[derive(Debug, Default)]
struct Part {
    model: String,
    tints: Vec<Option<[u8; 3]>>,
    /// In blocks.
    moved: Point,
}

/// Goes through what a file of `items/` says, choosing how it looks in an
/// inventory when nothing is being done with it.
fn gather(described: &Value, moved: Point, parts: &mut Vec<Part>, depth: usize) {
    if depth > MAX_STEPS {
        return;
    }
    let moved = match point(described.pointer("/transformation/translation")) {
        // Special ones say it for a shape that is not in the files.
        Some(more) if described.get("base").is_none() => [0, 1, 2].map(|i| moved[i] + more[i]),
        _ => moved,
    };
    let mut go = |next: &Value| gather(next, moved, parts, depth + 1);
    let kind = described.get("type").and_then(Value::as_str).unwrap_or("");
    match kind.trim_start_matches("minecraft:") {
        "composite" => described
            .get("models")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .for_each(go),
        "condition" => {
            if let Some(next) = described.get("on_false") {
                go(next);
            }
        }
        "select" => {
            let in_inventory = |case: &&Value| match case.get("when") {
                Some(Value::Array(when)) => when.iter().any(|w| w == "gui"),
                Some(when) => when == "gui",
                None => false,
            };
            let cases = described.get("cases").and_then(Value::as_array);
            let chosen = cases
                .and_then(|cases| cases.iter().find(in_inventory))
                .and_then(|case| case.get("model"))
                .or_else(|| described.get("fallback"));
            if let Some(next) = chosen {
                go(next);
            }
        }
        "range_dispatch" => {
            let first = described.pointer("/entries/0/model");
            if let Some(next) = described.get("fallback").or(first) {
                go(next);
            }
        }
        "model" | "special" => {
            let model = described.get("model").and_then(Value::as_str);
            let base = described.get("base").and_then(Value::as_str);
            if let Some(model) = model.or(base) {
                let tints = described.get("tints").and_then(Value::as_array);
                parts.push(Part {
                    model: model.to_string(),
                    tints: tints.into_iter().flatten().map(tint).collect(),
                    moved,
                });
            }
        }
        _ => {}
    }
}

fn tint(described: &Value) -> Option<[u8; 3]> {
    if described.get("type").and_then(Value::as_str) == Some("minecraft:grass") {
        return Some(rgb(GRASS));
    }
    let value = described
        .get("value")
        .or_else(|| described.get("default"))?;
    match value {
        Value::Array(parts) => {
            let part = |i: usize| Some((parts.get(i)?.as_f64()? * 255.0).round() as u8);
            Some([part(0)?, part(1)?, part(2)?])
        }
        // As the game keeps it: with a sign.
        other => Some(rgb(other.as_i64()? as u32)),
    }
}

const GRASS: u32 = 0x7C_BD6B;

fn rgb(number: u32) -> [u8; 3] {
    let [_, r, g, b] = number.to_be_bytes();
    [r, g, b]
}

/// Before 1.21.4 these colours were in the game's code, not in its files.
fn old_tints(name: &str) -> Vec<Option<[u8; 3]>> {
    let number = match name {
        "grass_block" | "grass" | "short_grass" | "fern" | "tall_grass" | "large_fern" => GRASS,
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves" | "vine" => 0x48B518,
        "spruce_leaves" => 0x619961,
        "birch_leaves" => 0x80A755,
        "mangrove_leaves" => 0x92C648,
        "lily_pad" => 0x71C35C,
        "potion" | "splash_potion" | "lingering_potion" | "tipped_arrow" => 0x385DC6,
        _ if name.starts_with("leather_") => 0xA06540,
        _ => return Vec::new(),
    };
    vec![Some(rgb(number))]
}

fn dye(colour: &str) -> Option<[u8; 3]> {
    Some(rgb(match colour {
        "white" => 0xF9FFFE,
        "orange" => 0xF9801D,
        "magenta" => 0xC74EBD,
        "light_blue" => 0x3AB3DA,
        "yellow" => 0xFED83D,
        "lime" => 0x80C71F,
        "pink" => 0xF38BAA,
        "gray" => 0x474F52,
        "light_gray" => 0x9D9D97,
        "cyan" => 0x169C9C,
        "purple" => 0x8932B8,
        "blue" => 0x3C44AA,
        "brown" => 0x835432,
        "green" => 0x5E7C16,
        "red" => 0xB02E26,
        "black" => 0x1D1D21,
        _ => return None,
    }))
}

fn face_called(name: &str) -> Option<Face> {
    Some(match name {
        "up" => Face::Up,
        "down" | "bottom" => Face::Down,
        "north" => Face::North,
        "south" => Face::South,
        "west" => Face::West,
        "east" => Face::East,
        _ => return None,
    })
}

fn point(value: Option<&Value>) -> Option<Point> {
    let list = value?.as_array()?;
    let part = |i: usize| list.get(i)?.as_f64().map(|n| n as f32);
    Some([part(0)?, part(1)?, part(2)?])
}

fn face_uv(kind: Face, face: &Value, from: Point, to: Point) -> [[f32; 2]; 4] {
    let ([x0, y0, z0], [x1, y1, z1]) = (from, to);
    let given = face.get("uv").and_then(Value::as_array).and_then(|uv| {
        let part = |i: usize| uv.get(i)?.as_f64().map(|n| n as f32);
        Some([part(0)?, part(1)?, part(2)?, part(3)?])
    });
    let [u0, v0, u1, v1] = given
        .unwrap_or(match kind {
            Face::Up => [x0, z0, x1, z1],
            Face::Down => [x0, 16.0 - z1, x1, 16.0 - z0],
            Face::North => [16.0 - x1, 16.0 - y1, 16.0 - x0, 16.0 - y0],
            Face::South => [x0, 16.0 - y1, x1, 16.0 - y0],
            Face::West => [z0, 16.0 - y1, z1, 16.0 - y0],
            Face::East => [16.0 - z1, 16.0 - y1, 16.0 - z0, 16.0 - y0],
        })
        .map(|n| n / 16.0);
    let mut uv = square_uv(u0, v0, u1, v1);
    let quarters = face.get("rotation").and_then(Value::as_u64).unwrap_or(0) / 90;
    uv.rotate_right((quarters % 4) as usize);
    uv
}

/// Some boxes are turned around a point.
fn turned(corner: Point, rotation: Option<&Value>) -> Point {
    let Some(rotation) = rotation else {
        return corner;
    };
    let origin = point(rotation.get("origin")).unwrap_or([8.0; 3]);
    let mut p = [0, 1, 2].map(|i| corner[i] - origin[i]);
    let degrees = |key: &str| rotation.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let turns = match rotation.get("axis").and_then(Value::as_str) {
        Some(axis) => vec![(
            ["x", "y", "z"].iter().position(|a| *a == axis),
            degrees("angle"),
        )],
        None => vec![
            (Some(0), degrees("x")),
            (Some(1), degrees("y")),
            (Some(2), degrees("z")),
        ],
    };
    let rescale = rotation.get("rescale").and_then(Value::as_bool) == Some(true);
    for (axis, angle) in turns {
        let Some(axis) = axis else { continue };
        p = rotate(p, axis, angle);
        if rescale && angle != 0.0 {
            let grow = 1.0 / angle.to_radians().cos().abs().max(0.5);
            for (i, part) in p.iter_mut().enumerate() {
                if i != axis {
                    *part *= grow;
                }
            }
        }
    }
    [0, 1, 2].map(|i| p[i] + origin[i])
}

fn view(gui: Option<&Value>) -> View {
    let read = |key: &str| point(gui.and_then(|gui| gui.get(key)));
    let scale = read("scale").map_or(1.0, |s| s[0]).clamp(0.05, 4.0);
    let moved = read("translation").unwrap_or_default();
    View {
        turn: read("rotation").unwrap_or_default(),
        centre: [8.0; 3],
        shift: [moved[0] / scale, moved[1] / scale],
        scale: PIXEL * scale,
        width: ICON,
        height: ICON,
    }
}

fn chosen_texts(json: &[u8]) -> HashMap<String, String> {
    let all: HashMap<String, Value> = serde_json::from_slice(json).unwrap_or_default();
    all.into_iter()
        .filter(|(key, _)| TEXTS.iter().any(|start| key.starts_with(start)))
        .filter_map(|(key, value)| Some((key, value.as_str()?.to_string())))
        .collect()
}

#[derive(Debug, Deserialize)]
struct Download {
    url: String,
    sha1: String,
    size: u64,
}

/// What Mojang publishes of a version.
struct GameFiles {
    client: Download,
    assets: Download,
    dir: PathBuf,
}

impl GameFiles {
    fn find(version: &str, dir: &Path) -> Result<Self, CoreError> {
        #[derive(Deserialize)]
        struct Manifest {
            versions: Vec<Listed>,
        }
        #[derive(Deserialize)]
        struct Listed {
            id: String,
            url: String,
            sha1: String,
        }
        #[derive(Deserialize)]
        struct Described {
            downloads: BTreeMap<String, Download>,
            #[serde(rename = "assetIndex")]
            assets: Download,
        }
        let manifest: Manifest = http_client_with_timeout(30)?
            .get(VERSIONS)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.json())
            .map_err(unreachable)?;
        let listed = manifest
            .versions
            .into_iter()
            .find(|v| v.id == version)
            .ok_or_else(|| unknown_version(version))?;
        let text = checked(&listed.url, &listed.sha1, 0, &dir.join("version.json"))?;
        let mut described: Described = serde_json::from_slice(&text).map_err(unreadable)?;
        let client = described
            .downloads
            .remove("client")
            .ok_or_else(|| unknown_version(version))?;
        Ok(Self {
            client,
            assets: described.assets,
            dir: dir.to_path_buf(),
        })
    }

    /// Downloads the game and keeps only its item pictures.
    fn save_looks(&self, to: &Path, progress: ProgressCallback<'_>) -> Result<(), CoreError> {
        let whole = self.dir.join("game.jar");
        let client = &self.client;
        download_file(
            &client.url,
            &whole,
            client.size,
            None,
            Some(&client.sha1),
            None,
            progress,
        )?;
        let kept = keep_looks(&whole, to);
        let _ = std::fs::remove_file(&whole);
        kept
    }

    fn save_texts(&self, language: &str, to: &Path) -> Result<(), CoreError> {
        #[derive(Deserialize)]
        struct Index {
            objects: HashMap<String, Object>,
        }
        #[derive(Deserialize)]
        struct Object {
            hash: String,
            size: u64,
        }
        let assets = &self.assets;
        let index = checked(
            &assets.url,
            &assets.sha1,
            assets.size,
            &self.dir.join("assets.json"),
        )?;
        let index: Index = serde_json::from_slice(&index).map_err(unreadable)?;
        let name = format!("minecraft/lang/{language}.json");
        let texts = match index.objects.get(&name) {
            Some(Object { hash, size }) if hash.len() == 40 && hash.is_ascii() => {
                let url = format!(
                    "https://resources.download.minecraft.net/{}/{hash}",
                    &hash[..2]
                );
                chosen_texts(&checked(&url, hash, *size, &to.with_extension("all"))?)
            }
            // This version does not have it: its names stay in English.
            _ => HashMap::new(),
        };
        let texts: Map<String, Value> = texts.into_iter().map(|(k, v)| (k, v.into())).collect();
        write_whole(to, Value::Object(texts).to_string().as_bytes())
    }
}

/// Downloads something small whose sum is known, without leaving it on disk.
fn checked(url: &str, sha1: &str, size: u64, temp: &Path) -> Result<Vec<u8>, CoreError> {
    download_file(url, temp, size, None, Some(sha1), None, &mut |_| {})?;
    let read = std::fs::read(temp).map_err(unreadable);
    let _ = std::fs::remove_file(temp);
    read
}

fn keep_looks(game: &Path, to: &Path) -> Result<(), CoreError> {
    let mut game =
        zip::ZipArchive::new(File::open(game).map_err(unreadable)?).map_err(unreadable)?;
    let temp = to.with_extension("part");
    let mut out = zip::ZipWriter::new(File::create(&temp).map_err(unwritable)?);
    for index in 0..game.len() {
        let entry = game.by_index_raw(index).map_err(unreadable)?;
        let keep = !entry.is_dir()
            && entry
                .name()
                .ok()
                .and_then(|name| Some(name.strip_prefix(ROOT)?.to_string()))
                .is_some_and(|name| KEPT.iter().any(|kept| name.starts_with(kept)));
        if keep {
            out.raw_copy_file(entry).map_err(unwritable)?;
        }
    }
    out.finish().map_err(unwritable)?;
    std::fs::rename(&temp, to).map_err(unwritable)
}

fn write_whole(to: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    let temp = to.with_extension("part");
    std::fs::write(&temp, bytes)
        .and_then(|()| std::fs::rename(&temp, to))
        .map_err(unwritable)
}

fn unknown_version(version: &str) -> CoreError {
    CoreError::message(format!(
        "Mojang does not publish the item pictures of version {version}."
    ))
}

fn unreachable(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not ask Mojang for the item pictures: {err}"))
}

fn unreadable(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not read the item pictures: {err}"))
}

fn unwritable(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not save the item pictures: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_item_looks_as_it_does_in_an_inventory() {
        let described = json!({
            "type": "minecraft:select",
            "property": "minecraft:display_context",
            "cases": [{ "when": ["gui", "ground"], "model": { "type": "minecraft:model", "model": "minecraft:item/trident" } }],
            "fallback": { "type": "minecraft:special", "base": "minecraft:item/trident_in_hand" }
        });
        let mut parts = Vec::new();
        gather(&described, [0.0; 3], &mut parts, 0);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].model, "minecraft:item/trident");
    }

    #[test]
    fn colours_with_a_sign_are_understood() {
        let constant = json!({ "type": "minecraft:constant", "value": -12012264 });
        assert_eq!(tint(&constant), Some([0x48, 0xB5, 0x18]));
    }

    #[test]
    fn only_names_of_the_game_become_a_path() {
        assert_eq!(own_name("minecraft:stone"), Some("stone"));
        for bad in ["create:gear", "../../x", "minecraft:", "Stone"] {
            assert_eq!(own_name(bad), None, "{bad}");
        }
    }
}
