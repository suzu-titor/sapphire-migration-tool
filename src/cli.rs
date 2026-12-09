use clap::{Parser, Subcommand};
use sapphire_migration::{analyzer, scanner, storage, workflow};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

#[derive(Parser)]
#[command(about = "Local migration, archive verification and recovery")]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan only the named folder. Writes a summary to the terminal.
    Scan { source: PathBuf },
    /// Back up a named folder to a separate archive directory and verify the archive.
    Backup { source: PathBuf, archive: PathBuf },
    /// Read all archived files and compare their SHA-256 hashes.
    Verify { archive: PathBuf },
    /// Restore into an existing directory with conflict protection.
    Restore {
        archive: PathBuf,
        destination: PathBuf,
        #[arg(long, required = true)]
        approve: bool,
    },
    /// Restore well-known folders to the current Linux user's personal directories.
    #[cfg(target_os = "linux")]
    RestoreHome {
        archive: PathBuf,
        #[arg(long, required = true)]
        approve: bool,
    },
    /// Convert a restored Chromium-family Bookmarks file into importable HTML.
    ExportBookmarks { source: PathBuf, output: PathBuf },
    /// Verify a signed publisher checksum list and check an ISO against it.
    #[cfg(target_os = "linux")]
    CheckSignedIso {
        image: PathBuf,
        sums: PathBuf,
        signature: PathBuf,
        publisher_keyring: PathBuf,
    },
    /// Preview or install explicitly selected Linux distribution packages.
    #[cfg(target_os = "linux")]
    InstallApps {
        #[arg(required = true)]
        packages: Vec<sapphire_migration::linux::Package>,
        #[arg(long)]
        approve: bool,
    },
    /// Set an explicitly selected local wallpaper in GNOME or Cinnamon.
    #[cfg(target_os = "linux")]
    SetWallpaper {
        image: PathBuf,
        #[arg(long, required = true)]
        approve: bool,
    },
    /// Seal a verified directory archive into a new passphrase-protected age file.
    #[cfg(feature = "encrypted-transport")]
    Seal { archive: PathBuf, output: PathBuf },
    /// Authenticate and open an age file into a new plaintext archive directory.
    #[cfg(feature = "encrypted-transport")]
    Unseal { input: PathBuf, archive: PathBuf },
    /// Match an ISO against a SHA-256 value from an authenticated publisher list.
    CheckIso { image: PathBuf, sha256: String },
}

fn main() {
    if let Err(error) = run(Arguments::parse()) {
        eprintln!("Sapphire: {error}");
        std::process::exit(1);
    }
}

