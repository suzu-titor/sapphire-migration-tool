use std::{fmt, io, path::Path, str::FromStr};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Package {
    Vlc,
    Gimp,
    Inkscape,
}

impl Package {
    fn apt_name(self) -> &'static str {
        match self {
            Self::Vlc => "vlc",
            Self::Gimp => "gimp",
            Self::Inkscape => "inkscape",
        }
    }
}

impl fmt::Display for Package {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.apt_name())
    }
}

impl FromStr for Package {
    type Err = &'static str;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "vlc" => Ok(Self::Vlc),
            "gimp" => Ok(Self::Gimp),
            "inkscape" => Ok(Self::Inkscape),
            _ => Err("Choose a supported package: vlc, gimp, or inkscape"),
        }
    }
}

const SUDO: &str = "/usr/bin/sudo";
const APT_GET: &str = "/usr/bin/apt-get";
const INSTALL_ARGS: &[&str] = &[
    "-o",
    "Acquire::AllowInsecureRepositories=false",
    "-o",
    "Acquire::AllowDowngradeToInsecureRepositories=false",
    "-o",
    "APT::Get::AllowUnauthenticated=false",
    "--no-remove",
    "install",
];

#[derive(Debug)]
pub struct PackagePlan {
    packages: Vec<Package>,
}

impl fmt::Display for PackagePlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{SUDO} -- {APT_GET}")?;
        for argument in INSTALL_ARGS {
            write!(f, " {argument}")?;
        }
        for package in &self.packages {
            write!(f, " {package}")?;
        }
        Ok(())
    }
}

pub fn package_plan(packages: &[Package]) -> io::Result<PackagePlan> {
    #[cfg(target_os = "linux")]
    {
        use std::fs;
        if !supported_distribution(&fs::read_to_string("/etc/os-release")?) {
            return Err(unsupported(
                "This installer supports Ubuntu and Linux Mint APT",
            ));
        }
        for executable in [SUDO, APT_GET] {
            if !Path::new(executable).is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("Required tool is unavailable: {executable}"),
                ));
            }
        }
        plan_for(packages)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = packages;
        Err(unsupported("Package installation requires Linux"))
    }
}

/// Runs APT's simulation without sudo or changes to the installed system.
pub fn simulate_install(plan: &PackagePlan) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let status = apt_command(APT_GET)
            .arg("--simulate")
            .args(INSTALL_ARGS)
            .args(plan.packages.iter().map(|package| package.apt_name()))
            .status()?;
        successful(status, "APT simulation")
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = plan;
        Err(unsupported("Package installation requires Linux"))
    }
}

/// Uses the administrator-configured APT sources and signing keys.
pub fn install(plan: &PackagePlan, approved: bool) -> io::Result<()> {
    if !approved {
        return Err(permission("Approve the named packages before installing"));
    }
    #[cfg(target_os = "linux")]
    {
        let status = apt_command(SUDO)
            .args(["--", APT_GET])
            .args(INSTALL_ARGS)
            .args(plan.packages.iter().map(|package| package.apt_name()))
            .status()?;
        successful(status, "APT installation")
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = plan;
        Err(unsupported("Package installation requires Linux"))
    }
}

#[cfg(any(target_os = "linux", test))]
fn plan_for(packages: &[Package]) -> io::Result<PackagePlan> {
    if packages.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Select at least one package",
        ));
    }
    let mut unique = Vec::with_capacity(packages.len());
    for &package in packages {
        if !unique.contains(&package) {
            unique.push(package);
        }
    }
    Ok(PackagePlan { packages: unique })
}

#[cfg(target_os = "linux")]
fn apt_command(executable: &str) -> std::process::Command {
    let mut command = std::process::Command::new(executable);
    command
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .current_dir("/");
    if let Some(term) = std::env::var_os("TERM") {
        command.env("TERM", term);
    }
    command
}

#[cfg(any(target_os = "linux", test))]
fn supported_distribution(os_release: &str) -> bool {
    let mut values = os_release
        .lines()
        .filter_map(|line| line.strip_prefix("ID="));
    let Some(id) = values.next() else {
        return false;
    };
    let id = id
        .strip_prefix('"')
        .and_then(|id| id.strip_suffix('"'))
        .unwrap_or(id);
    values.next().is_none() && matches!(id, "ubuntu" | "linuxmint")
}

