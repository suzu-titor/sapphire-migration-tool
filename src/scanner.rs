use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, Metadata},
    io,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Personal,
    Media,
    Browser,
    Settings,
    GameContent,
    Projects,
    Other,
    Software,
    Games,
    Cache,
}

impl Category {
    pub const ALL: [Self; 10] = [
        Self::Personal,
        Self::Media,
        Self::Browser,
        Self::Settings,
        Self::GameContent,
        Self::Projects,
        Self::Other,
        Self::Software,
        Self::Games,
        Self::Cache,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Personal => "Personal files",
            Self::Media => "Pictures, videos, and music",
            Self::Browser => "Browser bookmarks",
            Self::Settings => "Application settings",
            Self::GameContent => "Game saves and custom content",
            Self::Projects => "Development projects",
            Self::Other => "Other files",
            Self::Software => "Downloadable software",
            Self::Games => "Game installations",
            Self::Cache => "Regenerable data and caches",
        }
    }

    pub const fn included_by_default(self) -> bool {
        !matches!(self, Self::Software | Self::Games | Self::Cache)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ScanRoot {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub category: Category,
}

impl ScanRoot {
    pub fn new(
        source: impl Into<PathBuf>,
        destination: impl Into<PathBuf>,
        category: Category,
    ) -> Self {
        Self {
            source: source.into(),
            destination: destination.into(),
            category,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ScannedFile {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub bytes: u64,
    pub category: Category,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ScanReport {
    pub files: Vec<ScannedFile>,
    pub skipped: u64,
    pub canceled: bool,
}

pub fn default_roots() -> Vec<ScanRoot> {
    let mut roots = Vec::new();
    let known = [
        (dirs::desktop_dir(), "Desktop", Category::Personal),
        (dirs::document_dir(), "Documents", Category::Personal),
        (dirs::download_dir(), "Downloads", Category::Personal),
        (dirs::picture_dir(), "Pictures", Category::Media),
        (dirs::video_dir(), "Videos", Category::Media),
        (dirs::audio_dir(), "Music", Category::Media),
    ];
    for (source, destination, category) in known {
        if let Some(source) = source.filter(|path| {
            !matches!(checked_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
        }) {
            roots.push(ScanRoot::new(source, destination, category));
        }
    }
    if let Some(home) = dirs::home_dir() {
        for name in [
            "Projects",
            "Source",
            "VirtualBox VMs",
            "VMware",
            "Saved Games",
        ] {
            let source = home.join(name);
            if safe_metadata(&source).is_some_and(|m| m.is_dir()) {
                let category = match name {
                    "Saved Games" => Category::GameContent,
                    "Projects" | "Source" => Category::Projects,
                    _ => Category::Other,
                };
                roots.push(ScanRoot::new(source, name, category));
            }
        }
        #[cfg(windows)]
        home_extras(&home, &mut roots);
    }
    #[cfg(windows)]
    windows_roots(&mut roots);
    roots
}

#[cfg(windows)]
fn home_extras(home: &Path, roots: &mut Vec<ScanRoot>) {
    use std::os::windows::fs::MetadataExt;

    const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
    if !safe_metadata(home).is_some_and(|metadata| metadata.is_dir()) {
        return;
    }
    let Ok(entries) = fs::read_dir(home) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with('.') || name.eq_ignore_ascii_case("AppData") {
            continue;
        }
        let source = entry.path();
        if roots.iter().any(|root| {
            root.source
                .to_string_lossy()
                .eq_ignore_ascii_case(&source.to_string_lossy())
        }) {
            continue;
        }
        let Some(metadata) = safe_metadata(&source) else {
            continue;
        };
        if metadata.file_attributes() & HIDDEN_OR_SYSTEM != 0 {
            continue;
        }
        let destination = Path::new("Other Personal Files").join(name);
        roots.push(ScanRoot::new(source, destination, Category::Other));
    }
}

#[cfg(windows)]
fn windows_roots(roots: &mut Vec<ScanRoot>) {
    if let Some(local) = dirs::data_local_dir() {
        for (label, product) in [
            ("Chrome", "Google/Chrome/User Data"),
            ("Chromium", "Chromium/User Data"),
            ("Edge", "Microsoft/Edge/User Data"),
            ("Brave", "BraveSoftware/Brave-Browser/User Data"),
        ] {
            let profiles = local.join(product);
            if safe_metadata(&profiles).is_none() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(profiles) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    let Some(profile) = name.to_str() else {
                        continue;
                    };
                    if profile != "Default"
                        && !profile.strip_prefix("Profile ").is_some_and(|suffix| {
                            !suffix.is_empty()
                                && suffix.bytes().all(|character| character.is_ascii_digit())
                        })
                    {
                        continue;
                    }
                    let source = entry.path().join("Bookmarks");
                    if safe_metadata(&source).is_some_and(|m| m.is_file()) {
                        let destination = Path::new("Sapphire Migration/Browser Bookmarks")
                            .join(label)
                            .join(profile)
                            .join("Bookmarks.json");
                        roots.push(ScanRoot::new(source, destination, Category::Browser));
                    }
                }
            }
        }
    }
    if let Some(roaming) = dirs::config_dir() {
        let source = roaming.join("Microsoft/Windows/Themes/TranscodedWallpaper");
        if safe_metadata(&source).is_some_and(|m| m.is_file()) {
            roots.push(ScanRoot::new(
                source,
                "Sapphire Migration/Personalization/Wallpaper",
                Category::Settings,
            ));
        }
    }
    if let Some(steam) = steam_installation() {
        add_steam_library(&steam, Path::new("Sapphire Migration/Steam"), roots);
        add_steam_user_content(&steam, roots);
    }
}

#[cfg(windows)]
fn steam_installation() -> Option<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|path| PathBuf::from(path).join("Steam"))
        .find(|path| safe_metadata(&path.join("steamapps")).is_some_and(|m| m.is_dir()))
}

#[cfg(windows)]
fn add_steam_library(source: &Path, destination: &Path, roots: &mut Vec<ScanRoot>) {
    for (relative, label, category) in [
        ("steamapps/common", "Installations", Category::Games),
        (
            "steamapps/workshop/content",
            "Workshop",
            Category::GameContent,
        ),
        ("steamapps/shadercache", "Shader cache", Category::Cache),
    ] {
        let source = source.join(relative);
        if safe_metadata(&source).is_some_and(|m| m.is_dir()) {
            roots.push(ScanRoot::new(source, destination.join(label), category));
        }
    }
}

#[cfg(windows)]
fn add_steam_user_content(steam: &Path, roots: &mut Vec<ScanRoot>) {
    let user_data = steam.join("userdata");
    for account in numeric_subdirectories(&user_data) {
        for app in numeric_subdirectories(&account) {
            let source = app.join("remote");
            if safe_metadata(&source).is_some_and(|m| m.is_dir()) {
                let relative = source
                    .strip_prefix(&user_data)
                    .expect("Steam user data child");
                let destination = Path::new("Sapphire Migration/Steam/User data").join(relative);
                roots.push(ScanRoot::new(source, destination, Category::GameContent));
            }
        }
    }
}

#[cfg(windows)]
fn numeric_subdirectories(directory: &Path) -> Vec<PathBuf> {
    if !safe_metadata(directory).is_some_and(|m| m.is_dir()) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(decimal))
        .map(|entry| entry.path())
        .collect()
}

