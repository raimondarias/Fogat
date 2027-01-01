//! Controlling Fogat from a phone. Everything between both is encrypted end to
//! end with the Noise protocol; the relay in the middle only moves bytes.

#[cfg(feature = "pc")]
pub mod far;
pub mod invite;
#[cfg(feature = "pc")]
pub mod line;
pub mod messages;
pub mod noise;
#[cfg(feature = "pc")]
pub mod pc;
#[cfg(feature = "pc")]
pub mod push;
