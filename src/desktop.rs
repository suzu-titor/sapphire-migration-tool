#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop_theme;

use desktop_theme::{logo, palette, primary_button};
use eframe::egui::{self, RichText};
use sapphire_migration::scanner::{self, Category, ScanReport, ScanRoot};
use sapphire_migration::{analyzer, storage, workflow};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo-64.png"))
        .expect("decode the embedded Sapphire icon");
    let window_title =
        if cfg!(debug_assertions) && std::env::var_os("SAPPHIRE_UI_FIXTURE").is_some() {
            "Sapphire Migration Tool — Synthetic QA"
        } else {
            "Sapphire Migration Tool"
        };
    eframe::run_native(
        window_title,
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1040.0, 610.0])
                .with_min_inner_size([680.0, 480.0])
                .with_icon(icon),
            ..Default::default()
        },
        Box::new(|context| {
            desktop_theme::install(&context.egui_ctx);
            Ok(Box::new(App::default()))
        }),
    )
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Page {
    #[default]
    Welcome,
    Permission,
    Analysis,
    Compatibility,
    Review,
    Distribution,
    Destination,
    Restore,
    Install,
    Done,
}

const STAGES: [&str; 6] = [
    "Get started",
    "System scan",
    "Review your data",
    "Choose Linux",
    "Prepare installation",
    "Restore",
];

impl Page {
    fn stage(self) -> usize {
        match self {
            Self::Welcome => 0,
            Self::Permission => 1,
            Self::Analysis | Self::Compatibility | Self::Review => 2,
            Self::Distribution => 3,
            Self::Destination | Self::Install => 4,
            Self::Restore | Self::Done => 5,
        }
    }
}

enum Event {
    Progress(String, Option<f32>),
    ScanProgress { files: u64, bytes: u64 },
    Scanned(Vec<ScanRoot>, ScanReport, Vec<analyzer::Application>),
    BackedUp(usize),
    IsoMatched,
    BookmarksExported(usize),
    SessionSaved,
    Volumes(Vec<sapphire_migration::volumes::Volume>),
    Disks(Vec<sapphire_migration::volumes::Disk>),
    SessionLoaded(sapphire_migration::session::Session),
    Verified(usize),
    Restored(storage::RestoreReport),
    Failed(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Distribution {
    Ubuntu,
    Mint,
}

impl Distribution {
    fn name(self) -> &'static str {
        match self {
            Self::Ubuntu => "Ubuntu Desktop",
            Self::Mint => "Linux Mint Cinnamon",
        }
    }

    fn download(self) -> &'static str {
        match self {
            Self::Ubuntu => workflow::UBUNTU,
            Self::Mint => workflow::MINT,
        }
    }
}

#[derive(Default)]
struct App {
    page: Page,
    roots: Vec<ScanRoot>,
    additional_roots: Vec<ScanRoot>,
    inspect_steam_libraries: bool,
    report: Option<ScanReport>,
    scan_files: u64,
    scan_bytes: u64,
    show_settings: bool,
    migration_verified: bool,
    applications: Vec<analyzer::Application>,
    included: Vec<Category>,
    excluded_files: std::collections::HashSet<usize>,
    file_page: usize,
    estimate: Option<analyzer::Estimate>,
    target_estimate: Option<(u64, analyzer::Estimate)>,
    volumes: Vec<sapphire_migration::volumes::Volume>,
    disks: Vec<sapphire_migration::volumes::Disk>,
    archive: Option<PathBuf>,
    distribution: Option<Distribution>,
    restore_to: Option<PathBuf>,
    restore_failed: bool,
    busy: Option<(mpsc::Receiver<Event>, Option<Arc<AtomicBool>>)>,
    status: String,
    error: bool,
    progress: Option<f32>,
    verified: bool,
    acknowledged: bool,
    iso: Option<PathBuf>,
    iso_sha256: String,
    conflicts: Vec<PathBuf>,
}

impl App {
    fn start(&mut self, work: impl FnOnce(mpsc::Sender<Event>, Arc<AtomicBool>) + Send + 'static) {
        self.spawn(true, work);
    }

    fn start_simple(&mut self, work: impl FnOnce(mpsc::Sender<Event>) + Send + 'static) {
        self.spawn(false, move |sender, _| work(sender));
    }

