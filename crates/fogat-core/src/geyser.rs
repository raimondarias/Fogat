//! Geyser lets Bedrock players into a Java server.
use std::path::Path;

/// The port where Geyser waits for Bedrock players, when the server has it.
pub fn bedrock_port(server_dir: &Path) -> Option<u16> {
    let found = ["plugins", "config"].iter().find_map(|parent| {
        let entries = std::fs::read_dir(server_dir.join(parent)).ok()?;
        entries.flatten().find_map(|e| {
            let named = e.file_name().to_string_lossy().starts_with("Geyser-");
            named.then(|| std::fs::read_to_string(e.path().join("config.yml")).ok())?
        })
    })?;
    port_in(&found)
}

/// `port` inside the `bedrock` block. With the Java server's own port Geyser
/// cannot listen for the current game versions, so there is none to offer.
fn port_in(config: &str) -> Option<u16> {
    let block = || {
        config
            .lines()
            .skip_while(|l| l.trim_end() != "bedrock:")
            .skip(1)
            .take_while(|l| l.is_empty() || l.starts_with([' ', '#']))
    };
    let depth = block().find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))?;
    let depth = depth.len() - depth.trim_start().len();
    let value = |key: &str| {
        block().find_map(|l| {
            let (indent, text) = l.split_at_checked(depth)?;
            let text = indent
                .trim()
                .is_empty()
                .then_some(text)?
                .strip_prefix(key)?;
            Some(text.strip_prefix(':')?.split('#').next()?.trim())
        })
    };
    if value("clone-remote-port") == Some("true") {
        return None;
    }
    value("port")?.parse().ok().filter(|p| *p > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_port_among_others() {
        let config = "# Port\nbedrock:\n  # The port\n  address: 0.0.0.0\n\n  port: 19133 # mine\n  signaling:\n    port: 1\njava:\n  port: 25565\n";
        assert_eq!(port_in(config), Some(19133));
        assert_eq!(
            port_in(&config.replace("  address: 0.0.0.0", "  clone-remote-port: true")),
            None
        );
        assert_eq!(port_in("java:\n  port: 25565\n"), None);
        assert_eq!(port_in("bedrock:\n"), None);
    }
}