/// Find Steam's configured alternate libraries. Call only after a separate
/// user opt-in to inspect additional drives.
pub fn steam_library_roots() -> io::Result<Vec<ScanRoot>> {
    #[cfg(windows)]
    {
        use std::{io::Read, os::windows::fs::OpenOptionsExt};
        const MAX_VDF: u64 = 2 * 1024 * 1024;
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        let Some(steam) = steam_installation() else {
            return Ok(Vec::new());
        };
        let config = steam.join("steamapps/libraryfolders.vdf");
        match checked_metadata(&config) {
            Ok(metadata) if metadata.is_file() && metadata.len() <= MAX_VDF => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
            _ => return Err(invalid_steam_config()),
        }
        let mut contents = String::new();
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(config)?;
        let metadata = file.metadata()?;
        if blocked(&metadata) || !metadata.is_file() {
            return Err(invalid_steam_config());
        }
        file.take(MAX_VDF + 1).read_to_string(&mut contents)?;
        if contents.len() as u64 > MAX_VDF {
            return Err(invalid_steam_config());
        }
        let mut seen = HashSet::from([steam.to_string_lossy().replace('/', "\\").to_lowercase()]);
        let mut roots = Vec::new();
        for (id, path) in parse_library_paths(&contents).ok_or_else(invalid_steam_config)? {
            let path = path.replace('/', "\\");
            let library = Path::new(&path);
            if !library.is_absolute()
                || path.chars().any(char::is_control)
                || !matches!(
                    library.components().next(),
                    Some(Component::Prefix(prefix)) if matches!(prefix.kind(), std::path::Prefix::Disk(_))
                )
                || library
                    .components()
                    .any(|part| part == Component::ParentDir)
                || !seen.insert(path.trim_end_matches('\\').to_lowercase())
            {
                continue;
            }
            let destination = Path::new("Sapphire Migration/Steam/Additional libraries")
                .join(format!("Library {id}"));
            add_steam_library(library, &destination, &mut roots);
        }
        Ok(roots)
    }
    #[cfg(not(windows))]
    Ok(Vec::new())
}

