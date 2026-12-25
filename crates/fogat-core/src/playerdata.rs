//! What Minecraft saves of each player: how they are, what they carry and what
//! they have done. It is only read: changes are asked to the server.

use crate::nbt::Nbt;
use crate::{bds, players, properties, CoreError};
use serde::Serialize;
use serde_json::Value;
use std::io::Read as _;
use std::path::{Path, PathBuf};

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
    if bds::is_bedrock(server_dir) {
        return Err(CoreError::message(
            "Bedrock servers do not let anyone read what each player carries.".to_string(),
        ));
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
        game_mode: ["survival", "creative", "adventure", "spectator"]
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
