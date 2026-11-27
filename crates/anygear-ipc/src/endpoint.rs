//! Where the service listens.
//!
//! Windows uses a named pipe; Linux and macOS use a Unix domain socket in a directory only the
//! current user can enter.

use std::io;

use interprocess::local_socket::Name;

/// The address of an AnyGear service: a pipe name on Windows, a socket path elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint(String);

impl Endpoint {
    /// The endpoint of the current user's service.
    ///
    /// On Unix this also creates the socket's directory, readable by the current user only.
    pub fn default_for_user() -> io::Result<Endpoint> {
        imp::default_for_user().map(Endpoint)
    }

    /// A throwaway endpoint for tests. Different `unique` values never collide.
    pub fn for_test(unique: &str) -> Endpoint {
        Endpoint(imp::for_test(&sanitise(unique)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name in the form the socket library wants.
    pub fn to_name(&self) -> io::Result<Name<'_>> {
        imp::to_name(&self.0)
    }
}

/// Keeps only characters that are safe in both pipe names and file names.
fn sanitise(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "user".to_string()
    } else {
        cleaned
    }
}

#[cfg(windows)]
mod imp {
    use std::io;

    use interprocess::local_socket::{GenericNamespaced, Name, ToNsName};

    pub fn default_for_user() -> io::Result<String> {
        let user = std::env::var("USERNAME").unwrap_or_default();
        Ok(format!("anygear-{}", super::sanitise(&user)))
    }

    pub fn for_test(unique: &str) -> String {
        format!("anygear-test-{unique}")
    }

    pub fn to_name(text: &str) -> io::Result<Name<'_>> {
        text.to_ns_name::<GenericNamespaced>()
    }
}

#[cfg(unix)]
mod imp {
    use std::fs;
    use std::io;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use interprocess::local_socket::{GenericFilePath, Name, ToFsName};

    fn home() -> io::Result<PathBuf> {
        std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))
    }

    fn socket_dir() -> io::Result<PathBuf> {
        if cfg!(target_os = "macos") {
            return Ok(home()?.join("Library/Application Support/AnyGear"));
        }
        match std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
            Some(runtime) => Ok(PathBuf::from(runtime).join("anygear")),
            None => Ok(home()?.join(".anygear")),
        }
    }

    pub fn default_for_user() -> io::Result<String> {
        let dir = socket_dir()?;
        fs::create_dir_all(&dir)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        Ok(dir.join("anygeard.sock").to_string_lossy().into_owned())
    }

    pub fn for_test(unique: &str) -> String {
        std::env::temp_dir()
            .join(format!("ag-{unique}.sock"))
            .to_string_lossy()
            .into_owned()
    }

    pub fn to_name(text: &str) -> io::Result<Name<'_>> {
        text.to_fs_name::<GenericFilePath>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_endpoints_differ_by_name() {
        assert_ne!(Endpoint::for_test("a"), Endpoint::for_test("b"));
    }

    #[test]
    fn unsafe_characters_are_replaced() {
        let endpoint = Endpoint::for_test("a b/c\\d");
        assert!(endpoint.as_str().ends_with("a_b_c_d") || endpoint.as_str().contains("a_b_c_d"));
    }

    #[test]
    fn default_endpoint_is_stable() {
        assert_eq!(
            Endpoint::default_for_user().unwrap(),
            Endpoint::default_for_user().unwrap()
        );
    }

    #[cfg(unix)]
    #[test]
    fn default_dir_is_user_only() {
        use std::os::unix::fs::PermissionsExt;
        let endpoint = Endpoint::default_for_user().unwrap();
        let dir = std::path::Path::new(endpoint.as_str()).parent().unwrap();
        let mode = std::fs::metadata(dir).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}
