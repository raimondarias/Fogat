//! How the owner of a server wants its invitation page to look.
//!
//! It is made of blocks with texts, colours and pictures, never of HTML nor
//! scripts: the page lives under xero.lol, and one that could be anything would
//! soon ask for passwords. Whoever receives a design tidies it.

use serde::{Deserialize, Deserializer, Serialize};

pub const MOST_BLOCKS: usize = 20;
pub const MOST_ITEMS: usize = 20;
/// Of a picture, in bytes. Fogat makes them smaller before keeping them.
pub const LARGEST_IMAGE: usize = 1536 * 1024;
const LONGEST_TITLE: usize = 80;
const LONGEST_LINE: usize = 300;
const LONGEST_TEXT: usize = 2000;
const LONGEST_LINK: usize = 400;
/// Landscapes that the page already has.
pub const SCENES: &[&str] = &[
    "welcome",
    "vanilla",
    "paper",
    "purpur",
    "leaf",
    "arclight",
    "spigot",
    "folia",
    "sponge",
    "fabric",
    "quilt",
    "forge",
    "neoforge",
    "soulshale",
    "horizon",
    "bedrock",
    "endstone",
    "altay",
    "chorus",
    "modpack",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Font {
    Rounded,
    Serif,
    Mono,
    #[default]
    #[serde(other)]
    System,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Corners {
    Square,
    Round,
    #[default]
    #[serde(other)]
    Soft,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Question {
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Block {
    /// The steps to enter. The page always has them, once.
    Join,
    /// How many are playing.
    Players,
    /// The web map, when the server shares one.
    Map {
        #[serde(default)]
        title: String,
    },
    Text {
        #[serde(default)]
        title: String,
        #[serde(default)]
        text: String,
    },
    Rules {
        #[serde(default)]
        title: String,
        #[serde(default)]
        items: Vec<String>,
    },
    Gallery {
        #[serde(default)]
        title: String,
        #[serde(default)]
        images: Vec<String>,
    },
    Links {
        #[serde(default)]
        title: String,
        #[serde(default)]
        links: Vec<Link>,
    },
    Faq {
        #[serde(default)]
        title: String,
        #[serde(default)]
        items: Vec<Question>,
    },
    /// From a newer Fogat.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    /// Colours as `#rrggbb`. The ones of the texts are chosen by the page, so
    /// that they can always be read.
    pub background: String,
    pub card: String,
    pub accent: String,
    pub font: Font,
    pub corners: Corners,
    pub centered: bool,
    /// A landscape, a picture or nothing.
    pub backdrop: String,
    pub banner: String,
    /// A picture or nothing.
    pub logo: String,
    /// Empty for the usual one.
    pub title: String,
    pub intro: String,
    pub blocks: Vec<Block>,
}

impl Default for Design {
    fn default() -> Self {
        Self {
            background: "#15171b".into(),
            card: "#1d2026".into(),
            accent: "#ff6b1a".into(),
            font: Font::default(),
            corners: Corners::default(),
            centered: false,
            backdrop: String::new(),
            banner: String::new(),
            logo: String::new(),
            title: String::new(),
            intro: String::new(),
            blocks: vec![Block::Join],
        }
    }
}

/// Without marks that change the direction of the text or others that are not
/// seen. Only the long ones keep their line breaks.
pub(crate) fn clean(raw: &str, longest: usize, lines: bool) -> String {
    let seen = |c: &char| {
        (!c.is_control() || (lines && *c == '\n'))
            && !matches!(*c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let text: String = raw.chars().filter(seen).take(longest).collect();
    text.trim().to_string()
}

fn is_color(raw: &str) -> bool {
    raw.strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|c| c.is_ascii_hexdigit()))
}

/// A picture is named after what it has inside, so it never changes.
pub fn is_image(raw: &str) -> bool {
    let Some((sum, kind)) = raw.split_once('.') else {
        return false;
    };
    sum.len() == 32
        && sum
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        && matches!(kind, "png" | "jpg")
}

/// Its type for the browser, decided by its name and checked with its content.
pub fn image_type(name: &str, first: &[u8]) -> Option<&'static str> {
    if !is_image(name) {
        return None;
    }
    if name.ends_with(".png") {
        first
            .starts_with(b"\x89PNG\r\n\x1a\n")
            .then_some("image/png")
    } else {
        first.starts_with(b"\xff\xd8\xff").then_some("image/jpeg")
    }
}

/// Only to other secure pages, and without hiding where it goes.
pub fn is_link(raw: &str) -> bool {
    let Some(rest) = raw.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let name = host.split(':').next().unwrap_or("");
    let port = host.strip_prefix(name).unwrap_or("");
    raw.len() <= LONGEST_LINK
        && raw
            .bytes()
            .all(|c| c.is_ascii_graphic() && !b"\"'<>\\`{}|^".contains(&c))
        && name.contains('.')
        && name.split('.').all(|part| {
            !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        && (port.is_empty() || port[1..].parse::<u16>().is_ok())
}

impl Block {
    fn tidy(self) -> Option<Self> {
        let title = |raw: String| clean(&raw, LONGEST_TITLE, false);
        Some(match self {
            Self::Join | Self::Players => self,
            Self::Map { title: raw } => Self::Map { title: title(raw) },
            Self::Text { title: raw, text } => Self::Text {
                title: title(raw),
                text: clean(&text, LONGEST_TEXT, true),
            },
            Self::Rules { title: raw, items } => Self::Rules {
                title: title(raw),
                items: items
                    .iter()
                    .take(MOST_ITEMS)
                    .map(|item| clean(item, LONGEST_LINE, false))
                    .filter(|item| !item.is_empty())
                    .collect(),
            },
            Self::Gallery { title: raw, images } => Self::Gallery {
                title: title(raw),
                images: images
                    .into_iter()
                    .filter(|image| is_image(image))
                    .take(MOST_ITEMS)
                    .collect(),
            },
            Self::Links { title: raw, links } => Self::Links {
                title: title(raw),
                links: links
                    .into_iter()
                    .filter(|link| is_link(&link.url))
                    .take(MOST_ITEMS)
                    .map(|link| Link {
                        label: title(link.label),
                        url: link.url,
                    })
                    .collect(),
            },
            Self::Faq { title: raw, items } => Self::Faq {
                title: title(raw),
                items: items
                    .into_iter()
                    .take(MOST_ITEMS)
                    .map(|item| Question {
                        question: clean(&item.question, LONGEST_LINE, false),
                        answer: clean(&item.answer, LONGEST_TEXT, true),
                    })
                    .filter(|item| !item.question.is_empty())
                    .collect(),
            },
            Self::Unknown => return None,
        })
    }

    /// The ones that say the same however many times they are.
    fn is_single(&self) -> bool {
        matches!(self, Self::Join | Self::Players | Self::Map { .. })
    }
}

impl Design {
    pub fn tidy(mut self) -> Self {
        let usual = Self::default();
        for (color, usual) in [
            (&mut self.background, usual.background),
            (&mut self.card, usual.card),
            (&mut self.accent, usual.accent),
        ] {
            if !is_color(color) {
                *color = usual;
            }
        }
        for picture in [&mut self.backdrop, &mut self.banner] {
            if !SCENES.contains(&picture.as_str()) && !is_image(picture) {
                picture.clear();
            }
        }
        if !is_image(&self.logo) {
            self.logo.clear();
        }
        self.title = clean(&self.title, LONGEST_TITLE, false);
        self.intro = clean(&self.intro, LONGEST_LINE, true);

        let mut blocks: Vec<Block> = Vec::new();
        for block in self.blocks.into_iter().filter_map(Block::tidy) {
            let again = block.is_single()
                && blocks
                    .iter()
                    .any(|b| std::mem::discriminant(b) == std::mem::discriminant(&block));
            // A place is kept for the steps to enter.
            let full = blocks.len() >= MOST_BLOCKS - 1
                && block != Block::Join
                && !blocks.contains(&Block::Join);
            if !again && !full && blocks.len() < MOST_BLOCKS {
                blocks.push(block);
            }
        }
        if !blocks.contains(&Block::Join) {
            blocks.push(Block::Join);
        }
        self.blocks = blocks;
        self
    }

    pub fn has_players(&self) -> bool {
        self.blocks.contains(&Block::Players)
    }

    /// Every picture it shows, without the landscapes.
    pub fn images(&self) -> Vec<&str> {
        let galleries = self.blocks.iter().filter_map(|block| match block {
            Block::Gallery { images, .. } => Some(images),
            _ => None,
        });
        [&self.backdrop, &self.banner, &self.logo]
            .into_iter()
            .chain(galleries.flatten())
            .map(String::as_str)
            .filter(|image| is_image(image))
            .collect()
    }
}

/// One that cannot be understood is as if there were none: the rest of the
/// invitation still helps.
pub(crate) fn lenient<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Design>, D::Error> {
    let raw = Option::<serde_json::Value>::deserialize(from)?;
    Ok(raw.and_then(|raw| serde_json::from_value(raw).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICTURE: &str = "0123456789abcdef0123456789abcdef.png";

    #[test]
    fn only_secure_links_that_show_where_they_go() {
        for good in [
            "https://discord.gg/abc",
            "https://shop.example:8443/a?b=c#d",
            "https://xn--espaa-rta.example/",
        ] {
            assert!(is_link(good), "{good}");
        }
        for bad in [
            "http://example.com",
            "javascript:alert(1)",
            "https://",
            "https://localhost/",
            "https://bank.example@evil.example/",
            "https://evil.example\\@bank.example/",
            "https://a..b/",
            "https://a.b:99999/",
            "https://a.b:/",
            "https://a.b/\"onclick=",
            "https://a.b/ x",
            "https://españa.example/",
        ] {
            assert!(!is_link(bad), "{bad}");
        }
    }

    #[test]
    fn pictures_are_what_their_name_says() {
        assert!(is_image(PICTURE));
        for bad in [
            "",
            "../../etc/passwd.png",
            "0123456789ABCDEF0123456789abcdef.png",
            "0123456789abcdef0123456789abcdef.svg",
            "0123456789abcdef0123456789abcdef.png/x",
        ] {
            assert!(!is_image(bad), "{bad}");
        }
        assert_eq!(
            image_type(PICTURE, b"\x89PNG\r\n\x1a\nrest"),
            Some("image/png")
        );
        assert_eq!(image_type(PICTURE, b"<svg onload=x>"), None);
    }

    #[test]
    fn a_design_is_left_with_what_makes_sense() {
        let raw = r##"{
            "background": "red;}", "accent": "#00FFaa", "font": "comic", "corners": "round",
            "backdrop": "https://evil.example/x.png", "banner": "welcome", "logo": "welcome",
            "title": "a\u202eb\n", "intro": "one\ntwo",
            "blocks": [
                {"kind": "html", "text": "<script>"},
                {"kind": "players"}, {"kind": "players"},
                {"kind": "links", "links": [{"label": "x", "url": "javascript:1"}, {"label": "D", "url": "https://discord.gg/a"}]},
                {"kind": "gallery", "images": ["../x", "0123456789abcdef0123456789abcdef.png"]}
            ]
        }"##;
        let design = serde_json::from_str::<Design>(raw).unwrap().tidy();
        assert_eq!(design.background, "#15171b");
        assert_eq!(design.accent, "#00FFaa");
        assert_eq!(
            (design.font, design.corners),
            (Font::System, Corners::Round)
        );
        assert_eq!((design.backdrop.as_str(), design.logo.as_str()), ("", ""));
        assert_eq!(design.banner, "welcome");
        for scene in ["leaf", "arclight", "spigot", "folia", "sponge"] {
            let one = Design {
                banner: scene.into(),
                ..Design::default()
            }
            .tidy();
            assert_eq!(one.banner, scene);
        }
        assert_eq!(
            (design.title.as_str(), design.intro.as_str()),
            ("ab", "one\ntwo")
        );
        assert_eq!(design.images(), [PICTURE]);
        assert_eq!(design.blocks.len(), 4);
        assert!(design.has_players());
        assert_eq!(design.blocks.last(), Some(&Block::Join));
        assert!(matches!(&design.blocks[1], Block::Links { links, .. } if links.len() == 1));
    }

    #[test]
    fn how_to_enter_is_never_left_out() {
        let text = Block::Text {
            title: "x".into(),
            text: String::new(),
        };
        for place in [0, 5, 60] {
            let mut blocks = vec![text.clone(); 60];
            blocks.insert(place, Block::Join);
            let design = Design {
                blocks,
                ..Design::default()
            }
            .tidy();
            assert_eq!(design.blocks.len(), MOST_BLOCKS);
            let joins = design.blocks.iter().filter(|b| **b == Block::Join).count();
            assert_eq!(joins, 1, "{place}");
        }
    }
}
