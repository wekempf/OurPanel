//! OurPanel application composition and boundary adapters.

pub mod adapters;
pub mod application;
pub mod calendar;
mod decorations;
pub mod identity;
pub mod password;
pub mod session;
pub mod tasks;
pub mod telemetry;

#[cfg(test)]
#[path = "../tests/support/mod.rs"]
mod tests;
