use std::path::PathBuf;

/// A program or library that comes with the app. It lies beside it. A Linux package keeps such things in
/// `lib/scoutvision` instead, because everything beside the app there is a command for everybody.
pub fn brought(name: &str) -> Option<PathBuf> {
    let app = std::env::current_exe().ok()?;
    let folder = app.parent()?;
    [folder.join(name), folder.join("../lib/scoutvision").join(name)].into_iter().find(|path| path.is_file())
}
