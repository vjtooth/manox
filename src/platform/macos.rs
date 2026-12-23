/// macOS binaries keep their terminal's stdout, so there is nothing to attach.
pub fn attach_parent_console() {}

/// The caller kills its direct child; process-group kill arrives with the workers (M2) and is run in M4.
pub fn kill_process_tree(_pid: u32) {}
