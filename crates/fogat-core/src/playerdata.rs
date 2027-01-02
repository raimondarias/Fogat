//! What Minecraft saves of each player: how they are, what they carry and what
//! they have done. It is only read: changes are asked to the server.

use crate::nbt::Nbt;
use crate::{bds, bedrock_db, players, properties, CoreError};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Far above what the fullest inventory takes.
const LARGEST: u64 = 64 * 1024 * 1024;
/// A box can carry others inside; the game does not go deeper than this.
const MAX_BOXES: usize = 4;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Its place in the inventory, or inside the box that carries it.
    pub slot: i64,
    pub id: String,
    pub count: i64,
    /// The one given on an anvil.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub enchantments: Vec<Enchantment>,
    /// How much it has been used, and how much it lasts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damage: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_damage: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub contents: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Enchantment {
    pub id: String,
    pub level: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    pub head: Option<Item>,
    pub chest: Option<Item>,
    pub legs: Option<Item>,
    pub feet: Option<Item>,
    pub offhand: Option<Item>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deeds {
    pub played_minutes: i64,
    pub deaths: i64,
    pub player_kills: i64,
    pub mob_kills: i64,
    pub blocks_mined: i64,
    pub items_crafted: i64,
    pub metres: i64,
    pub jumps: i64,
    pub joined: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    /// When Minecraft saved it, in milliseconds since 1970.
    pub saved_at: Option<u64>,
    /// Paper writes it; others do not.
    pub first_seen: Option<i64>,
    pub health: f64,
    pub food: i64,
    pub level: i64,
    /// From 0 to 1, towards the next level.
    pub level_progress: f64,
    pub game_mode: Option<&'static str>,
    pub dimension: Option<String>,
    pub position: Option<[f64; 3]>,
    pub selected_slot: i64,
    /// Places 0 to 8 are the bar at the bottom; up to 35, the rest.
    pub inventory: Vec<Item>,
    pub equipment: Equipment,
    pub ender_chest: Vec<Item>,
    pub deeds: Option<Deeds>,
}

/// Nothing if they have never joined.
pub fn read(server_dir: &Path, uuid: &str) -> Result<Option<PlayerState>, CoreError> {
    // These keep them in their own way.
    if crate::chorus::is_here(server_dir) || crate::altay::is_here(server_dir) {
        return Ok(None);
    }
    if bds::is_bedrock(server_dir) {
        return read_bedrock(server_dir, uuid, None);
    }
    if !players::is_uuid(uuid) {
        return Err(CoreError::message(
            "That player ID is not valid.".to_string(),
        ));
    }
    let world = server_dir.join(properties::level_name(server_dir));
    let find = |folders: [&str; 2], end: &str| -> Option<PathBuf> {
        folders
            .iter()
            .map(|folder| world.join(folder).join(format!("{uuid}.{end}")))
            .find(|path| path.is_file())
    };
    // Newer Minecraft versions keep them inside `players`.
    let Some(path) = find(["players/data", "playerdata"], "dat") else {
        return Ok(None);
    };
    let unreadable =
        || CoreError::message("Could not read what Minecraft saved of this player.".to_string());
    let raw = std::fs::read(&path).map_err(|_| unreadable())?;
    let mut data = Vec::new();
    flate2::read::GzDecoder::new(raw.as_slice())
        .take(LARGEST)
        .read_to_end(&mut data)
        .map_err(|_| unreadable())?;
    let saved = Nbt::new(&data, false).to_json().ok_or_else(unreadable)?;
    let mut state = understand(&saved);
    state.saved_at = path
        .metadata()
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|time| u64::try_from(time.as_millis()).ok());
    state.deeds = find(["players/stats", "stats"], "json")
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|json| serde_json::from_slice(&json).ok())
        .map(|json| deeds(&json));
    Ok(Some(state))
}

