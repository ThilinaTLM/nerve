//! Viewing media: [`ZoomableMedia`], the pan/zoom canvas shared by image,
//! SVG and diagram views, and its pure [`pan_zoom`] math.

pub mod pan_zoom;
mod zoomable;

pub use zoomable::{MediaAction, Placement, ZoomableMedia};