    fn spawn(
        &mut self,
        cancellable: bool,
        work: impl FnOnce(mpsc::Sender<Event>, Arc<AtomicBool>) + Send + 'static,
    ) {
        let (sender, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        self.status = "Starting…".into();
        self.error = false;
        self.progress = None;
        self.busy = Some((receiver, cancellable.then_some(cancel)));
        thread::spawn(move || work(sender, worker_cancel));
    }

    fn poll(&mut self) {
        loop {
            let Some((receiver, cancel)) = &self.busy else {
                return;
            };
            let event = match receiver.try_recv() {
                Ok(event) => event,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Event::Failed(
                    "The operation ended unexpectedly. You can retry using the same destination."
                        .into(),
                ),
            };
            let canceled = cancel
                .as_ref()
                .is_some_and(|cancel| cancel.load(Ordering::Relaxed));
            match event {
                Event::Progress(status, fraction) if !canceled => {
                    self.status = status;
                    self.progress = fraction;
                    continue;
                }
                Event::ScanProgress { files, bytes } if !canceled => {
                    self.scan_files = files;
                    self.scan_bytes = bytes;
                    self.status = "Inspecting selected folders…".into();
                    continue;
                }
                Event::Progress(..) | Event::ScanProgress { .. } => continue,
                _ => {}
            }
            self.busy = None;
            self.progress = None;
            match event {
                Event::Scanned(roots, report, applications) => {
                    self.migration_verified = false;
                    self.roots = roots;
                    self.status.clear();
                    self.report = Some(report);
                    self.applications = applications;
                    self.included = Category::ALL
                        .iter()
                        .copied()
                        .filter(|category| category.included_by_default())
                        .collect();
                    self.excluded_files.clear();
                    self.file_page = 0;
                    self.estimate = None;
                    self.target_estimate = None;
                    self.archive = None;
                    self.disks.clear();
                    self.conflicts.clear();
                    self.restore_failed = false;
                    self.acknowledged = false;
                    self.page = Page::Analysis;
                }
                Event::Volumes(volumes) => {
                    self.volumes = volumes;
                    self.status.clear();
                }
                Event::Disks(disks) => {
                    self.disks = disks;
                    self.status = "Storage inventory refreshed.".into();
                }
                Event::SessionSaved => {
                    self.status = "Saved this scan and its selections locally.".into()
                }
                Event::SessionLoaded(session) => {
                    self.migration_verified = false;
                    self.roots = session.roots;
                    self.report = Some(session.report);
                    self.applications = session.applications;
                    self.included = session.included;
                    self.excluded_files = session.excluded_files;
                    self.estimate = None;
                    self.target_estimate = None;
                    self.conflicts.clear();
                    self.restore_failed = false;
                    self.acknowledged = false;
                    self.file_page = 0;
                    self.page = Page::Review;
                    self.status =
                        "Saved scan loaded. Run a new scan if your source folders have changed."
                            .into();
                }
                Event::IsoMatched => {
                    self.status = "The image matches the supplied SHA-256 checksum.".into()
                }
                Event::BookmarksExported(count) => {
                    self.status = format!("Exported {count} web bookmarks. Import the HTML file from the bookmark manager.");
                }
                Event::BackedUp(count) => {
                    self.migration_verified = true;
                    self.status = format!("{count} archived files passed verification.");
                    self.page = Page::Install;
                }
                Event::Verified(count) => {
                    self.status = format!("{count} archived files passed verification.");
                    self.verified = true;
                }
                Event::Restored(report) => {
                    self.restore_failed = false;
                    self.status = format!(
                        "{} files restored · {} already matched · {} conflicts",
                        report.restored,
                        report.already_present,
                        report.conflicts.len()
                    );
                    self.error = !report.conflicts.is_empty();
                    self.conflicts = report.conflicts;
                    self.page = Page::Done;
                }
                Event::Failed(message) => {
                    if self.page == Page::Restore && self.verified {
                        self.restore_failed = true;
                        self.page = Page::Done;
                    }
                    self.status = message;
                    self.error = true;
                }
                Event::Progress(..) | Event::ScanProgress { .. } => unreachable!(),
            }
        }
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        self.status.clear();
        self.error = false;
    }

    fn load_saved_migration(&mut self) {
        self.start_simple(|sender| {
            let result = sapphire_migration::session::load().map(Event::SessionLoaded);
            send_result(&sender, result);
        });
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        logo(ui, 52.0);
        ui.add_space(12.0);
        title(
            ui,
            "Make yourself at home.",
            "Bring your files, apps and preferences to Linux.",
        );
        let colors = palette(ui);
        surface(ui, |ui| {
            ui.horizontal(|ui| {
                info_icon(ui);
                ui.label(RichText::new("Private by design").strong());
            });
            ui.label(
                RichText::new(
                    "Sapphire scans locally and keeps migration data on the storage you choose.",
                )
                .color(colors.muted),
            );
        });
        ui.add_space(12.0);
        if cfg!(windows) && ui.add(primary_button("Start system scan")).clicked() {
            self.additional_roots.clear();
            self.inspect_steam_libraries = false;
            self.go(Page::Permission);
        }
        ui.horizontal_wrapped(|ui| {
            if (cfg!(windows) || self.report.is_some()) && ui.button("Resume migration").clicked() {
                if self.report.is_some() {
                    self.go(Page::Review);
                } else {
                    self.load_saved_migration();
                }
            }
            let restore = if cfg!(windows) {
                egui::Button::new("Restore from backup")
            } else {
                primary_button("Restore from backup")
            };
            if ui.add(restore).clicked() {
                self.archive = None;
                self.restore_to = None;
                self.restore_failed = false;
                self.conflicts.clear();
                self.verified = false;
                self.migration_verified = false;
                self.go(Page::Restore);
            }
        });
    }

    fn permission(&mut self, ui: &mut egui::Ui) {
        title(ui, "Choose what Sapphire can inspect", "Sapphire reads file names, sizes and application inventory to plan your move. Scanning leaves source files untouched. Save your scan and selections locally if you want to resume later.");
        ui.label("The standard scan covers your personal folders, supported bookmarks, game saves and settings. Add a drive or folder to include files stored elsewhere.");
        ui.label(RichText::new("A whole-drive scan skips Windows, other user profiles, hidden folders, and linked or cloud-only files.").color(palette(ui).muted));
        let mut remove_index = None;
        for (index, root) in self.additional_roots.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(root.source.display().to_string());
                if ui.small_button("Remove").clicked() {
                    remove_index = Some(index);
                }
            });
        }
        if let Some(index) = remove_index {
            self.additional_roots.remove(index);
        }
        if ui.button("Add a drive or folder…").clicked() {
            if let Some(source) = rfd::FileDialog::new().pick_folder() {
                if self
                    .additional_roots
                    .iter()
                    .any(|root| same_source(&root.source, &source))
                {
                    self.status = "That folder is already included in the scan.".into();
                    self.error = false;
                } else if let Some(base_destination) = scanner::additional_destination(&source) {
                    let destination =
                        unique_additional_destination(&self.additional_roots, base_destination);
                    self.additional_roots.push(ScanRoot {
                        source,
                        destination,
                        category: Category::Personal,
                    });
                    self.status.clear();
                    self.error = false;
                } else {
                    self.status = "Choose a named folder or a Windows drive root.".into();
                    self.error = true;
                }
            }
        }
        ui.checkbox(
            &mut self.inspect_steam_libraries,
            "Inspect known Steam libraries on additional drives",
        );
        if ui.add(primary_button("Allow scan")).clicked() {
            self.scan_files = 0;
            self.scan_bytes = 0;
            let additional = self.additional_roots.clone();
            let discover_steam = self.inspect_steam_libraries;
            self.start(move |sender, cancel| {
                #[cfg(debug_assertions)]
                let fixture = std::env::var_os("SAPPHIRE_UI_FIXTURE").is_some();
                #[cfg(not(debug_assertions))]
                let fixture = false;
                let saved_fixture = if fixture {
                    match sapphire_migration::session::load() {
                        Ok(session) => Some(session),
                        Err(error) => {
                            send_result(&sender, Err(error));
                            return;
                        }
                    }
                } else {
                    None
                };
                let mut roots = saved_fixture
                    .as_ref()
                    .map(|session| session.roots.clone())
                    .unwrap_or_else(scanner::default_roots);
                roots.extend(additional);
                let mut steam_skipped = false;
                if discover_steam && !fixture {
                    match scanner::steam_library_roots() {
                        Ok(libraries) => roots.extend(libraries),
                        Err(_) => steam_skipped = true,
                    }
                }
                let mut last = std::time::Instant::now();
                let mut report = scanner::scan(&roots, &cancel, |count, bytes| {
                    if last.elapsed() >= std::time::Duration::from_millis(100) {
                        let _ = sender.send(Event::ScanProgress {
                            files: count,
                            bytes,
                        });
                        last = std::time::Instant::now();
                    }
                });
                report.skipped = report.skipped.saturating_add(u64::from(steam_skipped));
                let _ = sender.send(Event::ScanProgress {
                    files: report.files.len() as u64,
                    bytes: report
                        .files
                        .iter()
                        .map(|file| file.bytes)
                        .fold(0u64, u64::saturating_add),
                });
                if report.canceled {
                    let _ = sender.send(Event::Failed(
                        "Scan canceled. You can start it again.".into(),
                    ));
                    return;
                }
                let _ = sender.send(Event::Progress(
                    "Reading installed applications…".into(),
                    None,
                ));
                let applications = saved_fixture
                    .map(|session| session.applications)
                    .unwrap_or_else(analyzer::installed_apps);
                if cancel.load(Ordering::Relaxed) {
                    let _ = sender.send(Event::Failed("Scan canceled.".into()));
                } else {
                    let _ = sender.send(Event::Scanned(roots, report, applications));
                }
            });
        }
        if ui.button("Back").clicked() {
            self.go(Page::Welcome);
        }
    }

    fn review(&mut self, ui: &mut egui::Ui) {
        title(
            ui,
            "Review your data",
            "Choose what to keep. Downloadable software, games and caches are excluded by default.",
        );
        let Some(report) = &self.report else { return };
        let estimate = self.estimate.get_or_insert_with(|| {
            analyzer::analyze_selection(&report.files, &self.included, &self.excluded_files)
        });
        storage_summary(ui, estimate);
        let mut changed = false;
        ui.label(RichText::new("Migration categories").size(17.0).strong());
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for row in &estimate.categories {
                let mut include = row.included;
                let response = ui
                    .horizontal(|ui| {
                        let check = ui.checkbox(&mut include, row.category.label());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{} files · {}", row.files, size(row.bytes)))
                                    .color(palette(ui).muted),
                            );
                        });
                        check
                    })
                    .inner;
                ui.separator();
                if response.changed() {
                    changed = true;
                    if include {
                        self.included.push(row.category);
                    } else {
                        self.included.retain(|category| *category != row.category);
                    }
                }
            }
        });
        ui.collapsing("Select individual files", |ui| {
            const PAGE_SIZE: usize = 50;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.file_page > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.file_page -= 1;
                }
                ui.label(format!(
                    "Page {} of {}",
                    self.file_page + 1,
                    report.files.len().div_ceil(PAGE_SIZE).max(1)
                ));
                if ui
                    .add_enabled(
                        (self.file_page + 1) * PAGE_SIZE < report.files.len(),
                        egui::Button::new("Next"),
                    )
                    .clicked()
                {
                    self.file_page += 1;
                }
            });
            let start = self.file_page * PAGE_SIZE;
            for (index, file) in report.files.iter().enumerate().skip(start).take(PAGE_SIZE) {
                let mut selected = !self.excluded_files.contains(&index);
                let label = format!("{} · {}", file.destination.display(), size(file.bytes));
                if ui
                    .add_enabled(
                        self.included.contains(&file.category),
                        egui::Checkbox::new(&mut selected, label),
                    )
                    .changed()
                {
                    changed = true;
                    if selected {
                        self.excluded_files.remove(&index);
                    } else {
                        self.excluded_files.insert(index);
                    }
                }
            }
        });
        if changed {
            self.estimate = None;
            ui.ctx().request_repaint();
        }
        if report.skipped > 0 {
            ui.label(format!("{} entries were skipped. Confirm your irreplaceable files are available locally and independently backed up before continuing.", report.skipped));
        }
        if ui.button("Save scan and selections").clicked() {
            let session = sapphire_migration::session::Session {
                roots: self.roots.clone(),
                report: report.clone(),
                applications: self.applications.clone(),
                included: self.included.clone(),
                excluded_files: self.excluded_files.clone(),
            };
            self.start_simple(move |sender| {
                let result =
                    sapphire_migration::session::save(&session).map(|()| Event::SessionSaved);
                send_result(&sender, result);
            });
        }
        let (back, next) = navigation(ui, "Continue to Linux", true);
        if next {
            self.go(Page::Distribution);
        }
        if back {
            self.go(Page::Compatibility);
        }
    }

    fn analysis(&mut self, ui: &mut egui::Ui) {
        title(ui, "Your migration plan", "Personal files and known settings are selected by default. You can review the choices before writing a backup.");
        if let Some(report) = &self.report {
            surface(ui, |ui| {
                metric(ui, "Files discovered", report.files.len().to_string());
                metric(
                    ui,
                    "Applications detected",
                    self.applications.len().to_string(),
                );
                metric(ui, "Entries skipped", report.skipped.to_string());
            });
            let estimate = self.estimate.get_or_insert_with(|| {
                analyzer::analyze_selection(&report.files, &self.included, &self.excluded_files)
            });
            storage_summary(ui, estimate);
        }
        let (back, next) = navigation(ui, "Review applications", true);
        if next {
            self.go(Page::Compatibility);
        }
        if back {
            self.go(Page::Welcome);
        }
    }

    fn compatibility(&mut self, ui: &mut egui::Ui) {
        title(ui, "Review your applications", "Sapphire records the application list and suggests installation channels when available. Windows executables require separate compatibility review.");
        if self.applications.is_empty() {
            ui.label("No application entries were found.");
        }
        let (back, next) = navigation(ui, "Continue to file selection", true);
        if next {
            self.go(Page::Review);
        }
        if back {
            self.go(Page::Analysis);
        }
        for app in &self.applications {
            ui.label(RichText::new(&app.name).strong());
            ui.label(
                RichText::new(format!("{} · {}", app.compatibility.label(), app.guidance))
                    .color(palette(ui).muted),
            );
            ui.separator();
        }
    }

    fn distribution(&mut self, ui: &mut egui::Ui) {
        title(ui, "Choose Linux", "Select a distribution for your installation plan. Full installer and restore testing is pending for both options.");
        for (distribution, desktop, requirements) in [
            (
                Distribution::Ubuntu,
                "GNOME",
                "26.04 LTS · 2 GHz dual-core CPU · 6 GB RAM · 25 GB disk · 8 GB USB",
            ),
            (
                Distribution::Mint,
                "Cinnamon",
                "22.3 · 2 GB RAM · 20 GB disk · 1024 × 768 display",
            ),
        ] {
            let colors = palette(ui);
            egui::Frame::new()
                .fill(if self.distribution == Some(distribution) {
                    colors.selected
                } else {
                    colors.surface
                })
                .stroke(egui::Stroke::new(1.0_f32, colors.border))
                .corner_radius(8)
                .inner_margin(16)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.radio_value(
                        &mut self.distribution,
                        Some(distribution),
                        RichText::new(distribution.name()).strong().size(17.0),
                    );
                    ui.label(
                        RichText::new(format!("{desktop} desktop · Validation pending"))
                            .color(colors.secondary_accent),
                    );
                    ui.label(RichText::new(requirements).color(colors.muted));
                    ui.hyperlink_to(
                        "Official downloads and requirements",
                        distribution.download(),
                    );
                    if distribution == Distribution::Mint {
                        ui.hyperlink_to(
                            "Linux Mint 22.3 release requirements",
                            "https://blog.linuxmint.com/?p=4981",
                        );
                    }
                });
        }
        let (back, next) = navigation(
            ui,
            "Continue to backup storage",
            self.distribution.is_some(),
        );
        if next {
            self.acknowledged = false;
            self.target_estimate = None;
            self.go(Page::Destination);
            self.find_drives();
        }
        if back {
            self.go(Page::Review);
        }
    }

    fn find_drives(&mut self) {
        self.start_simple(|sender| {
            let result = sapphire_migration::volumes::discover().map(Event::Volumes);
            send_result(&sender, result);
        });
    }

    fn destination(&mut self, ui: &mut egui::Ui) {
        title(ui, "Choose backup storage", "This drive stores the archive for the files already scanned. Choose the same location to resume an interrupted backup.");
        surface(ui, |ui| {
            metric(ui, "Operation", "Create and verify an archive");
            metric(ui, "Existing data", "Kept on both drives");
        });
        for volume in &self.volumes {
            let label = format!("{} {}", volume.root.display(), volume.label,);
            let path = volume.root.join("Sapphire Migration");
            if ui
                .selectable_label(self.archive.as_ref() == Some(&path), label)
                .clicked()
            {
                self.archive = Some(path);
                self.acknowledged = false;
            }
            ui.label(
                RichText::new(format!(
                    "{} available · {} capacity · {}",
                    size(volume.available),
                    size(volume.capacity),
                    volume.filesystem
                ))
                .color(palette(ui).muted),
            );
        }
        if ui.button("Refresh drives").clicked() {
            self.find_drives();
        }
        if ui.button("Choose storage folder…").clicked() {
            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                self.archive = Some(path.join("Sapphire Migration"));
                self.acknowledged = false;
            }
        }
        let mut capacity_ok = false;
        if let (Some(archive), Some(report)) = (&self.archive, &self.report) {
            ui.label(archive.display().to_string());
            if sapphire_migration::volumes::is_on_system_drive(archive) {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "This folder is on the Windows system drive. Installing Linux can erase this drive. Choose an external drive instead.",
                );
            }
            let already_committed = archive.join("manifest.json").exists();
            if already_committed {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "This folder already contains a completed migration archive. Verify it from Restore or choose a new folder.",
                );
            }
            match archive.parent().map(fs2::statvfs) {
                Some(Ok(stats)) => {
                    let available = stats.available_space();
                    let unit = stats.allocation_granularity();
                    if self
                        .target_estimate
                        .as_ref()
                        .is_none_or(|(cached_unit, _)| *cached_unit != unit)
                    {
                        self.target_estimate = Some((
                            unit,
                            analyzer::analyze_for_allocation_unit(
                                &report.files,
                                &self.included,
                                &self.excluded_files,
                                unit,
                            ),
                        ));
                    }
                    let estimate = &self.target_estimate.as_ref().unwrap().1;
                    ui.label(format!(
                        "{} available · {} recommended",
                        size(available),
                        size(estimate.recommended_bytes)
                    ));
                    if !already_committed {
                        let partial_resume = archive.exists();
                        capacity_ok = available >= estimate.minimum_bytes || partial_resume;
                        if available < estimate.minimum_bytes {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                if partial_resume {
                                    "Free space is below the full backup minimum. Resuming an existing partial archive may still succeed if most files are already copied."
                                } else {
                                    "This drive has less than the estimated minimum space."
                                },
                            );
                        }
                    }
                }
                _ => {
                    ui.label("Free space could not be checked.");
                }
            }
        }
        ui.checkbox(&mut self.acknowledged, "I selected separate backup storage and kept an independent copy of irreplaceable files.");
        let (back, next) = navigation(
            ui,
            "Create and verify backup",
            capacity_ok && self.acknowledged,
        );
        if next {
            let archive = self.archive.clone().unwrap();
            let report = self.report.as_ref().unwrap();
            if self.volumes.iter().any(|volume| {
                archive.starts_with(&volume.root) && volume.filesystem.eq_ignore_ascii_case("FAT32")
            }) && report.files.iter().enumerate().any(|(index, file)| {
                self.included.contains(&file.category)
                    && !self.excluded_files.contains(&index)
                    && file.bytes > u32::MAX as u64
            }) {
                self.status = "FAT32 cannot store a selected file larger than 4 GiB. Choose another drive or change your selection.".into();
                self.error = true;
                return;
            }
            if self
                .roots
                .iter()
                .any(|root| inside_source(&archive, &root.source))
            {
                self.status = "Choose a destination outside the scan folders.".into();
                self.error = true;
                return;
            }
            let inputs = report
                .files
                .iter()
                .enumerate()
                .filter(|(index, file)| {
                    self.included.contains(&file.category) && !self.excluded_files.contains(index)
                })
                .map(|(_, file)| storage::BackupInput {
                    source: file.source.clone(),
                    relative_path: file.destination.clone(),
                })
                .collect::<Vec<_>>();
            if inputs.is_empty() {
                self.status = "Select at least one file category with available files.".into();
                self.error = true;
                return;
            }
            let metadata = serde_json::json!({"application_inventory": self.applications, "skipped_entries": report.skipped, "target_distribution": self.distribution.map(Distribution::name)});
            self.start(move |sender, cancel| {
                let result = storage::backup_with_metadata(
                    &archive,
                    &inputs,
                    metadata,
                    &cancel,
                    progress(&sender),
                );
                send_result(
                    &sender,
                    result.map(|manifest| Event::BackedUp(manifest.files.len())),
                );
            });
        }
        if back {
            self.go(Page::Distribution);
        }
    }

    fn restore(&mut self, ui: &mut egui::Ui) {
        title(ui, "Restore personal files", "Select a Sapphire migration folder and verify it before choosing where your files will go. Existing files with different contents are kept.");
        if ui.add(primary_button("Choose migration folder…")).clicked() {
            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                self.archive = Some(path);
                self.restore_to = None;
                self.verified = false;
                self.status.clear();
            }
        }
        if let Some(archive) = self.archive.clone() {
            ui.label(archive.display().to_string());
            if ui.add(primary_button("Verify archive")).clicked() {
                self.verified = false;
                self.start(move |sender, cancel| {
                    let result = storage::verify(&archive, &cancel, progress(&sender));
                    send_result(
                        &sender,
                        result.map(|manifest| Event::Verified(manifest.files.len())),
                    );
                });
            } else if self.verified {
                #[cfg(target_os = "linux")]
                if ui.button("Approve restore to my Linux personal folders").on_hover_text(
                    "Known folders go into your Linux home. Files without a matching folder go into Sapphire Restored Files."
                ).clicked() {
                    let archive = archive.clone();
                    self.start(move |sender, cancel| {
                        let result = workflow::restore_personal_folders(&archive, &cancel, progress(&sender));
                        send_result(&sender, result.map(Event::Restored));
                    });
                    return;
                }
                if ui
                    .button("Choose parent folder for restored files…")
                    .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        self.restore_to = Some(path.join("Sapphire Restored Files"));
                    }
                }
                if let Some(destination) = self.restore_to.clone() {
                    ui.label(destination.display().to_string());
                    if ui
                        .add(primary_button("Approve and restore files"))
                        .clicked()
                    {
                        self.start(move |sender, cancel| {
                            let result = storage::restore(
                                &archive,
                                &destination,
                                &cancel,
                                progress(&sender),
                            );
                            send_result(&sender, result.map(Event::Restored));
                        });
                    }
                }
            }
        }
        if ui.button("Back").clicked() {
            self.go(Page::Welcome);
        }
    }

    fn install(&mut self, ui: &mut egui::Ui) {
        title(ui, "Your archive is verified", "Keep the backup drive separate from the installation USB. Prepare installation media with your distribution’s official guide, and disconnect the backup drive before running the installer.");
        surface(ui, |ui| {
            metric(ui, "Drive inspection", "Read only");
            metric(ui, "USB preparation", "Use the official installation guide");
            ui.colored_label(ui.visuals().warn_fg_color, "The USB writing tool can erase its selected device. Check the model and capacity before confirming in that tool.");
        });
        if let Some(distribution) = self.distribution {
            ui.hyperlink_to(distribution.name(), distribution.download());
            match distribution {
                Distribution::Ubuntu => ui.hyperlink_to(
                    "Ubuntu installation guide",
                    "https://ubuntu.com/desktop/docs/en/26.04/tutorial/install-ubuntu-desktop/",
                ),
                Distribution::Mint => ui.hyperlink_to(
                    "Linux Mint installation guide",
                    "https://linuxmint-installation-guide.readthedocs.io/en/latest/",
                ),
            };
        }
        if cfg!(windows)
            && ui
                .button("Review connected installation and backup drives")
                .clicked()
        {
            self.start_simple(|sender| {
                send_result(
                    &sender,
                    sapphire_migration::volumes::physical_disks().map(Event::Disks),
                )
            });
        }
        if !self.disks.is_empty() {
            let backup_disk = self.archive.as_deref().and_then(|archive| {
                sapphire_migration::volumes::disk_containing(&self.disks, archive)
            });
            for disk in &self.disks {
                let purpose = if backup_disk == Some(disk.number) && disk.system {
                    "Windows system and migration backup"
                } else if backup_disk == Some(disk.number) {
                    "Migration backup"
                } else if disk.system {
                    "Windows system"
                } else {
                    "Connected storage"
                };
                ui.label(format!(
                    "Disk {} · {} · {} · {} · {} · {}",
                    disk.number,
                    disk.model,
                    size(disk.capacity),
                    disk.bus,
                    disk.health,
                    purpose
                ));
                if !disk.serial.is_empty() {
                    ui.label(format!("Device serial {}", disk.serial));
                }
            }
            if self
                .disks
                .iter()
                .any(|disk| disk.system && backup_disk == Some(disk.number))
            {
                ui.colored_label(ui.visuals().warn_fg_color, "The backup is on the Windows system disk. Copy it to a separate drive and verify that copy before installing Linux.");
            }
            if backup_disk.is_none() {
                ui.label("Windows did not identify the backup disk in this inventory. Disconnect the backup drive before preparing the installation USB.");
            }
        }
        ui.collapsing("Check an existing ISO image", |ui| {
            ui.hyperlink_to(
                "Authenticate Ubuntu checksums",
                "https://documentation.ubuntu.com/security/software-integrity/image-verification/",
            );
            ui.hyperlink_to(
                "Authenticate Linux Mint checksums",
                "https://linuxmint-installation-guide.readthedocs.io/en/latest/verify.html",
            );
            if ui.button("Choose ISO file…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("ISO image", &["iso"])
                    .pick_file()
                {
                    self.iso = Some(path);
                    self.status.clear();
                }
            }
            if let Some(path) = self.iso.clone() {
                ui.label(path.display().to_string());
                ui.label("SHA-256 from the authenticated publisher list");
                ui.text_edit_singleline(&mut self.iso_sha256);
                if ui.button("Compare checksum").clicked() {
                    let expected = self.iso_sha256.trim().to_owned();
                    self.start(move |sender, cancel| {
                        let mut last = std::time::Instant::now();
                        let result =
                            workflow::iso_checksum(&path, &expected, &cancel, |n, total| {
                                if last.elapsed() >= std::time::Duration::from_millis(100) {
                                    let percent =
                                        (total > 0).then(|| (n as f32 / total as f32).min(1.0));
                                    let _ = sender.send(Event::Progress(
                                        format!("Checked {}", size(n)),
                                        percent,
                                    ));
                                    last = std::time::Instant::now();
                                }
                            });
                        send_result(&sender, result.map(|_| Event::IsoMatched));
                    });
                }
            }
        });
        ui.label("Sapphire’s Windows-to-Linux installation workflow is awaiting disposable-VM validation. Keep the verified archive for restoration.");
        if ui.button("Return to welcome").clicked() {
            self.go(Page::Welcome);
        }
    }

    fn done(&mut self, ui: &mut egui::Ui) {
        if self.restore_failed {
            title(ui, "Restore could not finish", "Check the message below and retry from the same verified archive. Sapphire keeps the archive and files that were already restored.");
            if ui.add(primary_button("Back to restore")).clicked() {
                self.restore_failed = false;
                self.go(Page::Restore);
            }
            return;
        }
        if self.conflicts.is_empty() {
            title(ui, "Restoration complete", "Sapphire verified the restored files. Keep your migration archive for future recovery.");
        } else {
            title(ui, "Some files need your attention", "Existing files were preserved. Restore into an empty folder to access the conflicting files.");
            ui.collapsing("Show conflicting paths", |ui| {
                for path in self.conflicts.iter().take(100) {
                    ui.label(path.display().to_string());
                }
                if self.conflicts.len() > 100 {
                    ui.label(format!(
                        "{} additional conflicts",
                        self.conflicts.len() - 100
                    ));
                }
            });
        }
        if ui.button("Export restored browser bookmarks…").clicked() {
            let input = rfd::FileDialog::new()
                .set_title("Select a restored Bookmarks file")
                .pick_file();
            if let Some(input) = input {
                if let Some(output) = rfd::FileDialog::new()
                    .set_file_name("Sapphire Bookmarks.html")
                    .save_file()
                {
                    self.start_simple(move |sender| {
                        let result =
                            sapphire_migration::bookmarks::export_bookmarks(&input, &output)
                                .map(Event::BookmarksExported);
                        send_result(&sender, result);
                    });
                }
            }
        }
        if ui.button("Return to welcome").clicked() {
            self.go(Page::Welcome);
        }
    }

    fn operation(&mut self, ui: &mut egui::Ui) {
        let cancellable = self
            .busy
            .as_ref()
            .is_some_and(|(_, cancel)| cancel.is_some());
        let heading = match self.page {
            Page::Permission => "Scanning your system",
            Page::Destination if cancellable => "Preparing your backup",
            Page::Destination => "Looking for backup storage",
            Page::Restore if self.verified => "Restoring your files",
            Page::Restore => "Verifying your backup",
            Page::Install if cancellable => "Checking the installation image",
            Page::Install => "Reading connected drives",
            Page::Welcome => "Opening your saved migration",
            Page::Review => "Saving your selections",
            Page::Done => "Exporting bookmarks",
            _ => "Migration in progress",
        };
        title(
            ui,
            heading,
            if cancellable {
                "You can cancel and retry the operation using the same folders."
            } else {
                "Sapphire will return to the current step when this operation finishes."
            },
        );
        surface(ui, |ui| {
            if let Some(fraction) = self.progress {
                ui.add(egui::ProgressBar::new(fraction.clamp(0.0, 1.0)).show_percentage());
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(&self.status);
                });
            }
            if self.page == Page::Permission {
                metric(ui, "Files discovered", self.scan_files.to_string());
                metric(ui, "Data discovered", size(self.scan_bytes));
                ui.label("Application inventory and transferable storage estimates follow the file scan.");
            }
        });
        if let Some((_, Some(cancel))) = &self.busy {
            if ui
                .add_enabled(!cancel.load(Ordering::Relaxed), egui::Button::new("Cancel"))
                .clicked()
            {
                cancel.store(true, Ordering::Relaxed);
                self.status = "Canceling…".into();
            }
        }
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let colors = ctx.style().visuals.panel_fill;
        let width = (ctx.screen_rect().width() * 0.23).clamp(162.0, 224.0);
        let compact = ctx.screen_rect().height() < 590.0;
        egui::SidePanel::left("migration_stages")
            .resizable(false)
            .exact_width(width)
            .frame(egui::Frame::new().fill(colors).inner_margin(14))
            .show(ctx, |ui| {
                let colors = palette(ui);
                if compact {
                    ui.spacing_mut().item_spacing.y = 5.0;
                }
                ui.painter()
                    .rect_filled(ui.max_rect().expand(14.0), 0.0, colors.sidebar);
                ui.horizontal(|ui| {
                    logo(ui, 32.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Sapphire").size(20.0).strong());
                        ui.label(
                            RichText::new("Migration Tool")
                                .size(12.0)
                                .color(colors.muted),
                        );
                    });
                });
                ui.add_space(if compact { 12.0 } else { 22.0 });
                for (stage, label) in STAGES.into_iter().enumerate() {
                    let current = self.page.stage() == stage && self.page != Page::Done;
                    let complete = match stage {
                        0 => self.page != Page::Welcome,
                        1 => {
                            self.report.is_some()
                                && !matches!(self.page, Page::Welcome | Page::Permission)
                        }
                        2 => {
                            self.report.is_some()
                                && matches!(
                                    self.page,
                                    Page::Distribution | Page::Destination | Page::Install
                                )
                        }
                        3 => {
                            self.distribution.is_some()
                                && matches!(self.page, Page::Destination | Page::Install)
                        }
                        4 => {
                            self.migration_verified
                                && matches!(self.page, Page::Install | Page::Restore | Page::Done)
                        }
                        5 => {
                            self.page == Page::Done
                                && self.conflicts.is_empty()
                                && !self.restore_failed
                        }
                        _ => false,
                    };
                    stage_row(ui, stage, label, current, complete, compact);
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    if ui.button("Settings and help").clicked() {
                        self.show_settings = true;
                    }
                    ui.separator();
                });
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        if self.busy.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.sidebar(ctx);
        egui::CentralPanel::default().show(ctx, |ui| {
            let wide = ui.available_width() >= 700.0;
            let margin = if wide { 40 } else { 22 };
            egui::ScrollArea::vertical()
                .id_salt(("stage_content", self.page as u8, self.busy.is_some()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(margin, 30))
                        .show(ui, |ui| {
                            let content_width = ui.available_width().min(800.0);
                            ui.set_max_width(content_width);
                            ui.set_min_width(content_width);
                            if self.busy.is_some() {
                                self.operation(ui);
                            } else {
                                match self.page {
                                    Page::Welcome => self.welcome(ui),
                                    Page::Permission => self.permission(ui),
                                    Page::Analysis => self.analysis(ui),
                                    Page::Compatibility => self.compatibility(ui),
                                    Page::Review => self.review(ui),
                                    Page::Distribution => self.distribution(ui),
                                    Page::Destination => self.destination(ui),
                                    Page::Restore => self.restore(ui),
                                    Page::Install => self.install(ui),
                                    Page::Done => self.done(ui),
                                }
                            }
                            if !self.status.is_empty()
                                && (self.busy.is_none() || self.progress.is_some())
                            {
                                ui.add_space(8.0);
                                let color = if self.error {
                                    ui.visuals().error_fg_color
                                } else {
                                    palette(ui).secondary_accent
                                };
                                surface(ui, |ui| {
                                    ui.colored_label(color, &self.status);
                                });
                            }
                        });
                });
        });
        if self.show_settings {
            egui::Window::new("Settings and help")
                .open(&mut self.show_settings)
                .collapsible(false)
                .default_width(380.0)
                .show(ctx, |ui| {
                    ui.label(RichText::new("Appearance").strong());
                    egui::widgets::global_theme_preference_buttons(ui);
                    ui.separator();
                    ui.label("Resume an interrupted backup using the same source and archive. Keep a separate copy of irreplaceable files.");
                    if cfg!(windows) && self.busy.is_none() && ui.button("Open saved migration").clicked() {
                        ui.data_mut(|data| data.insert_temp(egui::Id::new("load_saved_migration"), true));
                    }
                });
            if ctx
                .data_mut(|data| data.remove_temp::<bool>(egui::Id::new("load_saved_migration")))
                .unwrap_or(false)
            {
                self.show_settings = false;
                self.load_saved_migration();
            }
        }
    }
}

