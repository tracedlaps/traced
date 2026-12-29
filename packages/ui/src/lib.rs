//! UI both apps share: the map track editor, and the translations it and the app speak.

pub mod draft;
pub mod editor;
pub mod layout;
pub mod map;

/// Fluent translations, one per language; English has every key.
pub const EN: &str = include_str!("../i18n/en.ftl");
pub const PT: &str = include_str!("../i18n/pt.ftl");
