//! Which subdomains of xero.lol a server may use.

pub const DOMAIN: &str = "xero.lol";
/// Public addresses a PC without an account can have.
pub const PER_DEVICE: usize = 3;
/// The ones an account can have, between all its devices.
pub const PER_ACCOUNT: usize = 6;
pub const SHORTEST: usize = 3;
pub const LONGEST: usize = 24;

const RESERVED: &[&str] = &[
    "www",
    "admin",
    "administrator",
    "api",
    "auth",
    "app",
    "account",
    "billing",
    "blog",
    "cdn",
    "dallas",
    "dal",
    "dev",
    "docs",
    "edge",
    "fogat",
    "ftp",
    "gru",
    "help",
    "imap",
    "invite",
    "join",
    "login",
    "mail",
    "mia",
    "miami",
    "minecraft",
    "mojang",
    "microsoft",
    "node",
    "ns1",
    "ns2",
    "orbiont",
    "panel",
    "pay",
    "pop",
    "relay",
    "root",
    "sao",
    "saopaulo",
    "sao-paulo",
    "security",
    "smtp",
    "staff",
    "staging",
    "status",
    "store",
    "support",
    "test",
    "xero",
    "xerohost",
    "xbox",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Length,
    Characters,
    Reserved,
}

/// What the person typed, as it will be used.
pub fn tidy(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

pub fn check(name: &str) -> Result<(), Problem> {
    if !(SHORTEST..=LONGEST).contains(&name.len()) {
        return Err(Problem::Length);
    }
    let letters = name
        .bytes()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    // "--" would allow names such as xn--..., which browsers and games show as other letters
    if !letters || name.starts_with('-') || name.ends_with('-') || name.contains("--") {
        return Err(Problem::Characters);
    }
    if RESERVED.contains(&name) || name.starts_with("xerohost") {
        return Err(Problem::Reserved);
    }
    Ok(())
}

/// "Mine.Xero.LOL.:19132" -> "mine". Nothing when it is another domain or a deeper name.
pub fn from_host(host: &str) -> Option<String> {
    let host = match host.rsplit_once(':') {
        Some((h, port)) if port.bytes().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let name = host.strip_suffix(DOMAIN)?.strip_suffix('.')?;
    check(name).ok().map(|_| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_free_names_pass() {
        for ok in ["mis-amigos", "abc", "server1"] {
            assert_eq!(check(ok), Ok(()), "{ok}");
        }
        assert_eq!(check("ab"), Err(Problem::Length));
        assert_eq!(check(&"a".repeat(25)), Err(Problem::Length));
        for bad in [
            "con espacio",
            "-abc",
            "abc-",
            "xn--abc",
            "ñandu",
            "a.b.c",
            "ABC",
        ] {
            assert_eq!(check(bad), Err(Problem::Characters), "{bad}");
        }
        for taken in ["admin", "xerohost", "xerohost-soporte", "mia"] {
            assert_eq!(check(taken), Err(Problem::Reserved), "{taken}");
        }
    }

    #[test]
    fn hosts_are_read_as_players_type_them() {
        assert_eq!(from_host("Mine.Xero.LOL.:19132").as_deref(), Some("mine"));
        assert_eq!(from_host("mine.xero.lol").as_deref(), Some("mine"));
        for other in [
            "xero.lol",
            "a.mine.xero.lol",
            "mine.xero.lol.evil.com",
            "minexero.lol",
            "143.20.0.1",
            "",
        ] {
            assert_eq!(from_host(other), None, "{other}");
        }
    }
}
