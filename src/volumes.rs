use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
pub struct Volume {
    pub root: PathBuf,
    pub label: String,
    pub filesystem: String,
    pub available: u64,
    pub capacity: u64,
}

#[cfg(windows)]
pub fn discover() -> std::io::Result<Vec<Volume>> {
    let script = r#"
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$list = @(
  foreach ($drive in [System.IO.DriveInfo]::GetDrives()) {
    if ($drive.Name.TrimEnd('\') -eq $env:SystemDrive) { continue }
    if ($drive.DriveType -ne 'Fixed' -and $drive.DriveType -ne 'Removable') { continue }
    try {
      if ($drive.IsReady) {
        [pscustomobject]@{
          root = [string]$drive.RootDirectory.FullName
          label = [string]$drive.VolumeLabel
          filesystem = [string]$drive.DriveFormat
          available = [uint64]$drive.AvailableFreeSpace
          capacity = [uint64]$drive.TotalSize
        }
      }
    } catch {}
  }
)
ConvertTo-Json -InputObject $list -Compress
"#;
    let output = powershell(script)?;
    Ok(serde_json::from_slice(&output)?)
}

#[cfg(not(windows))]
pub fn discover() -> std::io::Result<Vec<Volume>> {
    Ok(Vec::new())
}

/// A read-only physical-disk summary for the manual installation-media workflow.
#[derive(Deserialize)]
pub struct Disk {
    pub number: u32,
    pub model: String,
    pub serial: String,
    pub bus: String,
    pub health: String,
    pub capacity: u64,
    pub system: bool,
    #[serde(default, deserialize_with = "deserialize_non_null_strings")]
    pub access_paths: Vec<String>,
}

fn deserialize_non_null_strings<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Vec::<Option<String>>::deserialize(deserializer)?;
    Ok(raw
        .into_iter()
        .flatten()
        .filter(|path| !path.is_empty())
        .collect())
}

#[cfg(windows)]
pub fn physical_disks() -> std::io::Result<Vec<Disk>> {
    let script = r#"
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$list = @(
  foreach ($disk in (Get-Disk -ErrorAction Stop)) {
    $paths = @(
      foreach ($partition in (Get-Partition -DiskNumber $disk.Number -ErrorAction SilentlyContinue)) {
        foreach ($ap in $partition.AccessPaths) {
          if ($ap) { [string]$ap }
        }
      }
    )
    [pscustomobject]@{
      number = [uint32]$disk.Number
      model = [string]$disk.FriendlyName
      serial = ([string]$disk.SerialNumber).Trim()
      bus = [string]$disk.BusType
      health = [string]$disk.HealthStatus
      capacity = [uint64]$disk.Size
      system = [bool]($disk.IsBoot -or $disk.IsSystem)
      access_paths = $paths
    }
  }
)
ConvertTo-Json -InputObject $list -Depth 4 -Compress
"#;
    Ok(serde_json::from_slice(&powershell(script)?)?)
}

#[cfg(not(windows))]
pub fn physical_disks() -> std::io::Result<Vec<Disk>> {
    Ok(Vec::new())
}

pub fn disk_containing(disks: &[Disk], path: &std::path::Path) -> Option<u32> {
    let raw = path.to_str()?.replace('\\', "/").to_lowercase();
    let path = raw.strip_prefix("//?/").unwrap_or(&raw);
    let mut best_match = None::<(usize, u32)>;
    for disk in disks {
        for mount in &disk.access_paths {
            let mount_raw = mount.replace('\\', "/").to_lowercase();
            let mount = mount_raw
                .strip_prefix("//?/")
                .unwrap_or(&mount_raw)
                .trim_end_matches('/');
            if !mount.is_empty()
                && path
                    .strip_prefix(mount)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                && best_match.is_none_or(|(length, _)| mount.len() > length)
            {
                best_match = Some((mount.len(), disk.number));
            }
        }
    }
    best_match.map(|(_, number)| number)
}

/// Reports whether `path` resides on the host Windows system drive (e.g. `C:`).
pub fn is_on_system_drive(path: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        let Some(system_drive) = std::env::var_os("SystemDrive") else {
            return false;
        };
        let Some(system_drive) = system_drive.to_str() else {
            return false;
        };
        path_is_on_drive(path, system_drive)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

#[cfg(any(windows, test))]
fn path_is_on_drive(path: &std::path::Path, drive: &str) -> bool {
    let Some(raw) = path.to_str() else {
        return false;
    };
    let normalized = raw.replace('\\', "/").to_lowercase();
    let stripped = normalized.strip_prefix("//?/").unwrap_or(&normalized);
    let drive = drive
        .trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase();
    !drive.is_empty()
        && stripped
            .strip_prefix(&drive)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

#[cfg(windows)]
fn powershell(script: &str) -> std::io::Result<Vec<u8>> {
    use std::{env, io, os::windows::process::CommandExt, process::Command};
    let windows = env::var_os("SystemRoot").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Windows system folder unavailable.",
        )
    })?;
    let shell = PathBuf::from(windows).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let result = Command::new(shell)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .creation_flags(0x0800_0000)
        .output()?;
    if !result.status.success() {
        return Err(io::Error::other("Windows storage enumeration failed."));
    }
    Ok(result.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn backup_mount_uses_the_most_specific_drive_path() {
        let disks: Vec<Disk> = serde_json::from_str(r#"[
            {"number":0,"model":"Fixture SSD","serial":"","bus":"NVMe","health":"Healthy","capacity":100000,"system":true,"access_paths":["C:\\"]},
            {"number":1,"model":"Fixture USB","serial":"test","bus":"USB","health":"Healthy","capacity":10000,"system":false,"access_paths":["C:\\External\\","D:\\"]}
        ]"#).unwrap();
        assert_eq!(
            disk_containing(&disks, Path::new(r"c:\External\Sapphire Migration")),
            Some(1)
        );
        assert_eq!(
            disk_containing(&disks, Path::new(r"C:\External-Other\Sapphire Migration")),
            Some(0)
        );
        assert_eq!(
            disk_containing(&disks, Path::new(r"Z:\Sapphire Migration")),
            None
        );
        assert_eq!(
            disk_containing(&disks, Path::new(r"\\?\D:\Sapphire Migration")),
            Some(1)
        );
        assert_eq!(disk_containing(&disks, Path::new(r"D:")), Some(1));
    }

    #[test]
    fn deserializes_disks_with_null_partition_access_paths() {
        let disks: Vec<Disk> = serde_json::from_str(r#"[
            {"number":0,"model":"Fixture NVMe","serial":"","bus":"NVMe","health":"Healthy","capacity":512000,"system":true,"access_paths":[null,"","C:\\","\\\\?\\Volume{00000000-0000-0000-0000-000000000000}\\"]}
        ]"#).unwrap();
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].access_paths.len(), 2);
        assert_eq!(
            disk_containing(&disks, Path::new(r"C:\Sapphire Migration")),
            Some(0)
        );
    }

    #[test]
    fn detects_paths_on_system_drive() {
        assert!(path_is_on_drive(Path::new(r"C:\Sapphire Migration"), "C:"));
        assert!(path_is_on_drive(
            Path::new(r"\\?\c:\Users\test\Sapphire Migration"),
            "C:"
        ));
        assert!(!path_is_on_drive(Path::new(r"D:\Sapphire Migration"), "C:"));
    }
}