fn title(ui: &mut egui::Ui, heading: &str, description: &str) {
    let size = if ui.available_width() >= 570.0 {
        35.0
    } else {
        29.0
    };
    ui.label(RichText::new(heading).font(egui::FontId::new(size, desktop_theme::display_family())));
    ui.label(
        RichText::new(description)
            .size(16.0)
            .color(palette(ui).muted),
    );
    ui.add_space(14.0);
}

fn surface(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let colors = palette(ui);
    egui::Frame::new()
        .fill(colors.surface)
        .stroke(egui::Stroke::new(1.0_f32, colors.border))
        .corner_radius(8)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            content(ui);
        });
}

fn info_icon(ui: &mut egui::Ui) {
    // Lucide info, scaled from its 24-point coordinate system.
    let (rect, _) = ui.allocate_exact_size(egui::vec2(19.0, 19.0), egui::Sense::hover());
    let at = |x, y| rect.min + egui::vec2(x, y) * (19.0 / 24.0);
    let color = palette(ui).accent;
    let stroke = egui::Stroke::new(1.4_f32, color);
    ui.painter().circle_stroke(rect.center(), 7.9, stroke);
    ui.painter()
        .line_segment([at(12.0, 16.0), at(12.0, 12.0)], stroke);
    ui.painter().circle_filled(at(12.0, 8.0), 0.8, color);
}

