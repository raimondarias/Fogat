//! That Linux alone, to try it without Fogat:
//!
//!   machine --fogat-linux <image> <server> <port> <memory in MB> <cores>
//!
//! It has to be signed with the entitlement com.apple.security.virtualization.
fn main() {
    fogat_linux::run_if_asked();
}
