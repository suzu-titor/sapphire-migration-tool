use clap::{Parser, Subcommand};
use sapphire_migration::media::{
    self, DeviceIdentity, DisposableImageBackend, HostPhysicalBackend, MediaBackend, MediaError,
    WritePlan,
};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

#[derive(Parser)]
#[command(about = "Isolated installation-media inspection and guarded image writer")]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read-only inventory of connected physical disks (JSON).
    Inspect,
    /// Validate an ISO and target device identity, and optionally write with byte-for-byte readback.
    Write(Box<WriteArgs>),
}

#[derive(clap::Args)]
struct WriteArgs {
    #[arg(long)]
    image: PathBuf,
    #[arg(long)]
    sha256: String,
    #[arg(long)]
    disk: u32,
    #[arg(long)]
    expected_model: String,
    #[arg(long, default_value = "")]
    expected_serial: String,
    #[arg(long)]
    expected_bus: String,
    #[arg(long)]
    expected_capacity: u64,
    #[arg(long)]
    backup_archive: Option<PathBuf>,
    #[arg(long)]
    backup_disk: Option<u32>,
    #[arg(long, default_value = "")]
    confirm: String,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    approve: bool,
    /// Target a disposable local virtual disk image file instead of host physical storage.
    #[arg(long)]
    disposable_image: Option<PathBuf>,
}

fn main() {
    if let Err(error) = run(Arguments::parse()) {
        eprintln!("Sapphire Media Worker: {error}");
        std::process::exit(1);
    }
}

fn run(arguments: Arguments) -> Result<(), MediaError> {
    let cancel = AtomicBool::new(false);
    match arguments.command {
        Command::Inspect => {
            let backend = HostPhysicalBackend;
            let devices = backend.inspect_devices()?;
            let json = serde_json::to_string_pretty(&devices)
                .map_err(|error| MediaError::InvalidInput(error.to_string()))?;
            println!("{json}");
        }
        Command::Write(args) => {
            let WriteArgs {
                image,
                sha256,
                disk,
                expected_model,
                expected_serial,
                expected_bus,
                expected_capacity,
                backup_archive,
                backup_disk,
                confirm,
                dry_run,
                approve,
                disposable_image,
            } = *args;
            let (backend, device_path): (Box<dyn MediaBackend>, PathBuf) =
                if let Some(target_file) = disposable_image {
                    let metadata = target_file.metadata().map_err(MediaError::Io)?;
                    let backend = DisposableImageBackend {
                        device: DeviceIdentity {
                            number: disk,
                            device_path: target_file.clone(),
                            model: expected_model.clone(),
                            serial: expected_serial.clone(),
                            bus: "FileBackedVirtual".into(),
                            capacity_bytes: metadata.len(),
                            system: false,
                            access_paths: Vec::new(),
                        },
                        image_file: target_file.clone(),
                        host_system_drive: Some("C:".into()),
                    };
                    (Box::new(backend), target_file)
                } else {
                    (
                        Box::new(HostPhysicalBackend),
                        PathBuf::from(format!(r"\\.\PhysicalDrive{disk}")),
                    )
                };

            let plan = WritePlan {
                image_path: image,
                image_sha256: sha256,
                expected_device: DeviceIdentity {
                    number: disk,
                    device_path,
                    model: expected_model,
                    serial: expected_serial,
                    bus: expected_bus,
                    capacity_bytes: expected_capacity,
                    system: false,
                    access_paths: Vec::new(),
                },
                backup_archive_path: backup_archive,
                backup_disk_number: backup_disk,
                confirmation_token: confirm,
                dry_run,
            };

            let report = media::execute_write(backend.as_ref(), &plan, approve, &cancel, |_| {})?;
            let json = serde_json::to_string_pretty(&report)
                .map_err(|error| MediaError::InvalidInput(error.to_string()))?;
            println!("{json}");
        }
    }
    Ok(())
}
