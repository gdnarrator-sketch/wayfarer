//! Wayfarer, a calm and private web browser. `view` draws every part of the window and works on any
//! system; `win` puts it on Windows, with pages drawn by the WebView2 engine Windows keeps up to date.
pub mod art;
pub mod bring;
pub mod gfx;
pub mod model;
pub mod record;
pub mod ui;
pub mod view;
#[cfg(windows)]
pub mod win;
pub mod ads;
pub mod update;
