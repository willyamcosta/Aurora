//! Which copy of Aurora receives links, and how later launches reach it.
//!
//! The copy holding the instance lock listens, and only that copy. The lock
//! is taken before the window opens, so two quick launches can't both start.
//! On Unix the socket sits in the user's runtime folder (`XDG_RUNTIME_DIR`,
//! shared with Steam's bubblewrap environment) when that folder is this
//! user's and private, else in the private config folder, so no other user
//! can reach or take it. The listener writes where it is into the config
//! folder, so a launch with a different environment still finds it.
//! Windows uses a localhost port.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[cfg(unix)]
pub(super) type Listener = std::os::unix::net::UnixListener;
#[cfg(unix)]
pub(super) type Conn = std::os::unix::net::UnixStream;
#[cfg(not(unix))]
pub(super) type Listener = std::net::TcpListener;
#[cfg(not(unix))]
pub(super) type Conn = std::net::TcpStream;

#[cfg(not(unix))]
const PORT: u16 = 47_630;

/// The instance lock, held until this copy exits.
static OWNER: OnceLock<File> = OnceLock::new();

/// Become the copy that receives links. False when another copy is it.
pub fn claim() -> bool {
    OWNER.get().is_some() || claim_at(&client::store::config_dir()).is_some_and(|f| OWNER.set(f).is_ok())
}

pub(super) fn is_owner() -> bool {
    OWNER.get().is_some()
}

pub(super) fn claim_at(config_dir: &Path) -> Option<File> {
    super::ensure_private_dir(config_dir).ok()?;
    let file = OpenOptions::new().create(true).truncate(false).write(true).open(config_dir.join("instance.lock")).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

pub(super) fn connect() -> std::io::Result<Conn> {
    connect_at(&published_endpoint(&client::store::config_dir())?)
}

pub(super) fn bind() -> Option<Listener> {
    let config_dir = client::store::config_dir();
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| private_to_me(p));
    let path = socket_path(&config_dir, runtime.as_deref());
    let listener = bind_at(&path)?;
    publish_endpoint(&config_dir, &path).map_err(|e| tracing::warn!("links listener disabled: {e}")).ok()?;
    Some(listener)
}

const ENDPOINT_FILE: &str = "links.endpoint";

/// Where the listening copy is, written into the private config folder.
pub(super) fn publish_endpoint(config_dir: &Path, socket: &Path) -> std::io::Result<()> {
    super::ensure_private_dir(config_dir)?;
    let socket = socket.to_str().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "socket path isn't UTF-8"))?;
    std::fs::write(config_dir.join(ENDPOINT_FILE), socket)
}

pub(super) fn published_endpoint(config_dir: &Path) -> std::io::Result<PathBuf> {
    let path = PathBuf::from(std::fs::read_to_string(config_dir.join(ENDPOINT_FILE))?);
    if !path.is_absolute() || !path.parent().is_some_and(private_to_me) {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "links socket folder isn't private"));
    }
    Ok(path)
}

/// A folder only this user owns and can open: a shared runtime folder
/// would let another user take the socket and receive the token.
#[cfg(unix)]
pub(super) fn private_to_me(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: getuid has no preconditions and can't fail.
    let me = unsafe { libc::getuid() };
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && m.uid() == me && m.mode() & 0o077 == 0)
}

#[cfg(not(unix))]
pub(super) fn private_to_me(_dir: &Path) -> bool {
    true
}

/// One socket per config folder, so a second Aurora with its own config
/// (another user, `XDG_CONFIG_HOME`) never meets this one.
pub(super) fn socket_path(config_dir: &Path, runtime_dir: Option<&Path>) -> PathBuf {
    match runtime_dir {
        Some(dir) => dir.join("aurora").join(format!("links-{:016x}.sock", fnv1a(config_dir.as_os_str().as_encoded_bytes()))),
        None => config_dir.join("links.sock"),
    }
}

/// Stable across builds, unlike std's hasher, so an updated Aurora still
/// finds the copy that's already running.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3))
}

#[cfg(unix)]
pub(super) fn connect_at(path: &Path) -> std::io::Result<Conn> {
    Conn::connect(path)
}

