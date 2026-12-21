//! `plugin.json`: who the plugin is, what it does, and what it may reach.
//! The person approves the permissions before the plugin first runs, and
//! again when an update asks for more.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::PluginError;

/// The `patina:plugin` WIT package version this Patina runs.
pub const API_VERSION: &str = "0.1.0";
const MAX_ID_LENGTH: usize = 40;
const MAX_NAME_LENGTH: usize = 80;
const MAX_VERSION_LENGTH: usize = 40;
const MAX_DESCRIPTION_LENGTH: usize = 500;
const MAX_HOSTS: usize = 20;
const MAX_HOST_LENGTH: usize = 253;
const MAX_LABEL_LENGTH: usize = 63;
const MAX_SCHEMES: usize = 10;
const MAX_SCHEME_LENGTH: usize = 32;
const HTTPS_PORT: u16 = 443;
/// Schemes that run code, read local files or reach Windows tools: never
/// a launch target, whatever a plugin declares.
const FORBIDDEN_SCHEMES: &[&str] = &[
    "file",
    "javascript",
    "data",
    "vbscript",
    "about",
    "blob",
    "http",
    "smb",
    "ftp",
];
const FORBIDDEN_SCHEME_PREFIXES: &[&str] = &["ms-", "search"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginKind {
    LibrarySource,
    MetadataProvider,
}

impl PluginKind {
    pub const fn id(self) -> &'static str {
        match self {
            Self::LibrarySource => "library-source",
            Self::MetadataProvider => "metadata-provider",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Permissions {
    /// Hosts `host.fetch` may reach over HTTPS, exactly as written.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// URI schemes the plugin's games may be launched with.
    #[serde(default)]
    pub launch_schemes: Vec<String>,
}

impl Permissions {
    /// An HTTPS address on the default port of an allowed host.
    pub fn allows_url(&self, url: &Url) -> bool {
        url.scheme() == "https"
            && url.port_or_known_default() == Some(HTTPS_PORT)
            && url.username().is_empty()
            && url.password().is_none()
            && url
                .host_str()
                .is_some_and(|host| self.hosts.iter().any(|allowed| allowed == host))
    }

    pub fn allows_launch(&self, uri: &str) -> bool {
        Url::parse(uri).is_ok_and(|uri| {
            !is_forbidden_scheme(uri.scheme())
                && self
                    .launch_schemes
                    .iter()
                    .any(|scheme| scheme == uri.scheme())
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The `patina:plugin` version the plugin was built for.
    pub api: String,
    pub kind: PluginKind,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub permissions: Permissions,
}

fn is_forbidden_scheme(scheme: &str) -> bool {
    FORBIDDEN_SCHEMES.contains(&scheme)
        || FORBIDDEN_SCHEME_PREFIXES
            .iter()
            .any(|prefix| scheme.starts_with(prefix))
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LENGTH
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn is_valid_text(text: &str, max_length: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= max_length
        && !text.chars().any(char::is_control)
}

/// A DNS name in lowercase with at least one dot: no address, port or wildcard.
fn is_valid_host(host: &str) -> bool {
    host.len() <= MAX_HOST_LENGTH
        && host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= MAX_LABEL_LENGTH
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
        && !host
            .split('.')
            .all(|label| label.bytes().all(|byte| byte.is_ascii_digit()))
}

fn is_valid_scheme(scheme: &str) -> bool {
    let mut bytes = scheme.bytes();
    scheme.len() <= MAX_SCHEME_LENGTH
        && bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'+' | b'.' | b'-')
        })
        && !is_forbidden_scheme(scheme)
}

fn invalid(reason: impl Into<String>) -> PluginError {
    PluginError::InvalidManifest(reason.into())
}

/// Reads and checks `plugin.json`.
pub fn parse(text: &str) -> Result<Manifest, PluginError> {
    let manifest: Manifest =
        serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;
    if !is_valid_id(&manifest.id) {
        return Err(invalid("the id is lowercase letters, digits and hyphens"));
    }
    if !is_valid_text(&manifest.name, MAX_NAME_LENGTH) {
        return Err(invalid("the name is empty or too long"));
    }
    if !is_valid_text(&manifest.version, MAX_VERSION_LENGTH) {
        return Err(invalid("the version is empty or too long"));
    }
    if manifest.api != API_VERSION {
        return Err(invalid(format!(
            "built for patina:plugin {}, this Patina runs {API_VERSION}",
            manifest.api
        )));
    }
    if manifest.description.chars().count() > MAX_DESCRIPTION_LENGTH
        || manifest.description.chars().any(char::is_control)
    {
        return Err(invalid("the description is too long"));
    }
    let permissions = &manifest.permissions;
    if permissions.hosts.len() > MAX_HOSTS
        || !permissions.hosts.iter().all(|host| is_valid_host(host))
    {
        return Err(invalid("hosts are plain domain names, at most 20"));
    }
    if permissions.launch_schemes.len() > MAX_SCHEMES
        || !permissions
            .launch_schemes
            .iter()
            .all(|scheme| is_valid_scheme(scheme))
    {
        return Err(invalid("a launch scheme is not allowed"));
    }
    if manifest.kind == PluginKind::MetadataProvider && !permissions.launch_schemes.is_empty() {
        return Err(invalid("a metadata provider launches nothing"));
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(permissions: &str) -> String {
        format!(
            r#"{{"id": "sample", "name": "Sample", "version": "1.0.0", "api": "{API_VERSION}", "kind": "library-source", "permissions": {permissions}}}"#
        )
    }

    #[test]
    fn reads_a_manifest() {
        let parsed = parse(&manifest(
            r#"{"hosts": ["api.example.com"], "launch-schemes": ["steam"]}"#,
        ))
        .unwrap();
        assert_eq!(parsed.kind, PluginKind::LibrarySource);
        assert_eq!(parsed.permissions.hosts, ["api.example.com"]);
    }

    #[test]
    fn refuses_hosts_that_are_not_plain_names() {
        for host in [
            "localhost",
            "127.0.0.1",
            "*.example.com",
            "Example.com",
            "example.com:8443",
            "a..b",
        ] {
            let text = manifest(&format!(r#"{{"hosts": ["{host}"]}}"#));
            assert!(parse(&text).is_err(), "{host} must be refused");
        }
    }

    #[test]
    fn refuses_dangerous_launch_schemes() {
        for scheme in [
            "file",
            "javascript",
            "ms-msdt",
            "search-ms",
            "http",
            "Steam",
        ] {
            let text = manifest(&format!(r#"{{"launch-schemes": ["{scheme}"]}}"#));
            assert!(parse(&text).is_err(), "{scheme} must be refused");
        }
    }

    #[test]
    fn refuses_other_api_versions_and_unknown_fields() {
        assert!(parse(&manifest("{}").replace(API_VERSION, "9.0.0")).is_err());
        assert!(parse(&manifest(r#"{"files": ["/"]}"#)).is_err());
    }

    #[test]
    fn urls_must_be_https_on_an_approved_host() {
        let permissions = Permissions {
            hosts: vec!["api.example.com".to_owned()],
            launch_schemes: vec!["steam".to_owned()],
        };
        let allows = |url: &str| permissions.allows_url(&Url::parse(url).unwrap());
        assert!(allows("https://api.example.com/games?page=2"));
        assert!(!allows("http://api.example.com/games"));
        assert!(!allows("https://api.example.com:8443/games"));
        assert!(!allows("https://user:pass@api.example.com/"));
        assert!(!allows("https://evil.example.com/"));
        assert!(!allows("https://api.example.com.evil.net/"));
        assert!(permissions.allows_launch("steam://run/620"));
        assert!(!permissions.allows_launch("file:///C:/game.exe"));
        assert!(!permissions.allows_launch("heroic://launch/abc"));
    }
}