fn run(arguments: Arguments) -> io::Result<()> {
    let cancel = AtomicBool::new(false);
    match arguments.command {
        Command::Scan { source } => {
            let report = scan_folder(source, &cancel)?;
            let estimate = analyzer::analyze(&report.files, &[scanner::Category::Personal]);
            println!(
                "{} files. {} skipped. Minimum {} bytes. Recommended {} bytes.",
                report.files.len(),
                report.skipped,
                estimate.minimum_bytes,
                estimate.recommended_bytes
            );
        }
        Command::Backup { source, archive } => {
            let source_path = std::path::absolute(&source)?;
            if !source_path.is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "Select an existing source directory.",
                ));
            }
            let canonical_source = source_path.canonicalize()?;
            let planned_archive = prospective_path(&archive)?;
            if planned_archive.starts_with(&canonical_source) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Select an archive outside the source tree.",
                ));
            }
            let report = scan_folder(source, &cancel)?;
            if report.skipped > 0 {
                return Err(io::Error::other(format!(
                    "Scan skipped {} entries. Review the source before backing up.",
                    report.skipped
                )));
            }
            let inputs = workflow::backup_inputs(&report.files, &[scanner::Category::Personal]);
            let manifest = storage::backup(&archive, &inputs, &cancel, |_| {})?;
            println!("Verified {} archived files.", manifest.files.len());
        }
        Command::Verify { archive } => {
            let manifest = storage::verify(&archive, &cancel, |_| {})?;
            println!("Verified {} archived files.", manifest.files.len());
        }
        Command::Restore {
            archive,
            destination,
            approve,
        } => {
            if !approve {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Pass --approve to restore files.",
                ));
            }
            let report = storage::restore(&archive, &destination, &cancel, |_| {})?;
            print_restore_report(report)?;
        }
        #[cfg(target_os = "linux")]
        Command::RestoreHome { archive, approve } => {
            if !approve {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Pass --approve to restore into your Linux personal folders.",
                ));
            }
            let report = workflow::restore_personal_folders(&archive, &cancel, |_| {})?;
            print_restore_report(report)?;
        }
        Command::ExportBookmarks { source, output } => {
            let count = sapphire_migration::bookmarks::export_bookmarks(&source, &output)?;
            println!("Exported {count} web bookmarks. Import the HTML file from your browser’s bookmark manager.");
        }
        #[cfg(target_os = "linux")]
        Command::CheckSignedIso {
            image,
            sums,
            signature,
            publisher_keyring,
        } => {
            workflow::signed_iso_checksum(&image, &sums, &signature, &publisher_keyring, &cancel)?;
            println!("The signed publisher list matches the ISO.");
        }
        #[cfg(target_os = "linux")]
        Command::InstallApps { packages, approve } => {
            let plan = sapphire_migration::linux::package_plan(&packages)?;
            println!("{plan}");
            if approve {
                sapphire_migration::linux::install(&plan, true)?;
            } else {
                sapphire_migration::linux::simulate_install(&plan)?;
            }
        }
        #[cfg(target_os = "linux")]
        Command::SetWallpaper { image, approve } => {
            sapphire_migration::linux::set_wallpaper(&image, approve)?;
            println!("Wallpaper applied to the current desktop.");
        }
        #[cfg(feature = "encrypted-transport")]
        Command::Seal { archive, output } => {
            use age::secrecy::{ExposeSecret, SecretString};

            let passphrase =
                SecretString::from(rpassword::prompt_password("New transport passphrase: ")?);
            let confirmation = SecretString::from(rpassword::prompt_password(
                "Confirm transport passphrase: ",
            )?);
            if passphrase.expose_secret() != confirmation.expose_secret() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "The passphrases did not match.",
                ));
            }
            sapphire_migration::encrypted::seal_archive(
                &archive,
                &output,
                passphrase.expose_secret().to_owned(),
                &cancel,
                |_| {},
            )?;
            println!(
                "Encrypted transport created. The original verified archive remains available."
            );
        }
        #[cfg(feature = "encrypted-transport")]
        Command::Unseal { input, archive } => {
            let passphrase = rpassword::prompt_password("Transport passphrase: ")?;
            let manifest = sapphire_migration::encrypted::unseal_archive(
                &input,
                &archive,
                passphrase,
                &cancel,
                |_| {},
            )?;
            println!(
                "Authenticated transport and verified {} archived files.",
                manifest.files.len()
            );
        }
        Command::CheckIso { image, sha256 } => {
            workflow::iso_checksum(&image, &sha256, &cancel, |_, _| {})?;
            println!("The ISO matches the supplied SHA-256 checksum.");
        }
    }
    Ok(())
}

fn prospective_path(path: &std::path::Path) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    for ancestor in absolute.ancestors() {
        if ancestor.exists() {
            let canonical = ancestor.canonicalize()?;
            let suffix = absolute
                .strip_prefix(ancestor)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
            return Ok(canonical.join(suffix));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "Archive volume unavailable.",
    ))
}

fn scan_folder(source: PathBuf, cancel: &AtomicBool) -> io::Result<scanner::ScanReport> {
    let source = std::path::absolute(source)?;
    if !source.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Select an existing source directory.",
        ));
    }
    let root = scanner::ScanRoot {
        source,
        destination: PathBuf::from("Personal"),
        category: scanner::Category::Personal,
    };
    Ok(scanner::scan(&[root], cancel, |_, _| {}))
}

fn print_restore_report(report: storage::RestoreReport) -> io::Result<()> {
    println!(
        "Restored {} files. {} already matched. {} conflicts.",
        report.restored,
        report.already_present,
        report.conflicts.len()
    );
    if !report.conflicts.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Choose an empty destination to recover conflicting files.",
        ));
    }
    Ok(())
}
