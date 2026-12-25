//! Players with a real server, on a temporary copy. It needs one whose EULA a
//! person has already accepted: this test never accepts it.
//!
//! FOGAT_TEST_SERVER=/path/to/server FOGAT_TEST_JDK=/path/to/jdk \
//!   FOGAT_TEST_JAR=/path/to/server-1.21.1.jar \
//!   cargo test -p fogat-core --test real_players -- --ignored
//!
//! With 1.21.1 someone joins; with others only the commands are tried.
use fogat_core::players::{self, action_command, empty_slot_command, PlayerAction, PlayerList};
use fogat_core::processes::ProcessManager;
use fogat_core::startup::Startup;
use fogat_core::{playerdata, properties};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const BOT: &str = "FogatBot";
const SAVE: Duration = Duration::from_secs(20);

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let from = Instant::now();
    while !done() {
        assert!(from.elapsed() < Duration::from_secs(120), "never: {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn varint(mut number: u32, out: &mut Vec<u8>) {
    while number > 0x7f {
        out.push(number as u8 | 0x80);
        number >>= 7;
    }
    out.push(number as u8);
}

fn text(value: &str, out: &mut Vec<u8>) {
    varint(value.len() as u32, out);
    out.extend(value.as_bytes());
}

fn read_varint(from: &mut impl Read) -> std::io::Result<u32> {
    let (mut number, mut byte) = (0, [0u8]);
    for shift in (0..35).step_by(7) {
        from.read_exact(&mut byte)?;
        number |= u32::from(byte[0] & 0x7f) << shift;
        if byte[0] & 0x80 == 0 {
            break;
        }
    }
    Ok(number)
}

fn send(to: &mut TcpStream, id: u32, data: &[u8]) -> std::io::Result<()> {
    let mut body = Vec::new();
    varint(id, &mut body);
    body.extend(data);
    let mut packet = Vec::new();
    varint(body.len() as u32, &mut packet);
    packet.extend(body);
    to.write_all(&packet)
}

/// Joins as a player of 1.21.1 and stays there until thrown out.
fn join(port: u16) -> std::io::Result<()> {
    let mut server = TcpStream::connect(("127.0.0.1", port))?;
    let mut hello = Vec::new();
    varint(767, &mut hello);
    text("127.0.0.1", &mut hello);
    hello.extend(port.to_be_bytes());
    varint(2, &mut hello);
    send(&mut server, 0, &hello)?;
    let mut login = Vec::new();
    text(BOT, &mut login);
    login.extend([0; 16]);
    send(&mut server, 0, &login)?;
    // Joining, then being set up, then playing.
    let mut stage = 0;
    loop {
        let size = read_varint(&mut server)? as usize;
        let mut packet = vec![0; size];
        server.read_exact(&mut packet)?;
        let mut rest = packet.as_slice();
        let id = read_varint(&mut rest)?;
        match (stage, id) {
            (0, 0x02) => {
                send(&mut server, 0x03, &[])?;
                stage = 1;
            }
            (1, 0x0E) => send(&mut server, 0x07, &[0])?,
            (1, 0x04) => send(&mut server, 0x04, rest)?,
            (1, 0x03) => {
                send(&mut server, 0x03, &[])?;
                stage = 2;
            }
            (2, 0x26) => send(&mut server, 0x18, rest)?,
            _ => {}
        }
    }
}

#[test]
#[ignore = "needs a real server whose EULA a person accepted"]
fn a_player_is_looked_after() {
    let source = PathBuf::from(std::env::var_os("FOGAT_TEST_SERVER").unwrap());
    assert_eq!(properties::eula_accepted(&source), Some(true));
    let jar = PathBuf::from(std::env::var_os("FOGAT_TEST_JAR").unwrap());
    let java = PathBuf::from(std::env::var_os("FOGAT_TEST_JDK").unwrap()).join("bin/java");
    let version = jar.file_stem().unwrap().to_string_lossy().into_owned();
    let port: u16 = std::env::var("FOGAT_TEST_PORT").map_or(25751, |p| p.parse().unwrap());
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    for file in ["eula.txt", "server.properties"] {
        std::fs::copy(source.join(file), dir.join(file)).unwrap();
    }
    let jar_here = dir.join("server.jar");
    std::fs::copy(&jar, &jar_here).unwrap();
    let mut map = properties::read_properties(dir).unwrap();
    for (key, value) in [
        ("server-port", port.to_string()),
        ("server-ip", "127.0.0.1".into()),
        ("online-mode", "false".into()),
        ("network-compression-threshold", "-1".into()),
        ("level-type", "minecraft:flat".into()),
        ("gamemode", "survival".into()),
        ("white-list", "false".into()),
        ("view-distance", "3".into()),
    ] {
        map.insert(key.into(), value);
    }
    properties::write_properties(dir, &map).unwrap();

    let manager = ProcessManager::within(records(), Arc::new(|_, _| {}));
    let arguments = Startup::default()
        .arguments(1536, 21, &jar_here.to_string_lossy())
        .unwrap();
    manager
        .start_with(1, dir, &jar_here, &java, &arguments)
        .unwrap();
    wait("ready", || manager.status(1).ready);
    let act = |action, value: &str| {
        let command = action_command(action, BOT, value, false).unwrap();
        manager.send_command(1, &command).unwrap();
    };
    let uuid = players::uuid_offline(BOT);
    let look = || {
        manager.save_now(1, SAVE).unwrap();
        playerdata::read(dir, &uuid).unwrap()
    };
    assert_eq!(look(), None);

    let playing = version == "1.21.1";
    let bot = playing.then(|| std::thread::spawn(move || join(port)));
    if playing {
        wait("joined", || {
            manager.status(1).players.contains(&BOT.to_string())
        });
        act(PlayerAction::Give, "minecraft:diamond_sword 1");
        act(PlayerAction::Give, "minecraft:stone 70");
        act(PlayerAction::Levels, "5");
        act(PlayerAction::GameMode, "creative");
        for command in [
            "item replace entity FogatBot armor.head with iron_helmet[damage=10,enchantments={levels:{protection:3}}]",
            "item replace entity FogatBot weapon.offhand with shield",
            "item replace entity FogatBot inventory.0 with bread 3",
            "item replace entity FogatBot enderchest.4 with shulker_box[container=[{slot:2,item:{id:\"minecraft:dirt\",count:7}}]]",
        ] {
            manager.send_command(1, command).unwrap();
        }
        let now = look().unwrap();
        assert_eq!((now.level, now.game_mode), (5, Some("creative")));
        assert_eq!(now.item_at("inventory", 0).unwrap().max_damage, Some(1561));
        assert_eq!(now.item_at("inventory", 1).unwrap().count, 64);
        assert_eq!(now.item_at("inventory", 9).unwrap().id, "minecraft:bread");
        let helmet = now.equipment.head.as_ref().unwrap();
        assert_eq!((helmet.damage, helmet.max_damage), (Some(10), Some(165)));
        assert_eq!(helmet.enchantments[0].level, 3);
        assert_eq!(
            now.equipment.offhand.as_ref().unwrap().id,
            "minecraft:shield"
        );
        let boxed = &now.item_at("ender", 4).unwrap().contents[0];
        assert_eq!((boxed.slot, boxed.count), (2, 7));

        for (place, slot) in [
            ("inventory", 1),
            ("inventory", 9),
            ("head", 0),
            ("offhand", 0),
            ("ender", 4),
        ] {
            assert!(look().unwrap().item_at(place, slot).is_some());
            let name = playerdata::slot_name(place, slot).unwrap();
            let command = empty_slot_command(BOT, &name, &version).unwrap();
            manager.send_command(1, &command).unwrap();
            assert!(
                look().unwrap().item_at(place, slot).is_none(),
                "{place} {slot}"
            );
        }
        act(PlayerAction::GameMode, "survival");
        // Someone who has just joined cannot be hurt for three seconds.
        std::thread::sleep(Duration::from_secs(4));
        manager.send_command(1, "damage FogatBot 9").unwrap();
        assert_eq!(look().unwrap().health, 11.0);
        act(PlayerAction::Heal, "");
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(look().unwrap().health, 20.0);
        act(PlayerAction::Feed, "");
        act(PlayerAction::Message, "hello");
        act(PlayerAction::Clear, "");
        assert!(look().unwrap().inventory.is_empty());
        act(PlayerAction::Kill, "");
        assert_eq!(look().unwrap().deeds.unwrap().deaths, 1);
        // A ban throws them out and is on the list until lifted.
        let ban =
            players::live_command(PlayerList::BannedPlayers, true, BOT, Some("test")).unwrap();
        manager.send_command(1, &ban).unwrap();
        wait("thrown out", || manager.status(1).players.is_empty());
        assert!(bot.unwrap().join().unwrap().is_err());
        wait("banned", || {
            players::known_players(dir, &[])
                .iter()
                .any(|p| p.banned && p.ban_reason.as_deref() == Some("test"))
        });
    } else {
        // Nobody is there, but each command has to be one the game knows.
        let slot = empty_slot_command(BOT, "enderchest.4", &version).unwrap();
        manager.send_command(1, &slot).unwrap();
        for (action, value) in [
            (PlayerAction::Kick, "x"),
            (PlayerAction::Message, "x"),
            (PlayerAction::GameMode, "survival"),
            (PlayerAction::BanIp, "x"),
            (PlayerAction::Teleport, "Steve"),
            (PlayerAction::Heal, ""),
            (PlayerAction::Feed, ""),
            (PlayerAction::Clear, ""),
            (PlayerAction::Kill, ""),
            (PlayerAction::Give, "minecraft:stone 64"),
            (PlayerAction::Levels, "-3"),
        ] {
            act(action, value);
        }
        manager.save_now(1, SAVE).unwrap();
    }
    let said: Vec<String> = manager.history(1).into_iter().map(|l| l.text).collect();
    for wrong in ["Unknown", "Incorrect argument", "<--[HERE]", "Expected"] {
        assert!(
            !said.iter().any(|l| l.contains(wrong)),
            "{wrong}: {said:#?}"
        );
    }
    if !playing {
        let nobody = said.iter().filter(|l| {
            l.contains("No player was found")
                || l.contains("No entity was found")
                || l.contains("Invalid IP")
        });
        assert_eq!(nobody.count(), 12, "{said:#?}");
    }
    assert!(manager.stop(1, Duration::from_secs(60)).unwrap());
}

/// The save of a real player, only read.
#[test]
#[ignore = "needs a real server where someone has played"]
fn a_real_save_is_read() {
    let source = PathBuf::from(std::env::var_os("FOGAT_TEST_SERVER").unwrap());
    let known = players::known_players(&source, &[]);
    let states: Vec<_> = known
        .iter()
        .filter_map(|p| playerdata::read(&source, p.uuid.as_deref()?).unwrap())
        .collect();
    assert!(!states.is_empty());
    for state in states {
        assert!(state.health > 0.0 && state.game_mode.is_some() && state.position.is_some());
        println!("{} items, {:?}", state.inventory.len(), state.deeds);
    }
}

/// Where the running servers of this test are noted down.
fn records() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("fogat-real-players-{}", std::process::id()))
}