/// The same for Bedrock, where `xuid` is their Xbox number. With the server
/// holding its saves, `held` is how much of each file of its worlds is good.
pub fn read_bedrock(
    server_dir: &Path,
    xuid: &str,
    held: Option<&BTreeMap<String, u64>>,
) -> Result<Option<PlayerState>, CoreError> {
    let valid = (1..=20).contains(&xuid.len()) && xuid.bytes().all(|b| b.is_ascii_digit());
    if !valid {
        return Err(CoreError::message(
            "That player ID is not valid.".to_string(),
        ));
    }
    let level = properties::level_name(server_dir);
    let db = server_dir.join("worlds").join(&level).join("db");
    // The world is made the first time the server starts.
    if !db.is_dir() {
        return Ok(None);
    }
    let sizes: Option<BTreeMap<String, u64>> = held.map(|held| {
        let start = format!("{level}/db/");
        held.iter()
            .filter_map(|(path, size)| Some((path.strip_prefix(&start)?.to_string(), *size)))
            .collect()
    });
    let find = |key: &str| bedrock_db::get(&db, key.as_bytes(), sizes.as_ref());
    let unreadable =
        || CoreError::message("Could not read what Minecraft saved of this player.".to_string());
    // Who somebody is leads to where what they carry is.
    let Some(who) = find(&format!("player_{}", bedrock_id(xuid)))? else {
        return Ok(None);
    };
    let who = Nbt::new(&who.value, true)
        .to_json()
        .ok_or_else(unreadable)?;
    let place = who
        .get("ServerId")
        .and_then(Value::as_str)
        .filter(|place| place.starts_with("player_"))
        .ok_or_else(unreadable)?;
    let Some(found) = find(place)? else {
        return Ok(None);
    };
    let saved = Nbt::new(&found.value, true)
        .to_json()
        .ok_or_else(unreadable)?;
    let mut state = understand_bedrock(&saved);
    if state.game_mode.is_none() {
        // They play the one of the server.
        let usual = properties::read_properties(server_dir)?
            .get("gamemode")
            .cloned();
        state.game_mode = GAME_MODES
            .into_iter()
            .find(|mode| usual.as_deref() == Some(*mode));
    }
    state.saved_at = if held.is_some() {
        Some(SystemTime::now())
    } else {
        found.written
    }
    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
    .and_then(|time| u64::try_from(time.as_millis()).ok());
    Ok(Some(state))
}

/// How a Bedrock world calls an Xbox account: an ID made from its number, the
/// way Java makes the ones that come from a name.
fn bedrock_id(xuid: &str) -> String {
    let mut id = md5::compute(format!("pocket-auth-1-xuid:{xuid}")).0;
    id[6] = id[6] & 0x0f | 0x30;
    id[8] = id[8] & 0x3f | 0x80;
    let hex: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
    [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ]
    .join("-")
}

const GAME_MODES: [&str; 4] = ["survival", "creative", "adventure", "spectator"];
/// From their feet, as the game shows it, to where Bedrock saves them.
const EYES: f64 = 1.62;
/// Bedrock numbers them; these are their names in Java.
const BEDROCK_ENCHANTMENTS: [&str; 42] = [
    "protection",
    "fire_protection",
    "feather_falling",
    "blast_protection",
    "projectile_protection",
    "thorns",
    "respiration",
    "depth_strider",
    "aqua_affinity",
    "sharpness",
    "smite",
    "bane_of_arthropods",
    "knockback",
    "fire_aspect",
    "looting",
    "efficiency",
    "silk_touch",
    "unbreaking",
    "fortune",
    "power",
    "punch",
    "flame",
    "infinity",
    "luck_of_the_sea",
    "lure",
    "frost_walker",
    "mending",
    "binding_curse",
    "vanishing_curse",
    "impaling",
    "riptide",
    "loyalty",
    "channeling",
    "multishot",
    "piercing",
    "quick_charge",
    "soul_speed",
    "swift_sneak",
    "wind_burst",
    "density",
    "breach",
    "lunge",
];