pub fn set_wallpaper(image: &Path, approved: bool) -> io::Result<()> {
    if !approved {
        return Err(permission(
            "Approve the selected image before changing wallpaper",
        ));
    }
    #[cfg(target_os = "linux")]
    {
        use std::{env, os::unix::ffi::OsStrExt, process::Command};
        const GSETTINGS: &str = "/usr/bin/gsettings";
        let image = validated_image(image)?;
        let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let schema = wallpaper_schema(&desktop)
            .ok_or_else(|| unsupported("Open Sapphire from a GNOME or Cinnamon desktop session"))?;
        let key = if schema == "org.gnome.desktop.background" {
            let preference = Command::new(GSETTINGS)
                .args(["get", "org.gnome.desktop.interface", "color-scheme"])
                .output();
            if preference.is_ok_and(|result| {
                result.status.success()
                    && String::from_utf8_lossy(&result.stdout).trim() == "'prefer-dark'"
            }) {
                "picture-uri-dark"
            } else {
                "picture-uri"
            }
        } else {
            "picture-uri"
        };
        let value = wallpaper_value(image.as_os_str().as_bytes());
        let status = Command::new(GSETTINGS)
            .args(["set", schema, key, &value])
            .status()?;
        successful(status, "Wallpaper update")?;
        let observed = Command::new(GSETTINGS)
            .args(["get", schema, key])
            .output()?;
        successful(observed.status, "Wallpaper verification")?;
        if String::from_utf8_lossy(&observed.stdout).trim() != value {
            return Err(io::Error::other(
                "The desktop did not retain the selected wallpaper",
            ));
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = image;
        Err(unsupported(
            "Wallpaper settings require a GNOME or Cinnamon session on Linux",
        ))
    }
}

#[cfg(any(target_os = "linux", test))]
fn wallpaper_schema(desktop: &str) -> Option<&'static str> {
    if desktop.split(':').any(|name| {
        name.eq_ignore_ascii_case("cinnamon") || name.eq_ignore_ascii_case("x-cinnamon")
    }) {
        return Some("org.cinnamon.desktop.background");
    }
    desktop
        .split(':')
        .any(|name| name.eq_ignore_ascii_case("gnome"))
        .then_some("org.gnome.desktop.background")
}

#[cfg(target_os = "linux")]
fn validated_image(path: &Path) -> io::Result<std::path::PathBuf> {
    use std::{fs, io::Read, os::unix::fs::OpenOptionsExt, path::Component};
    let path = std::path::absolute(path)?;
    if path.components().any(|part| part == Component::ParentDir) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Select a regular local image",
        ));
    }
    let parents: Vec<_> = path.ancestors().collect();
    for component in parents.into_iter().rev() {
        let metadata = fs::symlink_metadata(component)?;
        if metadata.file_type().is_symlink() || (component != path.as_path() && !metadata.is_dir())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Select a regular local image without symbolic links",
            ));
        }
        if component == path.as_path() && !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Select a regular local image",
            ));
        }
    }
    let mut image = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    if !image.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Select a regular local image",
        ));
    }
    let mut header = [0; 24];
    match image.read_exact(&mut header) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {}
        Err(error) => return Err(error),
        Ok(()) if supported_image_header(&header) => return Ok(path),
        Ok(()) => {}
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "Select a PNG or JPEG wallpaper image",
    ))
}

#[cfg(any(target_os = "linux", test))]
fn supported_image_header(header: &[u8; 24]) -> bool {
    let png = header.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR")
        && header[16..20] != [0; 4]
        && header[20..24] != [0; 4];
    png || header.starts_with(b"\xff\xd8\xff")
}

#[cfg(any(target_os = "linux", test))]
fn wallpaper_value(path: &[u8]) -> String {
    let mut value = String::from("'file://");
    for &byte in path {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            value.push(char::from(byte));
        } else {
            use fmt::Write;
            write!(&mut value, "%{byte:02X}").expect("writing to a String");
        }
    }
    value.push('\'');
    value
}

#[cfg(target_os = "linux")]
fn successful(status: std::process::ExitStatus, operation: &str) -> io::Result<()> {
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{operation} ended with {status}")))
    }
}

fn unsupported(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, message)
}

fn permission(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_package_plan_deduplicates_and_rejects_options() {
        let plan = plan_for(&[Package::Vlc, Package::Vlc, Package::Gimp]).unwrap();
        assert!(plan.to_string().ends_with("install vlc gimp"));
        assert!(!plan.to_string().contains("-y"));
        assert!("--allow-unauthenticated".parse::<Package>().is_err());
        assert!(install(&plan, false).is_err());
        assert!(plan_for(&[]).is_err());
        assert!(supported_distribution(
            "ID=\"linuxmint\"\nID_LIKE=\"ubuntu debian\"\n"
        ));
        assert!(!supported_distribution("ID=other\nID_LIKE=ubuntu\n"));
    }

    #[test]
    fn encodes_user_paths_without_gvariant_metacharacters() {
        let value = wallpaper_value("/home/User's photos/光%!.jpg".as_bytes());
        assert_eq!(
            value,
            "'file:///home/User%27s%20photos/%E5%85%89%25%21.jpg'"
        );
        assert_eq!(
            wallpaper_schema("ubuntu:GNOME"),
            Some("org.gnome.desktop.background")
        );
        assert_eq!(
            wallpaper_schema("X-Cinnamon"),
            Some("org.cinnamon.desktop.background")
        );
        assert_eq!(wallpaper_schema("KDE"), None);
        assert!(set_wallpaper(Path::new("synthetic.jpg"), false).is_err());
    }

    #[test]
    fn permits_only_approved_image_formats() {
        assert!(supported_image_header(
            b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01"
        ));
        assert!(!supported_image_header(b"<svg><script>bad</script"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn validates_actual_fixture_paths_without_setting_the_wallpaper() {
        let directory = tempfile::tempdir().unwrap();
        let image = directory.path().join("Wallpaper");
        let link = directory.path().join("Link");
        std::fs::write(
            &image,
            b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01",
        )
        .unwrap();
        std::os::unix::fs::symlink(&image, &link).unwrap();
        assert_eq!(validated_image(&image).unwrap(), image);
        assert!(validated_image(&link).is_err());
        assert!(validated_image(directory.path()).is_err());
    }
}