#[cfg(windows)]
fn invalid_steam_config() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid Steam library configuration",
    )
}

#[cfg(any(windows, test))]
fn decimal(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(any(windows, test))]
#[derive(PartialEq)]
enum VdfToken {
    Text(String),
    Open,
    Close,
}

#[cfg(any(windows, test))]
fn parse_library_paths(text: &str) -> Option<Vec<(u32, String)>> {
    let mut input = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut tokens = Vec::new();
    while let Some(character) = input.next() {
        match character {
            '{' => tokens.push(VdfToken::Open),
            '}' => tokens.push(VdfToken::Close),
            '"' => {
                let mut value = String::new();
                loop {
                    match input.next()? {
                        '"' => break,
                        '\\' if matches!(input.peek(), Some('\\' | '"')) => {
                            value.push(input.next()?);
                        }
                        character => value.push(character),
                    }
                }
                tokens.push(VdfToken::Text(value));
            }
            '/' if input.next() == Some('/') => {
                while input.next().is_some_and(|character| character != '\n') {}
            }
            character if character.is_whitespace() => {}
            _ => return None,
        }
    }

    let mut tokens = tokens.into_iter();
    let VdfToken::Text(header) = tokens.next()? else {
        return None;
    };
    if !header.eq_ignore_ascii_case("libraryfolders") || tokens.next()? != VdfToken::Open {
        return None;
    }
    let mut libraries = Vec::new();
    let mut seen = HashSet::new();
    loop {
        let key = match tokens.next()? {
            VdfToken::Text(key) => key,
            VdfToken::Close => break,
            VdfToken::Open => return None,
        };
        let id = if decimal(&key) {
            key.parse::<u32>().ok()
        } else {
            None
        };
        let path = match tokens.next()? {
            VdfToken::Text(path) => Some(path), // Legacy numbered key with a plain path.
            VdfToken::Open => steam_library_object(&mut tokens)?,
            VdfToken::Close => return None,
        };
        if let (Some(id), Some(path)) = (id, path) {
            if !seen.insert(id) {
                return None;
            }
            libraries.push((id, path));
        }
    }
    tokens.next().is_none().then_some(libraries)
}

#[cfg(any(windows, test))]
fn steam_library_object(tokens: &mut impl Iterator<Item = VdfToken>) -> Option<Option<String>> {
    let mut path = None;
    loop {
        let key = match tokens.next()? {
            VdfToken::Text(key) => key,
            VdfToken::Close => return Some(path),
            VdfToken::Open => return None,
        };
        let is_path = key.eq_ignore_ascii_case("path");
        match tokens.next()? {
            VdfToken::Text(value) if is_path => {
                if path.replace(value).is_some() {
                    return None;
                }
            }
            VdfToken::Text(_) => {}
            VdfToken::Open if !is_path => {
                let mut depth = 1usize;
                while depth > 0 {
                    match tokens.next()? {
                        VdfToken::Open => depth += 1,
                        VdfToken::Close => depth -= 1,
                        VdfToken::Text(_) => {}
                    }
                }
            }
            _ => return None,
        }
    }
}