fn understand_bedrock(saved: &Value) -> PlayerState {
    let attribute = |name: &str| {
        let all = saved.get("Attributes")?.as_array()?;
        let one = all
            .iter()
            .find(|one| one.get("Name").and_then(Value::as_str) == Some(name))?;
        one.get("Current").or_else(|| one.get("Base"))?.as_f64()
    };
    let worn = |list: &str, at: usize| bedrock_item(saved.get(list)?.get(at)?, 0);
    let position = saved.get("Pos").and_then(Value::as_array).and_then(|p| {
        let part = |i: usize| p.get(i)?.as_f64();
        Some([part(0)?, part(1)? - EYES, part(2)?])
    });
    PlayerState {
        health: attribute("minecraft:health").unwrap_or_default(),
        food: attribute("minecraft:player.hunger")
            .unwrap_or_default()
            .round() as i64,
        level: whole(saved, "PlayerLevel"),
        level_progress: decimal(saved, "PlayerLevelProgress").clamp(0.0, 1.0),
        game_mode: match whole(saved, "PlayerGameMode") {
            6 => Some("spectator"),
            mode @ 0..=2 => Some(GAME_MODES[mode as usize]),
            _ => None,
        },
        dimension: ["overworld", "the_nether", "the_end"]
            .get(usize::try_from(whole(saved, "DimensionId")).unwrap_or(usize::MAX))
            .map(|name| format!("minecraft:{name}")),
        position,
        selected_slot: whole(saved, "SelectedInventorySlot"),
        inventory: bedrock_list(saved.get("Inventory"), 0)
            .into_iter()
            .filter(|item| (0..=35).contains(&item.slot))
            .collect(),
        equipment: Equipment {
            head: worn("Armor", 0),
            chest: worn("Armor", 1),
            legs: worn("Armor", 2),
            feet: worn("Armor", 3),
            offhand: worn("Offhand", 0),
        },
        ender_chest: bedrock_list(saved.get("EnderChestInventory"), 0),
        ..PlayerState::default()
    }
}

fn bedrock_list(items: Option<&Value>, depth: usize) -> Vec<Item> {
    items
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| bedrock_item(item, depth))
        .collect()
}

fn bedrock_item(item: &Value, depth: usize) -> Option<Item> {
    let id = item.get("Name")?.as_str().filter(|id| !id.is_empty())?;
    // Empty places are there too.
    let count = Some(whole(item, "Count")).filter(|count| *count > 0)?;
    if id == "minecraft:air" {
        return None;
    }
    let tag = |path: &str| item.get("tag")?.pointer(path);
    let max_damage = lasts(id);
    let mut enchantments: Vec<Enchantment> = tag("/ench")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let number = usize::try_from(one.get("id")?.as_i64()?).ok()?;
            Some(Enchantment {
                id: BEDROCK_ENCHANTMENTS.get(number).map_or_else(
                    || format!("minecraft:{number}"),
                    |name| format!("minecraft:{name}"),
                ),
                level: whole(one, "lvl"),
            })
        })
        .collect();
    enchantments.sort_by(|a, b| a.id.cmp(&b.id));
    Some(Item {
        slot: whole(item, "Slot"),
        id: id.to_string(),
        count,
        name: tag("/display/Name")
            .map(plain_text)
            .filter(|name| !name.trim().is_empty()),
        enchantments,
        damage: max_damage.map(|_| tag("/Damage").and_then(Value::as_i64).unwrap_or(0)),
        max_damage,
        contents: if depth < MAX_BOXES {
            bedrock_list(tag("/Items"), depth + 1)
        } else {
            Vec::new()
        },
    })
}

fn whole(from: &Value, key: &str) -> i64 {
    from.get(key).and_then(Value::as_i64).unwrap_or_default()
}

fn decimal(from: &Value, key: &str) -> f64 {
    from.get(key).and_then(Value::as_f64).unwrap_or_default()
}

