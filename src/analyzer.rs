use crate::scanner::{Category, ScannedFile};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Compatibility {
    Native,
    PackageManager,
    Flatpak,
    OfficialDownload,
    WineUnverified,
    Web,
    Alternative,
    Unknown,
}

impl Compatibility {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Native => "Native Linux version",
            Self::PackageManager => "Linux package available",
            Self::Flatpak => "Flatpak available",
            Self::OfficialDownload => "Official Linux download",
            Self::WineUnverified => "Wine compatibility unverified",
            Self::Web => "Web version available",
            Self::Alternative => "Linux alternatives available",
            Self::Unknown => "Linux compatibility unknown",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Application {
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub compatibility: Compatibility,
    pub guidance: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CategoryEstimate {
    pub category: Category,
    pub bytes: u64,
    pub files: u64,
    pub included: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Estimate {
    pub included_bytes: u64,
    pub excluded_bytes: u64,
    pub archive_overhead_bytes: u64,
    pub minimum_bytes: u64,
    pub recommended_bytes: u64,
    pub categories: Vec<CategoryEstimate>,
}

/// A conservative planning estimate for a local, uncompressed archive.
///
/// Logical file sizes are independent of allocation on the target filesystem.
pub fn analyze(files: &[ScannedFile], included: &[Category]) -> Estimate {
    analyze_selection(files, included, &HashSet::new())
}

pub fn analyze_selection(
    files: &[ScannedFile],
    included: &[Category],
    excluded_indices: &HashSet<usize>,
) -> Estimate {
    analyze_for_allocation_unit(files, included, excluded_indices, 4096)
}

/// Estimates archive allocation on a filesystem with the reported allocation unit.
pub fn analyze_for_allocation_unit(
    files: &[ScannedFile],
    included: &[Category],
    excluded_indices: &HashSet<usize>,
    allocation_unit: u64,
) -> Estimate {
    const ESTIMATED_RECORD_BYTES: u64 = 512;
    const BASE_METADATA_BYTES: u64 = 64 * 1024;
    const MINIMUM_MARGIN: u64 = 64 * 1024 * 1024;
    let allocation_unit = allocation_unit.max(1);
    let allocated = |bytes: u64| {
        bytes
            .div_ceil(allocation_unit)
            .saturating_mul(allocation_unit)
    };
    let mut categories: Vec<_> = Category::ALL
        .into_iter()
        .map(|category| CategoryEstimate {
            category,
            bytes: 0,
            files: 0,
            included: included.contains(&category),
        })
        .collect();
    let mut included_bytes = 0u64;
    let mut excluded_bytes = 0u64;
    let mut archive_overhead_bytes = allocated(BASE_METADATA_BYTES);
    for (index, file) in files.iter().enumerate() {
        let Some(category) = categories
            .iter_mut()
            .find(|item| item.category == file.category)
        else {
            continue;
        };
        category.files += 1;
        category.bytes = category.bytes.saturating_add(file.bytes);
        if category.included && !excluded_indices.contains(&index) {
            included_bytes = included_bytes.saturating_add(file.bytes);
            let path_bytes = file.destination.as_os_str().len() as u64;
            let record_bytes = ESTIMATED_RECORD_BYTES.saturating_add(path_bytes.saturating_mul(6));
            archive_overhead_bytes = archive_overhead_bytes
                .saturating_add(allocated(file.bytes).saturating_sub(file.bytes))
                .saturating_add(allocated(record_bytes))
                .saturating_add(record_bytes);
        } else {
            excluded_bytes = excluded_bytes.saturating_add(file.bytes);
        }
    }
    let minimum_bytes = included_bytes.saturating_add(archive_overhead_bytes);
    let recommended_bytes = minimum_bytes.saturating_add((minimum_bytes / 10).max(MINIMUM_MARGIN));
    Estimate {
        included_bytes,
        excluded_bytes,
        archive_overhead_bytes,
        minimum_bytes,
        recommended_bytes,
        categories,
    }
}

/// Classifies known publisher/product combinations. Guidance never authorizes installation.
pub fn application(
    name: String,
    version: Option<String>,
    publisher: Option<String>,
) -> Application {
    let product = name.trim().to_ascii_lowercase();
    let vendor = publisher
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let (compatibility, guidance) = match (product.as_str(), vendor.as_str()) {
        ("steam", "valve corporation" | "valve") => (
            Compatibility::Native,
            "Install Steam for Linux. Review compatibility for each game individually.",
        ),
        ("mozilla firefox" | "firefox", "mozilla") => (
            Compatibility::Native,
            "Install Firefox from your distribution or Mozilla. Import bookmarks exported from Windows.",
        ),
        ("vlc media player", "videolan") => (
            Compatibility::PackageManager,
            "Search for VLC in your Linux distribution’s software center.",
        ),
        (
            "microsoft visual studio code" | "microsoft visual studio code (user)" | "visual studio code",
            "microsoft corporation",
        ) => (
            Compatibility::OfficialDownload,
            "Use Microsoft’s Visual Studio Code for Linux from its official distribution channel.",
        ),
        (product, "microsoft corporation")
            if product.starts_with("microsoft office")
                || product.starts_with("microsoft 365") =>
        {
            (
                Compatibility::Alternative,
                "Consider LibreOffice or Microsoft 365 in a browser. Review document, macro, and feature compatibility.",
            )
        }
        (product, "mozilla") if product.starts_with("mozilla firefox (") => (
            Compatibility::Native,
            "Install Firefox from your distribution or Mozilla. Import bookmarks exported from Windows.",
        ),
        _ => (
            Compatibility::Unknown,
            "Check the publisher’s Linux options and preserve your documents separately.",
        ),
    };
    Application {
        name,
        version,
        publisher,
        compatibility,
        guidance: guidance.to_owned(),
    }
}

#[cfg(not(windows))]
pub fn installed_apps() -> Vec<Application> {
    Vec::new()
}

#[cfg(windows)]
pub fn installed_apps() -> Vec<Application> {
    use std::{env, os::windows::process::CommandExt, path::PathBuf, process::Command};

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct InventoryItem {
        name: String,
        version: Option<String>,
        publisher: Option<String>,
    }

    let Some(windows) = env::var_os("SystemRoot").map(PathBuf::from) else {
        return Vec::new();
    };
    let program = windows.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$paths = @(
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
    'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
    'HKLM:\Software\Wow6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
)
$entries = @(
    Get-ItemProperty -Path $paths |
        Where-Object { $_.DisplayName -and $_.SystemComponent -ne 1 } |
        ForEach-Object {
            [pscustomobject]@{
                Name = [string]$_.DisplayName
                Version = [string]$_.DisplayVersion
                Publisher = [string]$_.Publisher
            }
        }
    Get-AppxPackage |
        Where-Object { -not $_.IsFramework -and -not $_.IsResourcePackage } |
        ForEach-Object {
            [pscustomobject]@{
                Name = [string]$_.Name
                Version = [string]$_.Version
                Publisher = [string]$_.Publisher
            }
        }
)
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
ConvertTo-Json -InputObject $entries -Compress
"#;
    let output = Command::new(program)
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output();
    let Some(entries) = output
        .ok()
        .filter(|result| result.status.success())
        .and_then(|result| serde_json::from_slice::<Vec<InventoryItem>>(&result.stdout).ok())
    else {
        return Vec::new();
    };
    let mut apps: Vec<_> = entries
        .into_iter()
        .map(|item| {
            application(
                item.name,
                item.version.filter(|version| !version.is_empty()),
                item.publisher.filter(|publisher| !publisher.is_empty()),
            )
        })
        .collect();
    apps.sort_by_cached_key(|app| {
        (
            app.name.to_lowercase(),
            app.version.clone(),
            app.publisher.clone(),
        )
    });
    apps.dedup_by(|a, b| {
        a.name.eq_ignore_ascii_case(&b.name) && a.version == b.version && a.publisher == b.publisher
    });
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_selected_bytes_from_downloadable_games() {
        let file = |bytes, category| ScannedFile {
            source: "synthetic".into(),
            destination: "synthetic".into(),
            bytes,
            category,
        };
        let estimate = analyze(
            &[file(9, Category::Personal), file(1024, Category::Games)],
            &[Category::Personal],
        );
        assert_eq!(estimate.included_bytes, 9);
        assert_eq!(estimate.excluded_bytes, 1024);
        assert_eq!(estimate.minimum_bytes, 9 + estimate.archive_overhead_bytes);
        assert!(estimate.recommended_bytes > estimate.minimum_bytes);
    }

    #[test]
    fn matches_software_using_publisher_metadata() {
        let steam = application("Steam".into(), None, Some("Valve Corporation".into()));
        assert_eq!(steam.compatibility, Compatibility::Native);
        let other = application("Steam".into(), None, Some("Other vendor".into()));
        assert_eq!(other.compatibility, Compatibility::Unknown);
    }

    #[test]
    fn estimates_selected_files_with_destination_allocation() {
        let files: Vec<_> = [5, 9]
            .into_iter()
            .map(|bytes| ScannedFile {
                source: "synthetic".into(),
                destination: "synthetic".into(),
                bytes,
                category: Category::Personal,
            })
            .collect();
        let included = [Category::Personal];
        let excluded = HashSet::from([0]);
        let planned = analyze_selection(&files, &included, &excluded);
        let on_large_clusters =
            analyze_for_allocation_unit(&files, &included, &excluded, 64 * 1024);
        assert_eq!(planned.included_bytes, 9);
        assert_eq!(planned.excluded_bytes, 5);
        assert_eq!(planned.categories[0].files, 2);
        assert!(on_large_clusters.minimum_bytes > planned.minimum_bytes);
    }
}
