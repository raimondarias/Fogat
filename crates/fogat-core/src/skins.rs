//! How each player looks, asked to Mojang (or to GeyserMC for those of
//! Bedrock) and kept for a day.

use crate::downloads::http_client_with_timeout;
use crate::picture::{data_url, draw, Picture, Unfolded, View};
use crate::{players, CoreError};
use base64::Engine as _;
use serde::Serialize;
use serde_json::Value;
use std::io::Read as _;
use std::path::Path;
use std::time::Duration;

const FRESH: Duration = Duration::from_secs(24 * 3600);
/// A skin is a few KB.
const LARGEST: u64 = 1024 * 1024;
const FACE: usize = 64;

/// Both ready for an `<img>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skin {
    pub face: String,
    pub body: String,
}

struct Found {
    texture: Picture,
    slim: bool,
}

/// Nothing when the player has none of their own.
pub fn skin(cache: &Path, name: &str, uuid: Option<&str>) -> Result<Option<Skin>, CoreError> {
    let uuid = uuid.filter(|id| players::is_uuid(id));
    let key = match uuid {
        Some(uuid) => uuid.to_ascii_lowercase(),
        None => players::check_name(players::PlayerList::Ops, name)?.to_ascii_lowercase(),
    };
    // Windows does not like names that start with a dot or are its own.
    let key = format!("p-{}", key.trim_start_matches('.'));
    let (face, body) = (
        cache.join(format!("{key}-face.png")),
        cache.join(format!("{key}-body.png")),
    );
    let saved = || {
        let read = (std::fs::read(&face).ok()?, std::fs::read(&body).ok()?);
        // Empty: they had none when it was asked.
        Some((!read.0.is_empty()).then(|| Skin {
            face: data_url(&read.0),
            body: data_url(&read.1),
        }))
    };
    let age = body
        .metadata()
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| at.elapsed().ok());
    if age.is_some_and(|age| age < FRESH) {
        if let Some(skin) = saved() {
            return Ok(skin);
        }
    }
    let found = match look_up(name, uuid) {
        Ok(found) => found,
        // Without internet, better the old one.
        Err(err) => return saved().ok_or(err),
    };
    let (face_png, body_png) = match &found {
        Some(found) => (face_of(found).png()?, body_of(found).png()?),
        None => (Vec::new(), Vec::new()),
    };
    std::fs::create_dir_all(cache)
        .and_then(|()| save(&face, &face_png))
        .and_then(|()| save(&body, &body_png))
        .map_err(|err| CoreError::message(format!("Could not save the skin: {err}")))?;
    Ok(found.map(|_| Skin {
        face: data_url(&face_png),
        body: data_url(&body_png),
    }))
}

fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temp = path.with_extension("part");
    std::fs::write(&temp, bytes)?;
    std::fs::rename(temp, path)
}

fn look_up(name: &str, uuid: Option<&str>) -> Result<Option<Found>, CoreError> {
    // Floodgate's ids are the Xbox number of the player.
    if let Some(xbox) = uuid.and_then(|id| id.strip_prefix("00000000-0000-0000-")) {
        return match u64::from_str_radix(&xbox.replace('-', ""), 16) {
            Ok(number) => bedrock(number),
            Err(_) => Ok(None),
        };
    }
    if name.starts_with('.') {
        return Ok(None);
    }
    // Those of a server without accounts (version 3) are made from the name.
    let own = uuid.filter(|id| id.as_bytes().get(14) == Some(&b'4'));
    let id = match own {
        Some(id) => id.replace('-', ""),
        None => {
            players::check_name(players::PlayerList::Ops, name)?;
            let url = format!("https://api.mojang.com/users/profiles/minecraft/{name}");
            let Some(profile) = ask(&url)? else {
                return Ok(None);
            };
            match profile.get("id").and_then(Value::as_str) {
                Some(id) if id.bytes().all(|b| b.is_ascii_hexdigit()) => id.to_string(),
                _ => return Ok(None),
            }
        }
    };
    let url = format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}");
    let Some(profile) = ask(&url)? else {
        return Ok(None);
    };
    let described = profile
        .get("properties")
        .and_then(Value::as_array)
        .and_then(|all| all.iter().find(|p| p["name"] == "textures").cloned())
        .and_then(|p| p.get("value")?.as_str().map(str::to_string))
        .and_then(|text| base64::engine::general_purpose::STANDARD.decode(text).ok())
        .and_then(|json| serde_json::from_slice::<Value>(&json).ok());
    let Some(skin) = described.as_ref().and_then(|d| d.pointer("/textures/SKIN")) else {
        return Ok(None);
    };
    let slim = skin.pointer("/metadata/model").and_then(Value::as_str) == Some("slim");
    let texture = skin
        .get("url")
        .and_then(Value::as_str)
        .and_then(|url| url.rsplit('/').next());
    texture.map_or(Ok(None), |id| download(id, slim))
}

fn bedrock(number: u64) -> Result<Option<Found>, CoreError> {
    let Some(answer) = ask(&format!("https://api.geysermc.org/v2/skin/{number}"))? else {
        return Ok(None);
    };
    // Empty for whoever has never joined through Geyser.
    let Some(id) = answer.get("texture_id").and_then(Value::as_str) else {
        return Ok(None);
    };
    let slim = answer.get("is_steve").and_then(Value::as_bool) == Some(false);
    download(id, slim)
}