fn understand(saved: &Value) -> PlayerState {
    let mut equipment = Equipment::default();
    let mut inventory = Vec::new();
    for item in list(saved.get("Inventory"), 0) {
        match item.slot {
            // Before 1.21.5 what they wore was here too.
            100 => equipment.feet = Some(item),
            101 => equipment.legs = Some(item),
            102 => equipment.chest = Some(item),
            103 => equipment.head = Some(item),
            -106 => equipment.offhand = Some(item),
            0..=35 => inventory.push(item),
            _ => {}
        }
    }
    let worn = |name: &str| {
        saved
            .get("equipment")
            .and_then(|all| all.get(name))
            .and_then(|item| read_item(item, 0))
    };
    for (place, name) in [
        (&mut equipment.head, "head"),
        (&mut equipment.chest, "chest"),
        (&mut equipment.legs, "legs"),
        (&mut equipment.feet, "feet"),
        (&mut equipment.offhand, "offhand"),
    ] {
        if place.is_none() {
            *place = worn(name);
        }
    }
    let position = saved.get("Pos").and_then(Value::as_array).and_then(|p| {
        let part = |i: usize| p.get(i)?.as_f64();
        Some([part(0)?, part(1)?, part(2)?])
    });
    PlayerState {
        first_seen: saved
            .pointer("/bukkit/firstPlayed")
            .and_then(Value::as_i64)
            .filter(|at| *at > 0),
        health: decimal(saved, "Health"),
        food: whole(saved, "foodLevel"),
        level: whole(saved, "XpLevel"),
        level_progress: decimal(saved, "XpP").clamp(0.0, 1.0),
        game_mode: GAME_MODES
            .get(usize::try_from(whole(saved, "playerGameType")).unwrap_or(usize::MAX))
            .copied(),
        dimension: match saved.get("Dimension") {
            Some(Value::String(name)) => Some(name.clone()),
            Some(Value::Number(number)) => match number.as_i64() {
                Some(0) => Some("minecraft:overworld".to_string()),
                Some(-1) => Some("minecraft:the_nether".to_string()),
                Some(1) => Some("minecraft:the_end".to_string()),
                _ => None,
            },
            _ => None,
        },
        position,
        selected_slot: whole(saved, "SelectedItemSlot"),
        inventory,
        equipment,
        ender_chest: list(saved.get("EnderItems"), 0),
        ..PlayerState::default()
    }
}

fn list(items: Option<&Value>, depth: usize) -> Vec<Item> {
    items
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| read_item(item, depth))
        .collect()
}

fn read_item(item: &Value, depth: usize) -> Option<Item> {
    let id = match item.get("id")? {
        Value::String(id) if id.contains(':') => id.clone(),
        Value::String(id) => format!("minecraft:{id}"),
        // Before 1.8 they were numbers.
        _ => return None,
    };
    if id == "minecraft:air" {
        return None;
    }
    let count = item.get("count").or_else(|| item.get("Count"));
    // `components` since 1.20.5; `tag` before.
    let new = |name: &str| item.get("components")?.get(format!("minecraft:{name}"));
    let old = |path: &str| item.get("tag")?.pointer(path);
    let max_damage = new("max_damage")
        .and_then(Value::as_i64)
        .or_else(|| lasts(&id));
    let inside = depth + 1;
    Some(Item {
        slot: whole(item, "Slot"),
        count: count.and_then(Value::as_i64).unwrap_or(1),
        name: new("custom_name")
            .or_else(|| old("/display/Name"))
            .map(plain_text)
            .filter(|name| !name.trim().is_empty()),
        enchantments: enchantments(
            new("enchantments").or_else(|| new("stored_enchantments")),
            old("/Enchantments").or_else(|| old("/StoredEnchantments")),
        ),
        damage: new("damage")
            .or_else(|| old("/Damage"))
            .and_then(Value::as_i64)
            .or(max_damage.map(|_| 0)),
        max_damage,
        contents: if inside > MAX_BOXES {
            Vec::new()
        } else if let Some(Value::Array(places)) = new("container") {
            places
                .iter()
                .filter_map(|place| {
                    let mut item = read_item(place.get("item")?, inside)?;
                    item.slot = whole(place, "slot");
                    Some(item)
                })
                .collect()
        } else if let Some(bundle) = new("bundle_contents").or_else(|| old("/Items")) {
            let mut items = list(Some(bundle), inside);
            for (slot, item) in items.iter_mut().enumerate() {
                item.slot = slot as i64;
            }
            items
        } else {
            list(old("/BlockEntityTag/Items"), inside)
        },
        id,
    })
}

fn enchantments(new: Option<&Value>, old: Option<&Value>) -> Vec<Enchantment> {
    let mut all: Vec<Enchantment> = if let Some(new) = new {
        // They were inside `levels` until 1.21.5.
        let levels = new.get("levels").unwrap_or(new).as_object();
        levels
            .into_iter()
            .flatten()
            .filter_map(|(id, level)| {
                Some(Enchantment {
                    id: id.clone(),
                    level: level.as_i64()?,
                })
            })
            .collect()
    } else {
        let listed = old.and_then(Value::as_array);
        listed
            .into_iter()
            .flatten()
            .filter_map(|one| {
                Some(Enchantment {
                    id: one.get("id")?.as_str()?.to_string(),
                    level: whole(one, "lvl"),
                })
            })
            .collect()
    };
    all.sort_by(|a, b| a.id.cmp(&b.id));
    all
}