/// Only the lock holder binds, so replacing a socket file a crashed copy
/// left behind can't race another launch.
#[cfg(unix)]
pub(super) fn bind_at(path: &Path) -> Option<Listener> {
    use std::os::unix::fs::FileTypeExt;
    super::ensure_private_dir(path.parent()?).ok()?;
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket()) {
        let _ = std::fs::remove_file(path);
    }
    Listener::bind(path).map_err(|e| tracing::warn!("links listener disabled: {e}")).ok()
}

#[cfg(not(unix))]
pub(super) fn connect_at(_path: &Path) -> std::io::Result<Conn> {
    Conn::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], PORT)), super::FORWARD_TIMEOUT)
}

#[cfg(not(unix))]
pub(super) fn bind_at(_path: &Path) -> Option<Listener> {
    Listener::bind(("127.0.0.1", PORT)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sir-instance-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Two quick launches: only one may become the copy that receives links.
    #[test]
    fn only_one_copy_claims_the_instance() {
        let dir = temp_dir("claim");
        let first = claim_at(&dir).expect("first claim");
        assert!(claim_at(&dir).is_none(), "a second copy must not claim it too");
        drop(first);
        assert!(claim_at(&dir).is_some(), "a copy that quit (or crashed) releases it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Socket paths are limited to about 100 bytes: a long config folder
    /// must still give a short socket in the runtime folder, and different
    /// config folders different sockets.
    #[test]
    fn the_socket_lives_in_the_runtime_folder_per_config() {
        let runtime = Path::new("/run/user/1000");
        let long = PathBuf::from(format!("/home/someone/{}/aurora", "deep/".repeat(30)));
        let path = socket_path(&long, Some(runtime));
        assert!(path.starts_with(runtime.join("aurora")) && path.as_os_str().len() < 100, "{}", path.display());
        assert_ne!(path, socket_path(Path::new("/home/other/.config/aurora"), Some(runtime)));
        assert_eq!(socket_path(&long, None), long.join("links.sock"));
    }

    #[cfg(unix)]
    #[test]
    fn a_running_copy_gets_the_link_and_its_folder_stays_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("link");
        let path = socket_path(&dir.join("cfg"), Some(&dir.join("run")));
        let listener = bind_at(&path).expect("listen");
        let mode = std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "other users must not reach the socket");
        let token_file = dir.join("links.token");
        let token = super::super::generate_token();
        super::super::write_token_file(&token_file, &token).unwrap();
        let server = std::thread::spawn(move || listener.incoming().flatten().find_map(|s| super::super::accept_one(s, &token)));
        let link = "steam://rungameid/570";
        assert!(super::super::forward_with(|| connect_at(&path), &token_file, link, None));
        assert_eq!(server.join().unwrap().map(|r| r.arg).as_deref(), Some(link));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A crash leaves the socket file behind; the next lock holder listens.
    #[cfg(unix)]
    #[test]
    fn a_stale_socket_is_replaced() {
        let dir = temp_dir("stale");
        let path = socket_path(&dir.join("cfg"), Some(&dir.join("run")));
        drop(bind_at(&path).expect("first bind"));
        assert!(path.exists());
        assert!(bind_at(&path).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(all(test, unix))]
mod endpoint_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sir-endpoint-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The listener had XDG_RUNTIME_DIR and the new launch doesn't (or has
    /// another): it still finds the socket through the config folder.
    #[test]
    fn a_launch_with_another_environment_finds_the_running_copy() {
        let dir = temp_dir("env");
        let config = dir.join("cfg");
        let socket = socket_path(&config, Some(&dir.join("run")));
        let _listener = bind_at(&socket).expect("listen");
        publish_endpoint(&config, &socket).unwrap();
        assert_eq!(published_endpoint(&config).unwrap(), socket);
        assert!(connect_at(&published_endpoint(&config).unwrap()).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A runtime folder other users can open would hand them the token.
    #[test]
    fn a_folder_others_can_open_is_not_private() {
        let dir = temp_dir("shared");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(!private_to_me(&dir));
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(private_to_me(&dir));

        let config = dir.join("cfg");
        let shared = dir.join("shared-run");
        std::fs::create_dir_all(&shared).unwrap();
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o777)).unwrap();
        publish_endpoint(&config, &shared.join("links.sock")).unwrap();
        assert!(published_endpoint(&config).is_err(), "a socket in a shared folder is never used");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
