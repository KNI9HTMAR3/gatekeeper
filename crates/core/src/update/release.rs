//! What GitHub says about the newest release.

use serde::{Deserialize, Serialize};

/// Longer notes are cut, so that they cannot fill the window or the disk.
const MAX_NOTES: usize = 20_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Release {
    /// Such as `0.3.0`.
    pub version: String,
    /// Markdown.
    pub notes: String,
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

/// The parts of `1.2.3`. Anything else is not a version of this program.
pub fn parts(version: &str) -> Option<[u32; 3]> {
    let mut numbers = version.split('.').map(|part| {
        let is_plain = part.bytes().all(|b| b.is_ascii_digit());
        is_plain.then(|| part.parse().ok()).flatten()
    });
    let parts = [numbers.next()??, numbers.next()??, numbers.next()??];
    numbers.next().is_none().then_some(parts)
}

pub fn is_newer(version: &str, than: &str) -> bool {
    match (parts(version), parts(than)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

impl Release {
    /// Only the version is taken from the answer to build addresses and file
    /// names, and it consists of numbers.
    pub fn parse(json: &[u8]) -> Result<Self, String> {
        let answer: Answer = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        if answer.draft || answer.prerelease {
            return Err("not a finished release".into());
        }
        let version = answer.tag_name.strip_prefix('v').unwrap_or_default();
        if parts(version).is_none() {
            return Err("the release has no usable version".into());
        }
        // Without these it could never be installed, so it is not offered.
        for name in [setup_name(version), signature_name(version)] {
            if !answer.assets.iter().any(|a| a.name == name) {
                return Err(format!("the release has no {name}"));
            }
        }
        Ok(Self {
            version: version.to_owned(),
            notes: answer
                .body
                .unwrap_or_default()
                .chars()
                .take(MAX_NOTES)
                .collect(),
        })
    }

    pub fn setup_name(&self) -> String {
        setup_name(&self.version)
    }

    pub fn signature_name(&self) -> String {
        signature_name(&self.version)
    }
}

fn signature_name(version: &str) -> String {
    format!("{}.sig", setup_name(version))
}

fn setup_name(version: &str) -> String {
    format!("Gatekeeper-Setup-{version}.exe")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, files: &[&str], more: &str) -> Vec<u8> {
        let assets: Vec<_> = files
            .iter()
            .map(|n| serde_json::json!({ "name": n }))
            .collect();
        let assets = serde_json::to_string(&assets).unwrap();
        format!(r#"{{"tag_name":"{tag}","body":"- New","assets":{assets}{more}}}"#).into_bytes()
    }

    #[test]
    fn compares_versions_by_number() {
        assert!(is_newer("0.10.0", "0.9.9") && is_newer("1.0.0", "0.99.0"));
        assert!(!is_newer("0.2.0", "0.2.0") && !is_newer("0.1.9", "0.2.0"));
        for odd in [
            "",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.2.3-beta",
            "+1.2.3",
            "9999999999.0.0",
            "1..2",
        ] {
            assert!(!is_newer(odd, "0.0.0"), "{odd}");
        }
    }

    #[test]
    fn reads_a_release() {
        let files = [
            "x.zip",
            "Gatekeeper-Setup-0.3.0.exe",
            "Gatekeeper-Setup-0.3.0.exe.sig",
        ];
        let release = Release::parse(&answer("v0.3.0", &files, "")).unwrap();
        assert_eq!(
            (release.version.as_str(), release.notes.as_str()),
            ("0.3.0", "- New")
        );
    }

    #[test]
    fn refuses_what_cannot_be_installed() {
        let (setup, signature) = (
            "Gatekeeper-Setup-0.3.0.exe",
            "Gatekeeper-Setup-0.3.0.exe.sig",
        );
        let odd = [
            "Gatekeeper-Setup-../../x.exe",
            "Gatekeeper-Setup-../../x.exe.sig",
        ];
        for json in [
            answer("v0.3.0", &[setup], ""),
            answer("v0.3.0", &[signature], ""),
            answer("v0.3.1", &[setup, signature], ""),
            answer("v0.3.0", &[setup, signature], r#","prerelease":true"#),
            answer("v0.3.0", &[setup, signature], r#","draft":true"#),
            answer("v../../x", &odd, ""),
            b"<html>".to_vec(),
        ] {
            assert!(Release::parse(&json).is_err());
        }
    }
}