fn stage_row(
    ui: &mut egui::Ui,
    index: usize,
    label: &str,
    current: bool,
    complete: bool,
    compact: bool,
) {
    let colors = palette(ui);
    let fill = if current {
        colors.selected
    } else {
        egui::Color32::TRANSPARENT
    };
    egui::Frame::new()
        .fill(fill)
        .corner_radius(7)
        .inner_margin(if compact { 4 } else { 7 })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                let stroke = if current || complete {
                    colors.accent
                } else {
                    colors.border
                };
                ui.painter()
                    .circle_stroke(rect.center(), 10.0, egui::Stroke::new(1.0_f32, stroke));
                let ink = if current || complete {
                    colors.secondary_accent
                } else {
                    colors.muted
                };
                if complete && !current {
                    // Lucide check, scaled from its 24-point coordinate system.
                    let at = |x, y| rect.min + egui::vec2(x, y) * (22.0 / 24.0);
                    ui.painter().add(egui::Shape::line(
                        vec![at(20.0, 6.0), at(9.0, 17.0), at(4.0, 12.0)],
                        egui::Stroke::new(1.5_f32, ink),
                    ));
                } else {
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        (index + 1).to_string(),
                        egui::FontId::proportional(11.0),
                        ink,
                    );
                }
                let status = if current {
                    "Current"
                } else if complete {
                    "Complete"
                } else {
                    "Upcoming"
                };
                let response = ui.label(RichText::new(label).size(13.0).color(if current {
                    colors.text
                } else {
                    colors.muted
                }));
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Label,
                        true,
                        format!("{label}, {status}"),
                    )
                });
            });
        });
}

