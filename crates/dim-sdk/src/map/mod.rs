//! Peta zoom: dari [`crate::model::Model`] ke kotak dan garis yang siap digambar.
//!
//! Lifting dan aggregasi relasi (SPEC §14), lifting flow bercabang (§12.4), tampilan dari `style` (§5.6),
//! layout otomatis, bentuk garis panah,
//! keadaan tampilan ([`view`](mod@view)), teks untuk pengguna ([`text`]), dan isi panel samping ([`inspect`])
//! dipakai bersama oleh viewer web dan editor. Modul ini tidak menggambar apa pun, jadi bisa dipakai
//! oleh tampilan mana saja.

pub mod deployment;
pub mod geometry;
pub mod inspect;
pub mod layout;
pub mod projection;
pub mod scene;
pub mod style;
pub mod text;
pub mod tree;
pub mod view;
pub mod zoom;

pub use deployment::{DeploymentBox, DeploymentMap, DeploymentProjection, DeploymentRoute};
pub use geometry::{Curve, Geometry, Pt, geometry};
pub use layout::{Layout, MapBox, layout};
pub use projection::{Badge, MapProjection, ProjectedRoute, project_map, project_map_at_zoom};
pub use scene::{BoxKind, SceneBox, scene_boxes};
pub use style::{Appearance, appearance};
pub use tree::{
    LEVELS, Level, LiftedBlock, LiftedBranch, LiftedData, LiftedEdge, LiftedItem, LiftedStep, StepPart, Tree,
    focus_ids, within,
};
pub use view::{MapView, MapViewModel, view};
pub use zoom::ZoomLayout;