fn ask(url: &str) -> Result<Option<Value>, CoreError> {
    let answer = http_client_with_timeout(15)?
        .get(url)
        .send()
        .map_err(failed)?;
    if matches!(answer.status().as_u16(), 204 | 404) {
        return Ok(None);
    }
    let answer = answer.error_for_status().map_err(failed)?;
    answer.json().map(Some).map_err(failed)
}

fn download(id: &str, slim: bool) -> Result<Option<Found>, CoreError> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(None);
    }
    let answer = http_client_with_timeout(15)?
        .get(format!("https://textures.minecraft.net/texture/{id}"))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(failed)?;
    let mut bytes = Vec::new();
    answer
        .take(LARGEST)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    let texture = Picture::read(&bytes).filter(|p| p.width == 64 && matches!(p.height, 32 | 64));
    Ok(texture.map(|texture| Found { texture, slim }))
}

fn failed(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not look up the skin: {err}"))
}

/// Paints of the first layer have no holes; the second is clothes on top. One
/// painted whole is from when there was only one layer.
fn layers(skin: &Picture) -> [Picture; 2] {
    let mut first = skin.clone();
    for pixel in &mut first.pixels {
        pixel[3] = 255;
    }
    let mut second = skin.clone();
    let hat = |x: usize, y: usize| (32..64).contains(&x) && y < 16;
    let whole = (8..16).all(|y| (32..64).all(|x| skin.at(x, y)[3] == 255));
    if skin.height == 32 {
        for y in 0..skin.height {
            for x in 0..skin.width {
                if whole || !hat(x, y) {
                    second.pixels[y * skin.width + x] = [0; 4];
                }
            }
        }
    }
    [first, second]
}

fn face_of(found: &Found) -> Picture {
    let [first, second] = layers(&found.texture);
    let square = |from: &Picture, left: usize| {
        let mut part = Picture::empty(8, 8);
        for y in 0..8 {
            for x in 0..8 {
                part.pixels[y * 8 + x] = from.at(left + x, 8 + y);
            }
        }
        part
    };
    let mut face = Picture::empty(FACE, FACE);
    face.cover(&square(&first, 8));
    face.cover(&square(&second, 40));
    face
}

fn body_of(found: &Found) -> Picture {
    let old = found.texture.height == 32;
    let arm = if found.slim { 3.0 } else { 4.0 };
    // Old ones have one arm and one leg, for both sides.
    let left = |new: [f32; 2], right: [f32; 2]| if old { right } else { new };
    let parts = [
        ([4.0, 24.0, 4.0], [8.0; 3], [0.0, 0.0], [32.0, 0.0]),
        (
            [4.0, 12.0, 6.0],
            [8.0, 12.0, 4.0],
            [16.0, 16.0],
            [16.0, 32.0],
        ),
        (
            [4.0 - arm, 12.0, 6.0],
            [arm, 12.0, 4.0],
            [40.0, 16.0],
            [40.0, 32.0],
        ),
        (
            [12.0, 12.0, 6.0],
            [arm, 12.0, 4.0],
            left([32.0, 48.0], [40.0, 16.0]),
            [48.0, 48.0],
        ),
        ([4.0, 0.0, 6.0], [4.0, 12.0, 4.0], [0.0, 16.0], [0.0, 32.0]),
        (
            [8.0, 0.0, 6.0],
            [4.0, 12.0, 4.0],
            left([16.0, 48.0], [0.0, 16.0]),
            [0.0, 48.0],
        ),
    ];
    let texture = [64.0, found.texture.height as f32];
    let mut sides = Vec::new();
    for (index, (from, size, uv, over)) in parts.into_iter().enumerate() {
        let skin = Unfolded {
            from,
            size,
            uv,
            texture,
            grow: 0.0,
            flipped: false,
            picture: 0,
        };
        sides.extend(skin.sides());
        if index == 0 || !old {
            let clothes = Unfolded {
                uv: over,
                grow: if index == 0 { 0.5 } else { 0.25 },
                picture: 1,
                ..skin
            };
            sides.extend(clothes.sides());
        }
    }
    let view = View {
        turn: [10.0, 24.0, 0.0],
        centre: [8.0, 16.0, 8.0],
        shift: [0.0; 2],
        scale: 8.0,
        width: 168,
        height: 288,
    };
    draw(&sides, &layers(&found.texture), &view)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(height: usize) -> Found {
        let mut texture = Picture::empty(64, height);
        texture.pixels.fill([200, 100, 50, 255]);
        Found {
            texture,
            slim: false,
        }
    }

    #[test]
    fn the_hat_goes_over_the_face() {
        let mut found = painted(64);
        found.texture.pixels[8 * 64 + 40] = [0, 0, 255, 255];
        for x in 41..48 {
            found.texture.pixels[8 * 64 + x] = [0; 4];
        }
        let face = face_of(&found);
        assert_eq!(face.at(0, 0), [0, 0, 255, 255]);
        assert_eq!(face.at(20, 2), [200, 100, 50, 255]);
    }

    #[test]
    fn an_old_skin_painted_whole_has_no_hat() {
        let mut found = painted(32);
        found.texture.pixels[8 * 64 + 40] = [0, 0, 255, 255];
        assert_eq!(face_of(&found).at(0, 0), [200, 100, 50, 255]);
        let body = body_of(&found);
        assert_eq!(body.at(84, 144)[3], 255);
        assert_eq!(body.at(2, 2)[3], 0);
    }
}
