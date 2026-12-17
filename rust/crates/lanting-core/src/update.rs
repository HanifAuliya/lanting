//! Cek rilis Lanting yang lebih baru di GitHub Releases.

use serde::Deserialize;

use crate::http::{HttpError, HttpGet, get_json};

/// Versi tiga angka, misalnya 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// "v0.7.0", "V1.2.3" atau "0.10.1". Angka keempat (seperti 0.7.0.0) diabaikan.
    pub fn parse(tag: &str) -> Option<Self> {
        let mut parts = tag.trim_start_matches(['v', 'V']).split('.');
        let mut next = || -> Option<u32> { parts.next()?.parse().ok() };
        let major = next()?;
        let minor = next()?;
        let patch = next().unwrap_or(0);
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Rilis yang lebih baru dari versi yang sedang jalan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: Version,
    pub page_url: String,
    pub installer_url: Option<String>,
    /// Sidik jari SHA-256 installer (hex), untuk dicek setelah diunduh.
    pub installer_sha256: Option<String>,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

const LATEST_URL: &str = "https://api.github.com/repos/HanifAuliya/lanting/releases/latest";

/// `Ok(None)` bila tidak ada versi yang lebih baru dari `current`.
pub fn find_newer(http: &dyn HttpGet, current: Version) -> Result<Option<ReleaseInfo>, HttpError> {
    let release: GitHubRelease = get_json(
        http,
        LATEST_URL,
        &[("Accept", "application/vnd.github+json")],
    )?;
    let Some(latest) = Version::parse(&release.tag_name).filter(|v| *v > current) else {
        return Ok(None);
    };

    let installer = release.assets.into_iter().find(|a| {
        let name = a.name.to_ascii_lowercase();
        name.starts_with("lanting-setup-") && name.ends_with(".exe")
    });
    // GitHub menulis sidik jari sebagai "sha256:abc123..."; simpan bagian hex-nya saja.
    let sha256 = installer
        .as_ref()
        .and_then(|a| a.digest.as_deref())
        .and_then(|d| {
            d.get(..7)
                .filter(|p| p.eq_ignore_ascii_case("sha256:"))
                .map(|_| d[7..].to_owned())
        });

    Ok(Some(ReleaseInfo {
        version: latest,
        page_url: release.html_url,
        installer_url: installer.map(|a| a.browser_download_url),
        installer_sha256: sha256,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::fake::FakeHttp;

    const RELEASE_JSON: &str = r#"{ "tag_name": "v0.7.0", "html_url": "https://github.com/HanifAuliya/lanting/releases/tag/v0.7.0",
        "assets": [
            { "name": "Lanting-0.7.0-win-x64-portable.zip", "browser_download_url": "https://example.test/portable.zip", "digest": "sha256:aaaa" },
            { "name": "Lanting-Setup-0.7.0.exe", "browser_download_url": "https://example.test/setup.exe", "digest": "sha256:ABCDEF01" }
        ] }"#;

    fn http(json: &str) -> FakeHttp {
        let http = FakeHttp::default();
        http.reply("releases/latest", json);
        http
    }

    #[test]
    fn parses_tag() {
        assert_eq!(Version::parse("v0.7.0"), Some(Version::new(0, 7, 0)));
        assert_eq!(Version::parse("V1.2.3"), Some(Version::new(1, 2, 3)));
        assert_eq!(Version::parse("0.10.1"), Some(Version::new(0, 10, 1)));
        assert_eq!(Version::parse("0.7.0.0"), Some(Version::new(0, 7, 0)));
    }

    #[test]
    fn rejects_tag_without_version() {
        assert_eq!(Version::parse("latest"), None);
        assert_eq!(Version::parse(""), None);
    }

    #[test]
    fn finds_newer_release_with_installer_and_digest() {
        let release = find_newer(&http(RELEASE_JSON), Version::new(0, 6, 0))
            .unwrap()
            .unwrap();

        assert_eq!(release.version, Version::new(0, 7, 0));
        assert_eq!(
            release.installer_url.as_deref(),
            Some("https://example.test/setup.exe")
        );
        assert_eq!(release.installer_sha256.as_deref(), Some("ABCDEF01"));
        assert_eq!(
            release.page_url,
            "https://github.com/HanifAuliya/lanting/releases/tag/v0.7.0"
        );
    }

    #[test]
    fn same_or_older_version_is_not_newer() {
        assert_eq!(
            find_newer(&http(RELEASE_JSON), Version::new(0, 7, 0)),
            Ok(None)
        );
        assert_eq!(
            find_newer(&http(RELEASE_JSON), Version::new(0, 8, 0)),
            Ok(None)
        );
    }

    #[test]
    fn release_without_digest_has_no_checksum() {
        let json = r#"{ "tag_name": "v0.7.0", "html_url": "https://example.test/page",
            "assets": [ { "name": "Lanting-Setup-0.7.0.exe", "browser_download_url": "https://example.test/setup.exe" } ] }"#;

        let release = find_newer(&http(json), Version::new(0, 6, 0))
            .unwrap()
            .unwrap();

        assert_eq!(release.installer_sha256, None);
    }

    #[test]
    fn release_without_installer_still_reports_page() {
        let json =
            r#"{ "tag_name": "v0.7.0", "html_url": "https://example.test/page", "assets": [] }"#;

        let release = find_newer(&http(json), Version::new(0, 6, 0))
            .unwrap()
            .unwrap();

        assert_eq!(release.installer_url, None);
        assert_eq!(release.page_url, "https://example.test/page");
    }
}
