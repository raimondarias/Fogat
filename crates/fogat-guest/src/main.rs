//! The first and only program of a small Linux without network: it prepares
//! what Mojang's Bedrock server needs, starts it and joins it with Fogat
//! through the direct channel (vsock) between a virtual machine and its host.
//! Built with scripts/build-guest.mjs; it does nothing outside Linux.

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod dns;
#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
fn main() {
    linux::main();
}

#[cfg(not(target_os = "linux"))]
fn main() {}
