//! Cullinator core: owns all state and file access. Front ends (Tauri app, HTTP server, CLI)
//! talk to it only through `api::Core`.
pub mod agent;
pub mod analysis;
pub mod api;
pub mod assistant;
pub mod cache;
pub mod clip;
pub mod develop;
pub mod edit;
pub mod editing;
pub mod events;
pub mod decode;
pub mod exif;
pub(crate) mod helper_io;
pub mod formats;
pub mod help;
pub mod imaging;
pub mod import;
pub mod organize;
pub mod media_time;
pub mod model;
pub mod moves;
pub mod paths;
pub mod plugins;
pub mod preview;
pub mod scan;
pub mod settings;
pub mod shoot;
pub mod state;
pub mod xmp;

pub use api::{Core, Request};
pub use events::Event;
pub use model::{Counts, Filter, Item, Mark, Meta, Sort};
