//! Translate UI choices into the shared recording/preview configuration.
use crate::MainWindow;
pub(crate) fn config(ui: &MainWindow) -> fastrecorder_core::TextOverlay {
    fastrecorder_core::TextOverlay {
        enabled: ui.get_signature_enabled(),
        text: ui.get_signature_text().to_string(),
        position: ui.get_signature_position().clamp(0, 3) as u32,
        size: ui.get_signature_size().max(0) as u32,
        color: ui.get_signature_color().clamp(0, 2) as u32,
        background: ui.get_signature_background(),
    }
}