fn navigation(ui: &mut egui::Ui, next: &str, enabled: bool) -> (bool, bool) {
    ui.add_space(10.0);
    ui.separator();
    ui.horizontal(|ui| {
        let back = ui.button("Back").clicked();
        let next = ui
            .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled(enabled, primary_button(next)).clicked()
            })
            .inner;
        (back, next)
    })
    .inner
}

fn metric(ui: &mut egui::Ui, label: &str, value: impl Into<String>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(label).color(palette(ui).muted));
        ui.label(RichText::new(value.into()).strong());
    });
}

fn storage_summary(ui: &mut egui::Ui, estimate: &analyzer::Estimate) {
    let colors = palette(ui);
    surface(ui, |ui| {
        ui.label(RichText::new("Estimated storage").size(17.0).strong());
        let (bar, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.0), egui::Sense::hover());
        ui.painter().rect_filled(bar, 4.0, colors.border);
        let total = estimate
            .included_bytes
            .saturating_add(estimate.excluded_bytes);
        if total > 0 && estimate.included_bytes > 0 {
            let ratio = (estimate.included_bytes as f64 / total as f64) as f32;
            ui.painter().rect_filled(
                egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * ratio, 8.0)),
                4.0,
                colors.accent,
            );
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{} selected", size(estimate.included_bytes)))
                    .color(colors.secondary_accent)
                    .strong(),
            );
            ui.label(
                RichText::new(format!("{} excluded", size(estimate.excluded_bytes)))
                    .color(colors.muted),
            );
        });
        ui.label(format!(
            "{} minimum · {} recommended",
            size(estimate.minimum_bytes),
            size(estimate.recommended_bytes)
        ));
        let downloads = estimate
            .categories
            .iter()
            .filter(|row| {
                !row.included && matches!(row.category, Category::Software | Category::Games)
            })
            .fold(0u64, |sum, row| sum.saturating_add(row.bytes));
        if downloads > 0 {
            ui.label(
                RichText::new(format!(
                    "{} of downloadable apps and games excluded",
                    size(downloads)
                ))
                .color(colors.muted),
            );
        }
    });
    ui.add_space(8.0);
}

