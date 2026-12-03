use crate::Vector;
use crate::window::{Icon, Id};

/// Configuration for an application-initiated drag-and-drop session.
#[derive(Debug, Clone)]
pub struct Drag {
    /// MIME type advertised for the dragged payload (for example,
    /// `"application/x-my-app-panel"`).
    pub mime: String,
    /// Raw payload bytes delivered to the drop target.
    pub data: Vec<u8>,
    /// Optional drag icon displayed near the pointer when no toplevel window
    /// is attached to the drag.
    pub icon: Option<Icon>,
    /// Optional `(window_id, offset)` attaching an existing toplevel window to
    /// the drag when the compositor supports `xdg-toplevel-drag-v1`.
    ///
    /// The offset specifies the pointer offset in logical pixels from the
    /// top-left corner of the attached window.
    pub toplevel: Option<(Id, Vector)>,
}

/// The outcome of a drag-and-drop session started via `window::start_drag`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragOutcome {
    /// The drag completed with a drop on an accepting target or placed toplevel.
    Dropped,
    /// The drag was cancelled (for example, via Escape or dropping outside any
    /// accepting target).
    Cancelled,
    /// The current platform or backend does not support application-initiated
    /// drag-and-drop sessions.
    Unsupported,
}
