//! Peta zoom: dari [`crate::model::Model`] ke kotak dan garis yang siap digambar.
//!
//! Lifting dan aggregasi relasi (SPEC §10), lifting flow (§12), layout otomatis,
//! dan bentuk garis panah dipakai bersama oleh viewer web dan editor.
//! Crate ini tidak menggambar apa pun, jadi bisa dipakai oleh tampilan mana saja.

pub mod geometry;
pub mod layout;
pub mod projection;
pub mod scene;
pub mod tree;
pub mod zoom;

pub use geometry::{Curve, Geometry, Pt, geometry};
pub use layout::{Layout, MapBox, layout};
pub use projection::{Badge, MapProjection, ProjectedRoute, project_map};
pub use scene::{BoxKind, Scene, SceneBox, SceneEdge, scene};
pub use tree::{FlowStep, LEVELS, Level, LiftedEdge, Tree};
pub use zoom::ZoomLayout;