fn size(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / 1024.0_f64.powi(2))
    } else {
        format!("{:.2} GiB", bytes as f64 / 1024.0_f64.powi(3))
    }
}

fn send_result(sender: &mpsc::Sender<Event>, result: std::io::Result<Event>) {
    let _ = sender.send(result.unwrap_or_else(|error| Event::Failed(error.to_string())));
}

fn same_source(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(
                b.to_string_lossy()
                    .replace('/', "\\")
                    .trim_end_matches('\\'),
            )
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn unique_additional_destination(existing: &[ScanRoot], base: PathBuf) -> PathBuf {
    let collides = |candidate: &Path| {
        let candidate = candidate
            .to_string_lossy()
            .replace('\\', "/")
            .to_lowercase();
        existing.iter().any(|root| {
            root.destination
                .to_string_lossy()
                .replace('\\', "/")
                .to_lowercase()
                == candidate
        })
    };
    if !collides(&base) {
        return base;
    }
    let parent = base.parent().map(Path::to_path_buf).unwrap_or_default();
    let name = base
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Folder".into());
    for index in 2.. {
        let candidate = parent.join(format!("{name} ({index})"));
        if !collides(&candidate) {
            return candidate;
        }
    }
    base
}

fn inside_source(archive: &Path, source: &Path) -> bool {
    let Ok(source) = source.canonicalize() else {
        return false;
    };
    let Some(parent) = archive.parent() else {
        return true;
    };
    parent
        .canonicalize()
        .map_or(true, |parent| parent.starts_with(&source))
        || archive
            .canonicalize()
            .is_ok_and(|archive| archive.starts_with(source))
}

fn progress(sender: &mpsc::Sender<Event>) -> impl FnMut(storage::Progress) + '_ {
    let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
    move |progress| {
        if last.elapsed() >= std::time::Duration::from_millis(100) {
            let phase = match progress.phase {
                storage::Phase::Backup => "Copying",
                storage::Phase::Verify => "Verifying",
                storage::Phase::Restore => "Restoring",
            };
            let percent = (progress.total_files > 0)
                .then(|| progress.completed_files as f32 / progress.total_files as f32);
            let _ = sender.send(Event::Progress(
                format!(
                    "{phase} · {} of {} files · {}",
                    progress.completed_files,
                    progress.total_files,
                    size(progress.processed_bytes)
                ),
                percent,
            ));
            last = std::time::Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disambiguates_additional_folders_with_matching_names() {
        let first = ScanRoot::new(
            r"D:\Work",
            PathBuf::from("Additional folders").join("Work"),
            Category::Personal,
        );
        let second = unique_additional_destination(
            std::slice::from_ref(&first),
            PathBuf::from("Additional folders").join("Work"),
        );
        assert_eq!(second, PathBuf::from("Additional folders").join("Work (2)"));
    }
}
