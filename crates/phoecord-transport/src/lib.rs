//! PhoeCord's config: `config.toml` and where it and the data folder live.
//!
//! This crate used to be the transport boundary between Discord's traffic and the plugin
//! chain; with the plugin system and the proxy gone, the config is what is left of it.

pub mod config;
