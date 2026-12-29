//! The code of all fuzz targets. See `fuzz/README.md`.

mod capi;
mod exercise;

pub use capi::capi;
pub use exercise::{aat, color, face, layout, outline, variations};
