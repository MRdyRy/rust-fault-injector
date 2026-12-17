//! REST control plane and process composition for the fault injector.

pub mod api;
pub mod config;

pub use api::{ControlState, SharedControlState, control_router};
