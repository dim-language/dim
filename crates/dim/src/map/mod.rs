//! Peta zoom: dari [`crate::model::Model`] ke kotak dan garis yang siap digambar.
//!
//! Lifting dan aggregasi relasi (SPEC §10), lifting flow (§12), layout otomatis, bentuk garis panah,
//! keadaan tampilan ([`view`]), teks untuk pengguna ([`text`]), dan isi panel samping ([`inspect`])
//! dipakai bersama oleh viewer web dan editor. Modul ini tidak menggambar apa pun, jadi bisa dipakai
//! oleh tampilan mana saja.

pub mod geometry;
pub mod inspect;
pub mod layout;
pub mod projection;
pub mod scene;
pub mod text;
pub mod tree;
pub mod view;
pub mod zoom;

pub use geometry::{Curve, Geometry, Pt, geometry};
pub use layout::{Layout, MapBox, layout};
pub use projection::{Badge, MapProjection, ProjectedRoute, project_map};
pub use scene::{BoxKind, SceneBox, scene_boxes};
pub use tree::{FlowStep, LEVELS, Level, LiftedEdge, Tree, within};
pub use view::{MapView, MapViewModel, view};
pub use zoom::ZoomLayout;