/// Reports number of accepted files and their logical size as entries are discovered.
pub fn scan(
    roots: &[ScanRoot],
    canceled: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> ScanReport {
    let mut report = ScanReport::default();
    let mut sources = HashSet::new();
    let mut destinations = HashSet::new();
    let mut bytes = 0u64;
    for root in roots {
        if canceled.load(Ordering::Relaxed) {
            report.canceled = true;
            break;
        }
        if !safe_destination(&root.destination) || safe_metadata(&root.source).is_none() {
            report.skipped += 1;
            continue;
        }
        let mut directories: Vec<fs::ReadDir> = Vec::new();
        let mut next_path = Some(root.source.clone());
        #[cfg(windows)]
        let drive_root = windows_drive_letter(&root.source).is_some();
        loop {
            if canceled.load(Ordering::Relaxed) {
                report.canceled = true;
                return report;
            }
            let path = match next_path.take() {
                Some(path) => path,
                None => match directories.last_mut().and_then(Iterator::next) {
                    Some(Ok(entry)) => entry.path(),
                    Some(Err(_)) => {
                        report.skipped += 1;
                        continue;
                    }
                    None if directories.pop().is_some() => continue,
                    None => break,
                },
            };
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                report.skipped += 1;
                continue;
            };
            if blocked(&metadata) {
                report.skipped += 1;
                continue;
            }
            #[cfg(windows)]
            if drive_root && path.parent() == Some(root.source.as_path()) {
                use std::os::windows::fs::MetadataExt;
                if protected_drive_entry(&path, metadata.file_attributes()) {
                    report.skipped += 1;
                    continue;
                }
            }
            if metadata.is_dir() {
                match fs::read_dir(&path) {
                    Ok(entries) => directories.push(entries),
                    Err(_) => report.skipped += 1,
                }
                continue;
            }
            if !metadata.is_file() {
                report.skipped += 1;
                continue;
            }
            let Ok(relative) = path.strip_prefix(&root.source) else {
                report.skipped += 1;
                continue;
            };
            let destination = if relative.as_os_str().is_empty() {
                root.destination.clone()
            } else {
                root.destination.join(relative)
            };
            if !safe_destination(&destination) {
                report.skipped += 1;
                continue;
            }
            let source_key = normalized_source_key(&path);
            if !sources.insert(source_key) {
                continue;
            }
            let destination_key = destination
                .to_string_lossy()
                .replace('\\', "/")
                .to_lowercase();
            if !destinations.insert(destination_key) {
                report.skipped += 1;
                continue;
            }
            bytes = bytes.saturating_add(metadata.len());
            report.files.push(ScannedFile {
                source: path,
                destination,
                bytes: metadata.len(),
                category: root.category,
            });
            progress(report.files.len() as u64, bytes);
        }
    }
    report.canceled |= canceled.load(Ordering::Relaxed);
    report
}

/// Names an explicitly selected filesystem root without relying on a final path component.
pub fn additional_destination(source: &Path) -> Option<PathBuf> {
    let mut destination = PathBuf::from("Additional folders");
    #[cfg(windows)]
    if let Some(name) = source.file_name() {
        destination.push(name);
    } else {
        destination.push(format!("Drive {}", windows_drive_letter(source)?));
    }
    #[cfg(not(windows))]
    destination.push(source.file_name()?);
    safe_destination(&destination).then_some(destination)
}

#[cfg(windows)]
fn windows_drive_letter(path: &Path) -> Option<char> {
    use std::path::Prefix;
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return None;
    };
    match (prefix.kind(), components.next(), components.next()) {
        (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter), Some(Component::RootDir), None) => {
            Some(char::from(letter.to_ascii_uppercase()))
        }
        _ => None,
    }
}

#[cfg(windows)]
fn protected_drive_entry(path: &Path, attributes: u32) -> bool {
    const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
    attributes & HIDDEN_OR_SYSTEM != 0
        || path.file_name().is_some_and(|name| {
            let name = name.to_string_lossy();
            name.starts_with('$')
                || [
                    "Windows",
                    "Windows.old",
                    "Program Files",
                    "Program Files (x86)",
                    "ProgramData",
                    "Users",
                    "Recovery",
                    "System Volume Information",
                    "Documents and Settings",
                    "PerfLogs",
                ]
                .iter()
                .any(|protected| name.eq_ignore_ascii_case(protected))
        })
}

fn normalized_source_key(path: &Path) -> String {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy().replace('/', "\\");
        raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_lowercase()
    }
    #[cfg(not(windows))]
    {
        path.to_string_lossy().into_owned()
    }
}

fn safe_destination(path: &Path) -> bool {
    crate::storage::is_valid_portable_path(path)
}

fn safe_metadata(path: &Path) -> Option<Metadata> {
    checked_metadata(path).ok()
}

fn checked_metadata(path: &Path) -> io::Result<Metadata> {
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid source path",
        ));
    }
    #[cfg(windows)]
    if !matches!(
        path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(
            prefix.kind(),
            std::path::Prefix::Disk(_)
                | std::path::Prefix::VerbatimDisk(_)
                | std::path::Prefix::UNC(_, _)
                | std::path::Prefix::VerbatimUNC(_, _)
        )
    ) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Select a source on a filesystem volume",
        ));
    }

    let ancestors: Vec<_> = path.ancestors().collect();
    let mut metadata = None;
    for ancestor in ancestors.into_iter().rev() {
        let current = fs::symlink_metadata(ancestor)?;
        if blocked(&current) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Source is a link, reparse point, or unavailable locally",
            ));
        }
        metadata = Some(current);
    }
    metadata.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Empty source path"))
}

