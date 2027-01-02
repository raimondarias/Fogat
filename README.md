<h1 align="center"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/hero.webp"><img src="docs/readme/hero-live.webp" width="100%" alt="Fogat: Minecraft servers on your PC. And on your phone."></picture></h1>
<p align="center"><a href="https://github.com/raimondarias/fogat/releases/latest"><img src="docs/readme/b-download.webp" width="25%" alt="Download"></a><a href="https://fogat.xero.lol"><img src="docs/readme/b-website.webp" width="25%" alt="Website"></a><a href="https://fogat.xero.lol/docs/"><img src="docs/readme/b-docs.webp" width="25%" alt="Docs"></a><a href="https://discord.gg/wvy2PUTrUj"><img src="docs/readme/b-discord.webp" width="25%" alt="Discord"></a></p>
<p align="center">Create and manage Minecraft servers on your own computer or Android phone.<br>Free and open source, by <a href="https://www.xerohost.net">XeroHost</a>.</p>

https://github.com/user-attachments/assets/9358c621-5c93-483f-a70a-c87d8884577a

<p align="center"><a href="https://youtu.be/fJLvh1xHWJw">Watch it on YouTube</a></p>

<p align="center"><a href="https://www.youtube.com/watch?v=KR3UAmg7hW8"><img src="site/assets/trailer-still.jpg" width="640" alt="Trailer of Fogat 0.7.0: your phone is now a server"></a></p>
<p align="center"><a href="https://www.youtube.com/watch?v=KR3UAmg7hW8">Watch the 0.7.0 trailer on YouTube</a></p>

> **Beta.** Keep copies of the worlds you care about, and tell us what goes wrong in
> [Issues](https://github.com/raimondarias/Fogat/issues).

## What it does

<p align="center"><a href="https://fogat.xero.lol/docs/#phone-app"><img src="docs/readme/phone.webp" width="60%" alt="Your phone is the server: an Android phone, no PC, Java or Bedrock"></a><a href="https://fogat.xero.lol/docs/#playing-with-friends"><img src="docs/readme/crossplay.webp" width="40%" alt="Play together: Java and Bedrock players in the same world"></a><a href="https://fogat.xero.lol/docs/#playing-with-friends"><img src="docs/readme/link.webp" width="40%" alt="One link and your friends are in, with no ports to open"></a><a href="https://fogat.xero.lol/docs/#engines"><img src="docs/readme/software.webp" width="60%" alt="18 kinds of server, downloaded and set up for you"></a><a href="https://fogat.xero.lol/docs/#mods-plugins-modpacks"><img src="docs/readme/plugins.webp" width="60%" alt="Plugins, mods and modpacks: find them, install them, keep them up to date"></a><a href="https://fogat.xero.lol/docs/#playing-with-friends"><img src="docs/readme/map.webp" width="40%" alt="A live map of your world in the browser"></a><a href="https://fogat.xero.lol"><img src="docs/readme/languages.webp" width="40%" alt="23 languages"></a><a href="https://fogat.xero.lol/docs/#startup-metrics"><img src="docs/readme/metrics.webp" width="60%" alt="See it all: processor, memory, players and what slows it down"></a></p>

<details>
<summary><b>Everything it does</b></summary>

- **Java and Bedrock servers:** Paper, Purpur, Leaf, Spigot, Folia (experimental), Arclight (experimental), Sponge (experimental), Vanilla, Fabric, Quilt, Forge, NeoForge, the official Bedrock server in any recent version (on a Mac too), Endstone, Altay, Chorus (experimental), Soulshale (experimental) and Horizon (experimental). Java is installed for you, and you can also bring your own `server.jar`.
- **Crossplay:** Java and Bedrock players on the same server, with Geyser set up for you.
- **Mods, plugins, modpacks, worlds, data packs and add-ons** from Modrinth and CurseForge, and plugins for Endstone and Altay. After an update, Fogat checks that the server still opens and undoes what breaks it.
- **Players:** who is on, what they carry, bans, whitelist and operators.
- **Worlds, files, game rules and properties**, with an editor for every settings file.
- **Backups and scheduled tasks.**
- **A public address** under `xero.lol`, or through playit.gg, without opening ports.
- **Invitations:** a page of your own design where friends get the address, the version and the mods.
- **Access for other people** to a single server, with a link that works once and only what you allow.
- **Your phone as a remote control**, end-to-end encrypted. Your computer checks every permission.
- **Servers on the phone itself**, with the Android app.
- **Crashes explained**, with a button that fixes the usual ones.
- **Guided 3-minute onboarding**.
- **Streamer mode** that hides addresses, paths and accounts on screen.
- **23 languages.**

</details>

## Install

Download it from [Releases](https://github.com/raimondarias/Fogat/releases). Fogat then keeps itself up to date.

| System | File | First time |
|---|---|---|
| Windows 10 and 11 | `windows_x64-setup.exe` | Not signed with a certificate yet: in the SmartScreen notice, *More info* and *Run anyway*. |
| macOS (Apple silicon and Intel) | `macos_universal.dmg` | Not notarised yet: open it once, then *System Settings → Privacy & Security → Open Anyway*. |
| Debian, Ubuntu | `linux_amd64.deb` | |
| Fedora, openSUSE | `linux_x86_64.rpm` | |
| Other Linux | `linux_x86_64.AppImage` | Make it executable. |
| Android 9 or newer, 64-bit | `android.apk` | Allow your browser to install apps. |
| iPhone and iPad | `ios_unsigned.ipa` | Unsigned: it needs a tool that signs it with your own Apple account. Without it, open [app.xero.lol](https://app.xero.lol) and add it to the home screen, which also gives notifications. |

`SHA256SUMS.txt` has the hash of every file.

## Community

<p align="center"><a href="https://discord.gg/wvy2PUTrUj"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/community.webp"><img src="docs/readme/community-live.webp" width="100%" alt="Come sit by the fire: join the XeroHost community on Discord"></picture></a></p>

## Build it

You need [Rust](https://rustup.rs), Node 22 and [what Tauri needs](https://tauri.app/start/prerequisites/).

```sh
npm ci
npm run dev                          # open it
npm --prefix apps/desktop run build  # make the installers
npm run test:core
```

| Folder | |
|---|---|
| `apps/desktop`, `apps/desktop-frontend` | The app: Tauri, and its interface in Vue |
| `apps/mobile`, `apps/phone`, `apps/ios` | The phone app, and what wraps it on each system |
| `crates/fogat-core` | Everything about servers; it does not depend on Tauri |
| `crates/fogat-tunnel`, `crates/fogat-protocol`, `crates/fogat-remote` | Public addresses and remote control |

## Licence

[GPL-3.0](LICENSE). It includes the work of others: see [THIRD-PARTY.md](THIRD-PARTY.md).

Fogat is not an official Minecraft product. It is not approved by or associated with Mojang or Microsoft.
