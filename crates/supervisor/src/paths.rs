//! Where a session's files live under the data directory.
//!
//! `profiles/<id>/` (Chrome user-data-dir), `run/<id>.lock` (supervisor lock),
//! `run/<id>.sock` (control socket), `run/mcp-<id>.lock` (scoped MCP server), `run/shots/`.

use anyhow::{Result, bail};
use keyharbor_domain::SessionId;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn profile_dir(data: &Path, id: &SessionId) -> PathBuf {
    data.join("profiles").join(id.to_string())
}
pub fn run_dir(data: &Path) -> PathBuf {
    data.join("run")
}
pub fn lock_path(data: &Path, id: &SessionId) -> PathBuf {
    run_dir(data).join(format!("{id}.lock"))
}
pub fn mcp_lock_path(data: &Path, id: &SessionId) -> PathBuf {
    run_dir(data).join(format!("mcp-{id}.lock"))
}
pub fn socket_path(data: &Path, id: &SessionId) -> PathBuf {
    run_dir(data).join(format!("{id}.sock"))
}
/// The socket an ego lite relay connects to, and where its error output goes (ADR-0018).
pub fn ego_socket_path(data: &Path, id: &SessionId) -> PathBuf {
    run_dir(data).join(format!("{id}.ego"))
}
pub fn ego_log_path(data: &Path, id: &SessionId) -> PathBuf {
    run_dir(data).join(format!("{id}.ego.log"))
}
pub fn shots_dir(data: &Path) -> PathBuf {
    run_dir(data).join("shots")
}

/// Creates `path` as a 0700 directory, or accepts an existing real directory, closing it to
/// group and others if it was open to them. A symbolic link or a file in its place is an
/// error, and nothing is replaced.
pub fn private_dir(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(path) {
        Ok(()) => (),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(error) => return Err(error.into()),
    }
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() {
        bail!(
            "{} must be a directory and not a symbolic link",
            path.display()
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}

/// Unix socket addresses are limited to 104 bytes on macOS (108 on Linux), terminator included.
pub const MAX_SOCKET_PATH: usize = 103;

/// Fails when this session's control socket path would not fit in a socket address.
pub fn check_socket_path(data: &Path, id: &SessionId) -> Result<()> {
    let length = socket_path(data, id).as_os_str().len();
    if length > MAX_SOCKET_PATH {
        bail!(
            "data directory path is too long for a socket ({length} > {MAX_SOCKET_PATH} bytes); use a shorter --data-dir"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_and_private_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let id = keyharbor_crypto::random::id::<SessionId>();
        assert_eq!(
            socket_path(tmp.path(), &id),
            tmp.path().join("run").join(format!("{id}.sock"))
        );
        let dir = tmp.path().join("p");
        private_dir(&dir).unwrap();
        private_dir(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
                0o700
            );
            // A directory someone opened up is closed again.
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
            private_dir(&dir).unwrap();
            assert_eq!(
                fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
                0o700
            );
            let link = tmp.path().join("link");
            std::os::unix::fs::symlink(&dir, &link).unwrap();
            assert!(private_dir(&link).is_err());
        }
        fs::write(tmp.path().join("file"), "x").unwrap();
        assert!(private_dir(&tmp.path().join("file")).is_err());
    }
}