/// The words of a text of the game, without its colours. Older versions wrote
/// it as JSON inside a text.
fn plain_text(text: &Value) -> String {
    fn words(value: &Value, out: &mut String, depth: usize) {
        if depth > 16 {
            return;
        }
        match value {
            Value::String(text) => out.push_str(text),
            Value::Array(parts) => parts.iter().for_each(|p| words(p, out, depth + 1)),
            Value::Object(parts) => {
                for key in ["text", "translate", "", "extra"] {
                    if let Some(part) = parts.get(key) {
                        words(part, out, depth + 1);
                    }
                }
            }
            _ => {}
        }
    }
    let inner = text
        .as_str()
        .filter(|t| t.starts_with(['{', '[', '"']))
        .and_then(|t| serde_json::from_str::<Value>(t).ok());
    let mut out = String::new();
    words(inner.as_ref().unwrap_or(text), &mut out, 0);
    // Old colours: a sign and a letter.
    let mut clean = String::new();
    let mut letters = out.chars();
    while let Some(letter) = letters.next() {
        if letter == '\u{a7}' {
            letters.next();
        } else if !letter.is_control() {
            clean.push(letter);
        }
    }
    clean
}

/// How much each tool lasts: the game only writes it if someone changed it.
fn lasts(id: &str) -> Option<i64> {
    let name = id.strip_prefix("minecraft:")?;
    let single = match name {
        "bow" => 384,
        "crossbow" => 465,
        "trident" => 250,
        "shield" => 336,
        "elytra" => 432,
        "mace" => 500,
        "shears" => 238,
        "flint_and_steel" | "fishing_rod" | "brush" | "wolf_armor" => 64,
        "carrot_on_a_stick" => 25,
        "warped_fungus_on_a_stick" => 100,
        "turtle_helmet" => 275,
        _ => 0,
    };
    if single > 0 {
        return Some(single);
    }
    let (material, piece) = name.split_once('_')?;
    let armour = match piece {
        "helmet" => 11,
        "chestplate" => 16,
        "leggings" => 15,
        "boots" => 13,
        "sword" | "pickaxe" | "axe" | "shovel" | "hoe" | "spear" => 0,
        _ => return None,
    };
    let (tool, times) = match material {
        "wooden" => (59, 0),
        "leather" => (0, 5),
        "stone" => (131, 0),
        "copper" => (190, 11),
        "chainmail" => (0, 15),
        "iron" => (250, 15),
        "golden" => (32, 7),
        "diamond" => (1561, 33),
        "netherite" => (2031, 37),
        _ => return None,
    };
    let total = if armour > 0 { armour * times } else { tool };
    (total > 0).then_some(total)
}

fn deeds(json: &Value) -> Deeds {
    let group = |name: &str| json.get("stats").and_then(|all| all.get(name));
    let custom = |name: &str| {
        group("minecraft:custom").map_or(0, |all| whole(all, &format!("minecraft:{name}")))
    };
    let sum = |name: &str| -> i64 {
        let all = group(name).and_then(Value::as_object);
        all.into_iter()
            .flat_map(|all| all.values())
            .filter_map(Value::as_i64)
            .fold(0, i64::saturating_add)
    };
    let centimetres = group("minecraft:custom")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        // Falling is not going anywhere.
        .filter(|(key, _)| key.ends_with("_one_cm") && *key != "minecraft:fall_one_cm")
        .filter_map(|(_, value)| value.as_i64())
        .fold(0, i64::saturating_add);
    // Until 1.17 it was called a minute, but always counted ticks.
    let ticks = custom("play_time").max(custom("play_one_minute"));
    Deeds {
        played_minutes: ticks / 20 / 60,
        deaths: custom("deaths"),
        player_kills: custom("player_kills"),
        mob_kills: custom("mob_kills"),
        blocks_mined: sum("minecraft:mined"),
        items_crafted: sum("minecraft:crafted"),
        metres: centimetres / 100,
        jumps: custom("jump"),
        joined: custom("leave_game"),
    }
}

