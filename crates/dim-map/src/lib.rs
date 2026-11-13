//! Peta zoom: dari [`dim::model::Model`] ke kotak dan garis yang siap digambar.
//!
//! Ini padanan Rust dari `packages/zoom-map` (TypeScript). Aturannya sama: lifting dan
//! aggregasi relasi (SPEC §10), lifting flow (§12), layout otomatis, dan bentuk garis panah.
//! Crate ini tidak menggambar apa pun, jadi bisa dipakai oleh tampilan mana saja.

pub mod geometry;
pub mod layout;
pub mod scene;
pub mod tree;

pub use geometry::{Curve, Geometry, Pt, geometry};
pub use layout::{Layout, MapBox, layout};
pub use scene::{BoxKind, Scene, SceneBox, SceneEdge, scene};
pub use tree::{FlowStep, LEVELS, Level, LiftedEdge, Tree};
