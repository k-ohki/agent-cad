//! フィーチャーの種類ごとの実装。

mod dressup;
mod external;
mod hole;
mod imported;
mod path;
mod pattern;
mod reference;
mod shaped;
mod sketch;
mod solid;

pub use dressup::{ChamferFeature, FilletFeature, ShellFeature};
pub use external::{external_geometry, renamed_edge, ExternalRef};
pub use hole::{HoleEnd, HoleFeature};
pub use imported::ImportFeature;
pub use pattern::{CircularPatternFeature, LinearPatternFeature, MirrorFeature};
pub use reference::PlaneFeature;
pub use shaped::{DraftFeature, LoftFeature, RibFeature};
pub use sketch::{projected_edge, SketchFeature};
pub use solid::{End, ExtrudeFeature, RevolveFeature, SweepFeature, ENDS};