/// The same in Bedrock: the place and its number apart.
pub fn bedrock_slot_name(place: &str, slot: i64) -> Option<String> {
    Some(match (place, slot) {
        ("inventory", 0..=8) => format!("slot.hotbar {slot}"),
        ("inventory", 9..=35) => format!("slot.inventory {}", slot - 9),
        ("ender", 0..=26) => format!("slot.enderchest {slot}"),
        ("head" | "chest" | "legs" | "feet", _) => format!("slot.armor.{place} 0"),
        ("offhand", _) => "slot.weapon.offhand 0".to_string(),
        _ => return None,
    })
}

/// How the console calls a place: `inventory` and `ender` with their number,
/// or what they wear.
pub fn slot_name(place: &str, slot: i64) -> Option<String> {
    Some(match (place, slot) {
        ("inventory", 0..=8) => format!("hotbar.{slot}"),
        ("inventory", 9..=35) => format!("inventory.{}", slot - 9),
        ("ender", 0..=26) => format!("enderchest.{slot}"),
        ("head" | "chest" | "legs" | "feet", _) => format!("armor.{place}"),
        ("offhand", _) => "weapon.offhand".to_string(),
        _ => return None,
    })
}

impl PlayerState {
    pub fn item_at(&self, place: &str, slot: i64) -> Option<&Item> {
        let in_list = |list: &'_ [Item]| list.iter().position(|item| item.slot == slot);
        match place {
            "inventory" => in_list(&self.inventory).map(|i| &self.inventory[i]),
            "ender" => in_list(&self.ender_chest).map(|i| &self.ender_chest[i]),
            "head" => self.equipment.head.as_ref(),
            "chest" => self.equipment.chest.as_ref(),
            "legs" => self.equipment.legs.as_ref(),
            "feet" => self.equipment.feet.as_ref(),
            "offhand" => self.equipment.offhand.as_ref(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_xbox_account_is_found_by_its_number() {
        assert_eq!(
            bedrock_id("2535400000000000"),
            "174319cc-f69f-30d8-a279-6ace57f2011e"
        );
    }

    #[test]
    fn a_bedrock_save_is_understood() {
        let empty = json!({ "Count": 0, "Damage": 0, "Name": "", "Slot": 1 });
        let state = understand_bedrock(&json!({
            "Attributes": [
                { "Name": "minecraft:health", "Base": 20.0, "Current": 13.5 },
                { "Name": "minecraft:player.hunger", "Base": 18.0 },
            ],
            "PlayerLevel": 4, "PlayerLevelProgress": 0.25, "PlayerGameMode": 1,
            "DimensionId": 1, "Pos": [1.5, 71.62, -3.0], "SelectedInventorySlot": 2,
            "Armor": [{}, { "Name": "minecraft:iron_chestplate", "Count": 1 }, {}, {}, {}],
            "Offhand": [{}],
            "Inventory": [
                { "Slot": 0, "Name": "minecraft:diamond_sword", "Count": 1, "Damage": 0, "tag": {
                    "Damage": 100, "display": { "Name": "\u{a7}cSting" },
                    "ench": [{ "id": 9, "lvl": 5 }, { "id": 999, "lvl": 1 }] } },
                empty,
                { "Slot": 9, "Name": "minecraft:undyed_shulker_box", "Count": 1, "tag": {
                    "Items": [{ "Slot": 3, "Name": "minecraft:stone", "Count": 64 }] } },
            ],
            "EnderChestInventory": [empty],
        }));
        assert_eq!((state.health, state.food, state.level), (13.5, 18, 4));
        assert_eq!(state.game_mode, Some("creative"));
        assert_eq!(state.dimension.as_deref(), Some("minecraft:the_nether"));
        assert!((state.position.unwrap()[1] - 70.0).abs() < 0.001);
        assert_eq!(state.inventory.len(), 2);
        let sword = &state.inventory[0];
        assert_eq!(sword.name.as_deref(), Some("Sting"));
        assert_eq!((sword.damage, sword.max_damage), (Some(100), Some(1561)));
        let ids: Vec<&str> = sword.enchantments.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["minecraft:999", "minecraft:sharpness"]);
        assert_eq!(state.inventory[1].contents[0].slot, 3);
        assert_eq!(state.equipment.chest.unwrap().max_damage, Some(240));
        assert!(state.equipment.head.is_none() && state.ender_chest.is_empty());
    }

    /// FOGAT_BEDROCK_DIR: a server somebody has played in, only read.
    #[test]
    #[ignore = "needs a real server"]
    fn a_real_bedrock_player_is_read() {
        let dir = PathBuf::from(std::env::var("FOGAT_BEDROCK_DIR").unwrap());
        for player in bds::known_players(&dir, &[]) {
            let state = read_bedrock(&dir, &player.uuid.unwrap(), None).unwrap();
            println!("{state:#?}");
        }
    }

    #[test]
    fn a_newer_save_is_understood() {
        let state = understand(&json!({
            "Health": 17.5, "foodLevel": 18, "XpLevel": 7, "XpP": 0.5, "playerGameType": 1,
            "Dimension": "minecraft:the_nether", "Pos": [1.5, 64.0, -3.0],
            "bukkit": { "firstPlayed": 1798209715519_i64 },
            "Inventory": [
                { "Slot": 0, "id": "minecraft:diamond_sword", "count": 1, "components": {
                    "minecraft:damage": 100,
                    "minecraft:custom_name": { "text": "", "extra": ["La ", { "text": "Buena", "color": "red" }] },
                    "minecraft:enchantments": { "minecraft:sharpness": 5 } } },
                { "Slot": 9, "id": "minecraft:shulker_box", "count": 1, "components": {
                    "minecraft:container": [{ "slot": 4, "item": { "id": "minecraft:stone", "count": 64 } }] } }
            ],
            "equipment": { "head": { "id": "minecraft:iron_helmet", "count": 1 } }
        }));
        assert_eq!(state.game_mode, Some("creative"));
        let sword = state.item_at("inventory", 0).unwrap();
        assert_eq!(sword.name.as_deref(), Some("La Buena"));
        assert_eq!((sword.damage, sword.max_damage), (Some(100), Some(1561)));
        assert_eq!(sword.enchantments[0].level, 5);
        let inside = &state.inventory[1].contents[0];
        assert_eq!((inside.slot, inside.count), (4, 64));
        assert_eq!(state.equipment.head.unwrap().max_damage, Some(165));
    }

    #[test]
    fn an_older_save_is_understood() {
        let state = understand(&json!({
            "Dimension": -1,
            "Inventory": [
                { "Slot": 103, "id": "minecraft:diamond_helmet", "Count": 1, "tag": {
                    "Damage": 3, "display": { "Name": "{\"text\":\"\u{a7}aCasco\"}" },
                    "Enchantments": [{ "id": "minecraft:protection", "lvl": 4 }] } },
                { "Slot": -106, "id": "minecraft:shield", "Count": 1 },
                { "Slot": 20, "id": "minecraft:chest", "Count": 2, "tag": { "BlockEntityTag": {
                    "Items": [{ "Slot": 3, "id": "minecraft:dirt", "Count": 5 }] } } }
            ]
        }));
        let head = state.equipment.head.as_ref().unwrap();
        assert_eq!(head.name.as_deref(), Some("Casco"));
        assert_eq!(head.enchantments[0].id, "minecraft:protection");
        assert!(state.equipment.offhand.is_some());
        assert_eq!(state.inventory.len(), 1);
        assert_eq!(state.inventory[0].contents[0].count, 5);
        assert_eq!(state.dimension.as_deref(), Some("minecraft:the_nether"));
    }

    #[test]
    fn places_have_the_name_the_console_uses() {
        assert_eq!(slot_name("inventory", 8).unwrap(), "hotbar.8");
        assert_eq!(slot_name("inventory", 9).unwrap(), "inventory.0");
        assert_eq!(slot_name("feet", 0).unwrap(), "armor.feet");
        assert!(slot_name("inventory", 36).is_none());
        assert!(slot_name("x with stone", 0).is_none());
    }
}
