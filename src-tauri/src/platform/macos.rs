/// macOS binaries keep their terminal's stdout, so there is nothing to attach.
pub fn attach_parent_console() {}

/// macOS has no foreground lock to hand over; activation is handled by the app itself.
pub fn allow_foreground_handoff() {}
