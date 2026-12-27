//! The paths of the files a drawing links, as the exchange formats write them.

/// `path` with `/` between its parts where it is relative: `..\images\logo.png` is the file that a
/// Kition drawing calls `../images/logo.png`, and it is asked for by that name before a save as after
/// one. This is the one place where that is done: a path with a backslash from anywhere else is refused.
/// The path of a place on another computer (`C:\…`, `\\server\…`, a URL) is nobody's to ask for, and
/// stays as it is written, to go back into such a file.
pub(crate) fn read_link_path(path: String) -> String {
    if path.starts_with(['\\', '/']) || path.contains(':') { path } else { path.replace('\\', "/") }
}