fn blocked(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x0400;
        const OFFLINE: u32 = 0x1000;
        const RECALL_ON_OPEN: u32 = 0x040000;
        const RECALL_ON_DATA_ACCESS: u32 = 0x400000;
        metadata.file_attributes()
            & (REPARSE_POINT | OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS)
            != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn names_selected_drive_and_filters_sensitive_top_level_entries() {
        assert_eq!(
            additional_destination(Path::new(r"C:\")),
            Some(PathBuf::from("Additional folders").join("Drive C"))
        );
        assert_eq!(
            additional_destination(Path::new(r"\\?\D:\")),
            Some(PathBuf::from("Additional folders").join("Drive D"))
        );
        assert_eq!(
            additional_destination(Path::new(r"C:\Photos")),
            Some(PathBuf::from("Additional folders").join("Photos"))
        );
        for path in [
            r"C:\Windows",
            r"C:\users",
            r"D:\$RECYCLE.BIN",
            r"C:\Program Files",
        ] {
            assert!(protected_drive_entry(Path::new(path), 0));
        }
        assert!(protected_drive_entry(Path::new(r"C:\hidden"), 2));
        assert!(!protected_drive_entry(Path::new(r"C:\Projects"), 0));
    }

    #[test]
    fn reads_only_numbered_steam_library_records() {
        let fixture = r#"
            "libraryfolders" {
                "0" { "path" "C:\\Program Files (x86)\\Steam" "apps" { "10" "300" } }
                // Legacy entries used a direct string value
                "1" "D:\\Games\\Steam Library"
                "2" { "label" "path" "apps" { "path" "not a library" } }
                "note" "also not a library"
            }
        "#;
        assert_eq!(
            parse_library_paths(fixture),
            Some(vec![
                (0, r"C:\Program Files (x86)\Steam".into()),
                (1, r"D:\Games\Steam Library".into()),
            ]),
        );
    }

    #[test]
    fn rejects_ambiguous_or_unclosed_steam_library_configurations() {
        for fixture in [
            r#""libraryfolders" { "0" { "path" "D:\\Games" }"#,
            r#""libraryfolders" { "0" "D:\\Games" "0" "E:\\Games" }"#,
            r#""libraryfolders" { "0" { "path" "D:\\Games" "path" "E:\\Games" } }"#,
            r#""libraryfolders" { {"#,
        ] {
            assert!(parse_library_paths(fixture).is_none(), "{fixture}");
        }
    }

    #[test]
    fn scan_reports_bytes_without_following_links_and_can_cancel() {
        let fixture = tempfile::tempdir().unwrap();
        let source = fs::canonicalize(fixture.path()).unwrap();
        fs::write(source.join("日本語.txt"), b"test").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(source.join("日本語.txt"), source.join("alias")).unwrap();
        let root = ScanRoot::new(source, "Documents", Category::Personal);
        let canceled = AtomicBool::new(false);
        let mut progress = Vec::new();
        let report = scan(std::slice::from_ref(&root), &canceled, |files, bytes| {
            progress.push((files, bytes));
        });
        assert_eq!(progress, [(1, 4)]);
        assert_eq!(
            report.files[0].destination,
            Path::new("Documents/日本語.txt")
        );
        #[cfg(unix)]
        assert_eq!(report.skipped, 1);
        canceled.store(true, Ordering::Relaxed);
        assert!(scan(&[root], &canceled, |_, _| unreachable!()).canceled);
    }

    #[test]
    fn skips_non_portable_and_colliding_destinations_without_blocking_backup() {
        let fixture = tempfile::tempdir().unwrap();
        let root_a = fixture.path().join("a");
        let root_b = fixture.path().join("b");
        fs::create_dir_all(&root_a).unwrap();
        fs::create_dir_all(&root_b).unwrap();
        fs::write(root_a.join("Notes.txt"), b"from a").unwrap();
        fs::write(root_b.join("notes.txt"), b"from b").unwrap();
        let roots = [
            ScanRoot::new(
                fs::canonicalize(&root_a).unwrap(),
                "Documents",
                Category::Personal,
            ),
            ScanRoot::new(
                fs::canonicalize(&root_b).unwrap(),
                "Documents",
                Category::Personal,
            ),
            ScanRoot::new(
                fs::canonicalize(&root_a).unwrap(),
                "CON.txt",
                Category::Personal,
            ),
        ];
        let canceled = AtomicBool::new(false);
        let report = scan(&roots, &canceled, |_, _| {});
        assert_eq!(report.files.len(), 1);
        assert_eq!(report.skipped, 2);
    }
}
