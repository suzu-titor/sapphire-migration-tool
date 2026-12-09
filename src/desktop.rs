#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop_theme;

use desktop_theme::{
    app_title, body, button_text, display_family, eyebrow, lerp_color, logo, mono_caption,
    mono_pill, page_heading, palette, palette_for_ctx, pill, primary_button, secondary_button,
    section_title, set_reduce_motion, subtle_button, supporting, Tone,
};
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, FontId, RichText, Shape, Stroke};
use sapphire_migration::analyzer::{self, Compatibility};
use sapphire_migration::scanner::{self, Category, ScanReport, ScanRoot, ScannedFile};
use sapphire_migration::{storage, workflow};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

const TRANSITION_SECS: f32 = 0.16;
const FILE_PAGE_SIZE: usize = 50;
const APP_PAGE_SIZE: usize = 25;

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo-64.png"))
        .expect("decode the embedded Sapphire icon");
    let window_title =
        if cfg!(debug_assertions) && std::env::var_os("SAPPHIRE_UI_FIXTURE").is_some() {
            "Sapphire Migration Tool — Synthetic QA"
        } else {
            "Sapphire Migration Tool"
        };
    let reduce_motion = system_prefers_reduced_motion();
    eframe::run_native(
        window_title,
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1080.0, 660.0])
                .with_min_inner_size([680.0, 480.0])
                .with_icon(icon),
            ..Default::default()
        },
        Box::new(move |context| {
            desktop_theme::install(&context.egui_ctx, reduce_motion);
            Ok(Box::new(App::new(reduce_motion)))
        }),
    )
}

#[cfg(windows)]
fn system_prefers_reduced_motion() -> bool {
    if std::env::var_os("SAPPHIRE_REDUCE_MOTION").is_some() {
        return true;
    }
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut i32,
            f_win_ini: u32,
        ) -> i32;
    }
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    let mut client_area_animation: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut client_area_animation, 0)
    };
    ok != 0 && client_area_animation == 0
}

#[cfg(not(windows))]
fn system_prefers_reduced_motion() -> bool {
    std::env::var_os("SAPPHIRE_REDUCE_MOTION").is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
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
    const fn stage(self) -> usize {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum AppFilter {
    #[default]
    All,
    Ready,
    Alternatives,
    Unverified,
}

impl AppFilter {
    const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Ready => "Linux ready",
            Self::Alternatives => "Alternatives",
            Self::Unverified => "Unverified",
        }
    }

    const fn matches(self, compatibility: Compatibility) -> bool {
        match self {
            Self::All => true,
            Self::Ready => matches!(
                compatibility,
                Compatibility::Native
                    | Compatibility::PackageManager
                    | Compatibility::Flatpak
                    | Compatibility::OfficialDownload
                    | Compatibility::Web
            ),
            Self::Alternatives => matches!(compatibility, Compatibility::Alternative),
            Self::Unverified => matches!(
                compatibility,
                Compatibility::WineUnverified | Compatibility::Unknown
            ),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Distribution {
    Ubuntu,
    Mint,
}

impl Distribution {
    const fn name(self) -> &'static str {
        match self {
            Self::Ubuntu => "Ubuntu Desktop",
            Self::Mint => "Linux Mint Cinnamon",
        }
    }

    const fn release_label(self) -> &'static str {
        match self {
            Self::Ubuntu => "26.04 LTS · GNOME",
            Self::Mint => "22.3 · Cinnamon",
        }
    }

    const fn summary(self) -> &'static str {
        match self {
            Self::Ubuntu => {
                "Modern GNOME desktop workflow with broad laptop and workstation hardware support and five-year LTS security maintenance."
            }
            Self::Mint => {
                "Familiar traditional panel and start-menu layout designed for a calm transition from Windows with low memory overhead."
            }
        }
    }

    const fn specs(self) -> &'static [&'static str] {
        match self {
            Self::Ubuntu => &["2 GHz dual-core CPU", "6 GB RAM", "25 GB disk", "8 GB USB"],
            Self::Mint => &[
                "64-bit x86 CPU",
                "2 GB RAM",
                "20 GB disk",
                "1024 × 768 display",
            ],
        }
    }

    const fn download(self) -> &'static str {
        match self {
            Self::Ubuntu => workflow::UBUNTU,
            Self::Mint => workflow::MINT,
        }
    }
}

#[derive(Default)]
struct App {
    page: Page,
    reduce_motion: bool,
    page_entered_at: Option<Instant>,
    roots: Vec<ScanRoot>,
    additional_roots: Vec<ScanRoot>,
    inspect_steam_libraries: bool,
    report: Option<ScanReport>,
    scan_files: u64,
    scan_bytes: u64,
    show_settings: bool,
    migration_verified: bool,
    applications: Vec<analyzer::Application>,
    app_search: String,
    app_filter: AppFilter,
    app_page: usize,
    included: Vec<Category>,
    excluded_files: HashSet<usize>,
    file_search: String,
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
    fn new(reduce_motion: bool) -> Self {
        Self {
            reduce_motion,
            ..Self::default()
        }
    }

    fn anim_time(&self) -> f32 {
        if self.reduce_motion {
            0.0
        } else {
            TRANSITION_SECS
        }
    }

    fn set_page(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.page_entered_at = (!self.reduce_motion).then(Instant::now);
        }
    }

    fn go(&mut self, page: Page) {
        self.set_page(page);
        self.status.clear();
        self.error = false;
    }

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
                    self.error = false;
                    self.report = Some(report);
                    self.applications = applications;
                    self.app_search.clear();
                    self.app_filter = AppFilter::All;
                    self.app_page = 0;
                    self.included = Category::ALL
                        .iter()
                        .copied()
                        .filter(|category| category.included_by_default())
                        .collect();
                    self.excluded_files.clear();
                    self.file_search.clear();
                    self.file_page = 0;
                    self.estimate = None;
                    self.target_estimate = None;
                    self.archive = None;
                    self.restore_to = None;
                    self.verified = false;
                    self.disks.clear();
                    self.conflicts.clear();
                    self.restore_failed = false;
                    self.acknowledged = false;
                    self.set_page(Page::Analysis);
                }
                Event::Volumes(volumes) => {
                    self.volumes = volumes;
                    self.status.clear();
                    self.error = false;
                }
                Event::Disks(disks) => {
                    self.disks = disks;
                    self.status = "Storage inventory refreshed.".into();
                    self.error = false;
                }
                Event::SessionSaved => {
                    self.status = "Saved this scan and its selections locally.".into();
                    self.error = false;
                }
                Event::SessionLoaded(session) => {
                    let (included, excluded_files) = sanitize_loaded_selection(
                        &session.included,
                        &session.excluded_files,
                        session.report.files.len(),
                    );
                    self.migration_verified = false;
                    self.roots = session.roots;
                    self.report = Some(session.report);
                    self.applications = session.applications;
                    self.app_search.clear();
                    self.app_filter = AppFilter::All;
                    self.app_page = 0;
                    self.included = included;
                    self.excluded_files = excluded_files;
                    self.file_search.clear();
                    self.file_page = 0;
                    self.estimate = None;
                    self.target_estimate = None;
                    self.archive = None;
                    self.disks.clear();
                    self.restore_to = None;
                    self.verified = false;
                    self.conflicts.clear();
                    self.restore_failed = false;
                    self.acknowledged = false;
                    self.set_page(Page::Review);
                    self.status =
                        "Saved scan loaded. Run a new scan if your source folders have changed."
                            .into();
                    self.error = false;
                }
                Event::IsoMatched => {
                    self.status = "The image matches the supplied SHA-256 checksum.".into();
                    self.error = false;
                }
                Event::BookmarksExported(count) => {
                    self.status = format!(
                        "Exported {count} web bookmarks. Import the HTML file from your browser bookmark manager."
                    );
                    self.error = false;
                }
                Event::BackedUp(count) => {
                    self.migration_verified = true;
                    self.status = format!("{count} archived files passed verification.");
                    self.error = false;
                    self.set_page(Page::Install);
                }
                Event::Verified(count) => {
                    self.status = format!("{count} archived files passed verification.");
                    self.error = false;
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
                    self.set_page(Page::Done);
                }
                Event::Failed(message) => {
                    if self.page == Page::Restore && self.verified {
                        self.restore_failed = true;
                        self.set_page(Page::Done);
                    }
                    self.status = message;
                    self.error = true;
                }
                Event::Progress(..) | Event::ScanProgress { .. } => unreachable!(),
            }
        }
    }

    fn load_saved_migration(&mut self) {
        self.start_simple(|sender| {
            let result = sapphire_migration::session::load().map(Event::SessionLoaded);
            send_result(&sender, result);
        });
    }

    fn welcome(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        ui.horizontal(|ui| {
            logo(ui, if compact { 34.0 } else { 40.0 });
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(eyebrow("Local Windows-to-Linux Migration").color(colors.muted));
                ui.label(
                    supporting("New operating system. Same digital life.")
                        .color(colors.text_secondary),
                );
            });
        });
        ui.add_space(if compact { 8.0 } else { 14.0 });
        page_header(
            ui,
            None,
            "Make yourself at home.",
            "Transfer your personal files, application inventory, and browser bookmarks to Linux through a verified local archive.",
            compact,
        );

        card(ui, |ui| {
            if cfg!(windows) {
                ui.horizontal(|ui| {
                    ui.label(section_title("Start a new migration").color(colors.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        pill(ui, "Read-only scan", Tone::Accent);
                    });
                });
                ui.add_space(2.0);
                ui.label(
                    supporting(
                        "Inspect your folders, bookmarks, and installed software to estimate required backup storage before touching external media.",
                    )
                    .color(colors.text_secondary),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add(primary_button(ui, "Start system scan")).clicked() {
                        self.additional_roots.clear();
                        self.inspect_steam_libraries = false;
                        self.go(Page::Permission);
                    }
                    if ui.add(secondary_button(ui, "Resume migration")).clicked() {
                        if self.report.is_some() {
                            self.go(Page::Review);
                        } else {
                            self.load_saved_migration();
                        }
                    }
                    if ui
                        .add(secondary_button(ui, "Restore from backup"))
                        .clicked()
                    {
                        self.reset_restore_flow();
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label(section_title("Restore on Linux").color(colors.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        pill(ui, "SHA-256 verified", Tone::Success);
                    });
                });
                ui.add_space(2.0);
                ui.label(
                    supporting(
                        "Validate a Sapphire migration archive from your backup drive and restore selected files without overwriting existing work.",
                    )
                    .color(colors.text_secondary),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add(primary_button(ui, "Restore from backup")).clicked() {
                        self.reset_restore_flow();
                    }
                    if self.report.is_some()
                        && ui.add(secondary_button(ui, "Resume migration")).clicked()
                    {
                        self.go(Page::Review);
                    }
                });
            }
        });

        ui.add_space(if compact { 6.0 } else { 10.0 });
        subtle_card(ui, |ui| {
            ui.horizontal(|ui| {
                shield_icon(ui, colors.accent);
                ui.label(section_title("Private by design").color(colors.text));
            });
            ui.add_space(4.0);
            if ui.available_width() >= 560.0 {
                ui.columns(3, |cols| {
                    assurance_column(
                        &mut cols[0],
                        "100% local execution",
                        "No cloud uploads, accounts, telemetry, or external AI classification.",
                    );
                    assurance_column(
                        &mut cols[1],
                        "Source files untouched",
                        "Scanning and backup read your folders without modifying or deleting originals.",
                    );
                    assurance_column(
                        &mut cols[2],
                        "Cryptographic readback",
                        "Every archived file is verified against its SHA-256 manifest digest.",
                    );
                });
            } else {
                ui.label(
                    supporting(
                        "Sapphire runs entirely offline, leaves Windows source files untouched, and verifies every archived file with SHA-256 readback.",
                    )
                    .color(colors.text_secondary),
                );
            }
        });

        self.status_banner(ui);
    }

    fn reset_restore_flow(&mut self) {
        self.archive = None;
        self.restore_to = None;
        self.restore_failed = false;
        self.conflicts.clear();
        self.verified = false;
        self.migration_verified = false;
        self.go(Page::Restore);
    }

    fn permission(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        page_header(
            ui,
            Some("Step 2 · Inspection scope"),
            "Choose what Sapphire can inspect",
            "Sapphire reads filenames, sizes, and installed application metadata to build your migration plan. Source files are never modified.",
            compact,
        );

        if ui.available_width() >= 560.0 {
            ui.columns(2, |cols| {
                card(&mut cols[0], |ui| {
                    ui.horizontal(|ui| {
                        folder_icon(ui, colors.accent);
                        ui.label(section_title("Included in standard scan").color(colors.text));
                    });
                    ui.add_space(4.0);
                    ui.label(
                        supporting(
                            "Desktop, Documents, Downloads, Pictures, Music, Videos, project directories, supported browser bookmarks, and local game saves.",
                        )
                        .color(colors.text_secondary),
                    );
                });
                subtle_card(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        shield_icon(ui, colors.muted);
                        ui.label(section_title("Skipped automatically").color(colors.text));
                    });
                    ui.add_space(4.0);
                    ui.label(
                        supporting(
                            "Windows system directories, other user accounts, hidden system folders, symbolic links or junctions, and cloud-only placeholders.",
                        )
                        .color(colors.muted),
                    );
                });
            });
        } else {
            card(ui, |ui| {
                ui.label(section_title("Standard scan scope").color(colors.text));
                ui.label(
                    supporting(
                        "Covers personal folders, bookmarks, game saves, and settings while skipping Windows system paths, other profiles, links, and cloud-only files.",
                    )
                    .color(colors.text_secondary),
                );
            });
        }

        ui.add_space(4.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(section_title("Additional drives and folders").color(colors.text));
                    ui.label(
                        supporting(
                            "Include personal archives or workspaces stored on secondary drives.",
                        )
                        .color(colors.muted),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(secondary_button(ui, "Add a drive or folder…"))
                        .clicked()
                    {
                        if let Some(source) = rfd::FileDialog::new().pick_folder() {
                            if self
                                .additional_roots
                                .iter()
                                .any(|root| same_source(&root.source, &source))
                            {
                                self.status = "That folder is already included in the scan.".into();
                                self.error = false;
                            } else if let Some(base_destination) =
                                scanner::additional_destination(&source)
                            {
                                let destination = unique_additional_destination(
                                    &self.additional_roots,
                                    base_destination,
                                );
                                self.additional_roots.push(ScanRoot {
                                    source,
                                    destination,
                                    category: Category::Personal,
                                });
                                self.status.clear();
                                self.error = false;
                            } else {
                                self.status =
                                    "Choose a named folder or a Windows drive root.".into();
                                self.error = true;
                            }
                        }
                    }
                });
            });

            if !self.additional_roots.is_empty() {
                ui.add_space(6.0);
                let mut remove_index = None;
                for (index, root) in self.additional_roots.iter().enumerate() {
                    egui::Frame::new()
                        .fill(colors.surface_subtle)
                        .stroke(Stroke::new(1.0_f32, colors.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    mono_caption(root.source.display().to_string())
                                        .color(colors.text),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.add(subtle_button(ui, "Remove")).clicked() {
                                            remove_index = Some(index);
                                        }
                                        mono_pill(ui, &root.destination.display().to_string());
                                    },
                                );
                            });
                        });
                }
                if let Some(index) = remove_index {
                    self.additional_roots.remove(index);
                }
            }
        });

        ui.add_space(4.0);
        subtle_card(ui, |ui| {
            ui.checkbox(
                &mut self.inspect_steam_libraries,
                body("Inspect known Steam libraries on additional drives").color(colors.text),
            );
            ui.label(
                supporting(
                    "Identifies local mods, screenshots, and non-cloud game data while keeping large downloadable game binaries excluded by default.",
                )
                .color(colors.muted),
            );
        });

        self.status_banner(ui);

        let (back, allow) = navigation(ui, "Allow scan", true);
        if allow {
            self.start_system_scan();
        }
        if back {
            self.go(Page::Welcome);
        }
    }

    fn start_system_scan(&mut self) {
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
            let mut last = Instant::now();
            let mut report = scanner::scan(&roots, &cancel, |count, bytes| {
                if last.elapsed() >= Duration::from_millis(100) {
                    let _ = sender.send(Event::ScanProgress {
                        files: count,
                        bytes,
                    });
                    last = Instant::now();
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

    fn analysis(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        page_header(
            ui,
            Some("Step 3 · Migration summary"),
            "Your migration plan",
            "Personal files, bookmarks, and application settings are selected by default. Review software compatibility and customize file categories before writing a backup.",
            compact,
        );

        if let Some(report) = &self.report {
            if ui.available_width() >= 540.0 {
                ui.columns(3, |cols| {
                    metric_card(
                        &mut cols[0],
                        "Files discovered",
                        &report.files.len().to_string(),
                        "Portable files indexed",
                        Tone::Accent,
                    );
                    metric_card(
                        &mut cols[1],
                        "Applications detected",
                        &self.applications.len().to_string(),
                        "Inventory & Linux channels",
                        Tone::Neutral,
                    );
                    metric_card(
                        &mut cols[2],
                        "Entries skipped",
                        &report.skipped.to_string(),
                        if report.skipped == 0 {
                            "No links or cloud placeholders"
                        } else {
                            "Links, cloud, or restricted items"
                        },
                        if report.skipped == 0 {
                            Tone::Neutral
                        } else {
                            Tone::Warning
                        },
                    );
                });
            } else {
                card(ui, |ui| {
                    metric_inline(ui, "Files discovered", report.files.len().to_string());
                    metric_inline(
                        ui,
                        "Applications detected",
                        self.applications.len().to_string(),
                    );
                    metric_inline(ui, "Entries skipped", report.skipped.to_string());
                });
            }
            ui.add_space(6.0);
            let anim_time = self.anim_time();
            let estimate = self.estimate.get_or_insert_with(|| {
                analyzer::analyze_selection(&report.files, &self.included, &self.excluded_files)
            });
            storage_summary(ui, estimate, anim_time);

            if report.skipped > 0 {
                banner(
                    ui,
                    Tone::Warning,
                    "Some entries were skipped during read-only discovery",
                    &format!(
                        "{} symbolic links, junctions, cloud-only placeholders, or inaccessible entries were skipped. Ensure irreplaceable cloud files are available locally.",
                        report.skipped
                    ),
                );
            } else {
                subtle_card(ui, |ui| {
                    ui.label(
                        supporting(
                            "Next, review how your installed Windows applications map to native Linux packages, official releases, or alternatives.",
                        )
                        .color(colors.muted),
                    );
                });
            }
        }

        self.status_banner(ui);

        let (back, next) = navigation(ui, "Review applications", true);
        if next {
            self.go(Page::Compatibility);
        }
        if back {
            self.go(Page::Welcome);
        }
    }

    fn compatibility(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        page_header(
            ui,
            Some("Step 3 · Application & game compatibility"),
            "Review your applications",
            "Sapphire records your software inventory in the migration manifest and suggests official Linux channels. Windows executables are never copied blindly.",
            compact,
        );

        if self.applications.is_empty() {
            subtle_card(ui, |ui| {
                ui.label(
                    body("No installed application entries were reported during this scan.")
                        .color(colors.text_secondary),
                );
            });
        } else {
            subtle_card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    search_icon(ui, colors.muted);
                    let search_width = (ui.available_width() - 90.0).clamp(160.0, 320.0);
                    let edited = ui.add_sized(
                        [search_width, 30.0],
                        egui::TextEdit::singleline(&mut self.app_search)
                            .hint_text("Filter applications or publishers…"),
                    );
                    if edited.changed() {
                        self.app_page = 0;
                    }
                    if !self.app_search.is_empty() && ui.add(subtle_button(ui, "Clear")).clicked() {
                        self.app_search.clear();
                        self.app_page = 0;
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for filter in [
                        AppFilter::All,
                        AppFilter::Ready,
                        AppFilter::Alternatives,
                        AppFilter::Unverified,
                    ] {
                        let count = self
                            .applications
                            .iter()
                            .filter(|app| filter.matches(app.compatibility))
                            .count();
                        let selected = self.app_filter == filter;
                        let chip_text = format!("{} ({count})", filter.label());
                        let button = egui::Button::new(
                            RichText::new(chip_text)
                                .font(FontId::new(12.0, display_family()))
                                .color(if selected {
                                    colors.accent
                                } else {
                                    colors.text_secondary
                                }),
                        )
                        .fill(if selected {
                            colors.accent_subtle
                        } else {
                            colors.surface
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if selected {
                                colors.accent_border
                            } else {
                                colors.border
                            },
                        ))
                        .corner_radius(CornerRadius::same(5));
                        if ui.add(button).clicked() {
                            self.app_filter = filter;
                            self.app_page = 0;
                        }
                    }
                });
            });

            let filtered =
                filtered_application_indices(&self.applications, &self.app_search, self.app_filter);
            let total_pages = filtered.len().div_ceil(APP_PAGE_SIZE).max(1);
            self.app_page = self.app_page.min(total_pages - 1);

            ui.add_space(4.0);
            if filtered.is_empty() {
                subtle_card(ui, |ui| {
                    ui.label(
                        supporting("No applications match the active search filter.")
                            .color(colors.muted),
                    );
                });
            } else {
                if total_pages > 1 {
                    ui.horizontal(|ui| {
                        ui.label(
                            supporting(format!(
                                "Showing {} of {} matching applications",
                                filtered.len().min(APP_PAGE_SIZE),
                                filtered.len()
                            ))
                            .color(colors.muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    self.app_page + 1 < total_pages,
                                    subtle_button(ui, "Next"),
                                )
                                .clicked()
                            {
                                self.app_page += 1;
                            }
                            ui.label(
                                mono_caption(format!(
                                    "Page {} / {}",
                                    self.app_page + 1,
                                    total_pages
                                ))
                                .color(colors.text_secondary),
                            );
                            if ui
                                .add_enabled(self.app_page > 0, subtle_button(ui, "Previous"))
                                .clicked()
                            {
                                self.app_page -= 1;
                            }
                        });
                    });
                }

                card(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let start = self.app_page * APP_PAGE_SIZE;
                    let page_slice: Vec<usize> = filtered
                        .into_iter()
                        .skip(start)
                        .take(APP_PAGE_SIZE)
                        .collect();
                    let slice_len = page_slice.len();
                    for (pos, app_index) in page_slice.into_iter().enumerate() {
                        let app = &self.applications[app_index];
                        let (badge_label, tone) = compatibility_badge(app.compatibility);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(&app.name)
                                            .font(FontId::new(14.5, display_family()))
                                            .color(colors.text),
                                    );
                                    if let Some(version) = &app.version {
                                        ui.label(mono_caption(version).color(colors.muted));
                                    }
                                    if let Some(publisher) = &app.publisher {
                                        ui.label(
                                            supporting(format!("· {publisher}"))
                                                .color(colors.muted),
                                        );
                                    }
                                });
                                ui.label(supporting(&app.guidance).color(colors.text_secondary));
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    pill(ui, badge_label, tone);
                                },
                            );
                        });
                        if pos + 1 < slice_len {
                            hairline(ui);
                        }
                    }
                });
            }
        }

        self.status_banner(ui);

        let (back, next) = navigation(ui, "Continue to file selection", true);
        if next {
            self.go(Page::Review);
        }
        if back {
            self.go(Page::Analysis);
        }
    }

    fn review(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        page_header(
            ui,
            Some("Step 3 · Data selection"),
            "Review your data",
            "Choose which categories and individual files to transfer. Downloadable installers, full game binaries, and caches stay excluded unless you opt in.",
            compact,
        );

        let anim_time = self.anim_time();
        let Some(report) = &self.report else { return };
        let estimate = self.estimate.get_or_insert_with(|| {
            analyzer::analyze_selection(&report.files, &self.included, &self.excluded_files)
        });
        storage_summary(ui, estimate, anim_time);

        let mut save_clicked = false;
        ui.horizontal(|ui| {
            ui.label(section_title("Migration categories").color(colors.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(secondary_button(ui, "Save scan and selections"))
                    .clicked()
                {
                    save_clicked = true;
                }
            });
        });

        let mut changed = false;
        card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let row_count = estimate.categories.len();
            for (pos, row) in estimate.categories.iter().enumerate() {
                let mut include = row.included;
                let label_color = if include {
                    colors.text
                } else {
                    colors.text_secondary
                };
                let check_response = ui
                    .horizontal(|ui| {
                        let check = ui.checkbox(
                            &mut include,
                            RichText::new(row.category.label())
                                .font(FontId::new(14.0, display_family()))
                                .color(label_color),
                        );
                        ui.label(supporting(category_hint(row.category)).color(colors.muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            mono_pill(ui, &format!("{} files · {}", row.files, size(row.bytes)));
                        });
                        check
                    })
                    .inner;
                if pos + 1 < row_count {
                    hairline(ui);
                }
                if check_response.changed() {
                    changed = true;
                    if include {
                        if !self.included.contains(&row.category) {
                            self.included.push(row.category);
                        }
                    } else {
                        self.included.retain(|category| *category != row.category);
                    }
                }
            }
        });

        ui.add_space(4.0);
        subtle_card(ui, |ui| {
            ui.collapsing(
                RichText::new("Select individual files")
                    .font(FontId::new(14.0, display_family()))
                    .color(colors.text),
                |ui| {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        search_icon(ui, colors.muted);
                        let input_width = (ui.available_width() - 90.0).clamp(150.0, 320.0);
                        let edited = ui.add_sized(
                            [input_width, 28.0],
                            egui::TextEdit::singleline(&mut self.file_search)
                                .hint_text("Filter files by path or filename…"),
                        );
                        if edited.changed() {
                            self.file_page = 0;
                        }
                        if !self.file_search.is_empty()
                            && ui.add(subtle_button(ui, "Clear")).clicked()
                        {
                            self.file_search.clear();
                            self.file_page = 0;
                        }
                    });

                    let matching = filtered_file_indices(&report.files, &self.file_search);
                    let total_pages = matching.len().div_ceil(FILE_PAGE_SIZE).max(1);
                    self.file_page = self.file_page.min(total_pages - 1);

                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(self.file_page > 0, subtle_button(ui, "Previous"))
                            .clicked()
                        {
                            self.file_page -= 1;
                        }
                        ui.label(
                            mono_caption(format!(
                                "Page {} of {} ({} matching)",
                                self.file_page + 1,
                                total_pages,
                                matching.len()
                            ))
                            .color(colors.text_secondary),
                        );
                        if ui
                            .add_enabled(
                                self.file_page + 1 < total_pages,
                                subtle_button(ui, "Next"),
                            )
                            .clicked()
                        {
                            self.file_page += 1;
                        }
                    });

                    ui.add_space(4.0);
                    let start = self.file_page * FILE_PAGE_SIZE;
                    for index in matching.into_iter().skip(start).take(FILE_PAGE_SIZE) {
                        let file = &report.files[index];
                        let category_enabled = self.included.contains(&file.category);
                        let mut selected = !self.excluded_files.contains(&index);
                        let label =
                            format!("{} · {}", file.destination.display(), size(file.bytes));
                        if ui
                            .add_enabled(
                                category_enabled,
                                egui::Checkbox::new(&mut selected, mono_caption(label)),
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
                },
            );
        });

        if changed {
            self.estimate = None;
            self.target_estimate = None;
            ui.ctx().request_repaint();
        }

        if report.skipped > 0 {
            ui.add_space(4.0);
            banner(
                ui,
                Tone::Warning,
                "Skipped entries notice",
                &format!(
                    "{} entries were skipped during scanning. Confirm your irreplaceable files are available locally and independently backed up before continuing.",
                    report.skipped
                ),
            );
        }

        if save_clicked {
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
            return;
        }

        self.status_banner(ui);

        let (back, next) = navigation(ui, "Continue to Linux", true);
        if next {
            self.go(Page::Distribution);
        }
        if back {
            self.go(Page::Compatibility);
        }
    }

    fn distribution(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        page_header(
            ui,
            Some("Step 4 · Target Linux distribution"),
            "Choose Linux",
            "Select a distribution for your installation plan. Full disposable-VM installer and first-boot restoration validation is pending for both distributions.",
            compact,
        );

        let anim_time = self.anim_time();
        for distribution in [Distribution::Ubuntu, Distribution::Mint] {
            let is_selected = self.distribution == Some(distribution);
            let id = ui.make_persistent_id(("distro_card", distribution.name()));
            let active_t = ui.ctx().animate_bool_with_time(id, is_selected, anim_time);
            let fill = lerp_color(colors.surface, colors.accent_subtle, active_t);
            let border = lerp_color(colors.border, colors.accent, active_t);

            egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(
                    if is_selected { 1.5_f32 } else { 1.0_f32 },
                    border,
                ))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(if compact { 12 } else { 16 }))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.radio_value(
                            &mut self.distribution,
                            Some(distribution),
                            RichText::new(distribution.name())
                                .font(FontId::new(16.0, display_family()))
                                .color(colors.text),
                        );
                        ui.label(mono_caption(distribution.release_label()).color(colors.accent));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            pill(ui, "Validation pending", Tone::Warning);
                        });
                    });
                    ui.add_space(4.0);
                    if ui
                        .add(
                            egui::Label::new(
                                supporting(distribution.summary()).color(colors.text_secondary),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .clicked()
                    {
                        self.distribution = Some(distribution);
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for spec in distribution.specs() {
                            mono_pill(ui, spec);
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.hyperlink_to(
                            supporting("Official downloads and requirements"),
                            distribution.download(),
                        );
                        if distribution == Distribution::Mint {
                            ui.label(supporting("·").color(colors.muted));
                            ui.hyperlink_to(
                                supporting("Linux Mint 22.3 release requirements"),
                                "https://blog.linuxmint.com/?p=4981",
                            );
                        }
                    });
                });
            ui.add_space(4.0);
        }

        self.status_banner(ui);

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

    fn destination(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        page_header(
            ui,
            Some("Step 5 · Verified backup storage"),
            "Choose backup storage",
            "Select an external storage drive to hold your verified migration archive. Choosing an existing partial archive folder resumes where it stopped.",
            compact,
        );

        subtle_card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pill(ui, "Create & SHA-256 verify", Tone::Accent);
                pill(ui, "Non-destructive to existing files", Tone::Success);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(secondary_button(ui, "Choose storage folder…"))
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new().pick_folder() {
                            self.archive = Some(path.join("Sapphire Migration"));
                            self.acknowledged = false;
                            self.status.clear();
                            self.error = false;
                        }
                    }
                    if ui.add(subtle_button(ui, "Refresh drives")).clicked() {
                        self.find_drives();
                    }
                });
            });
        });

        ui.add_space(4.0);
        if self.volumes.is_empty() {
            subtle_card(ui, |ui| {
                ui.horizontal(|ui| {
                    drive_icon(ui, colors.muted);
                    ui.label(
                        supporting(
                            "No removable or secondary drives were detected automatically. Connect an external drive and click Refresh drives, or choose a folder manually.",
                        )
                        .color(colors.muted),
                    );
                });
            });
        } else {
            let anim_time = self.anim_time();
            for volume in &self.volumes {
                let path = volume.root.join("Sapphire Migration");
                let is_selected = self.archive.as_ref() == Some(&path);
                let id = ui.make_persistent_id(("volume_card", &volume.root));
                let active_t = ui.ctx().animate_bool_with_time(id, is_selected, anim_time);
                let fill = lerp_color(colors.surface, colors.accent_subtle, active_t);
                let stroke_color = lerp_color(colors.border, colors.accent, active_t);
                let display_name = if volume.label.trim().is_empty() {
                    format!("{} External Volume", volume.root.display())
                } else {
                    format!("{} {}", volume.root.display(), volume.label)
                };

                egui::Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(
                        if is_selected { 1.5_f32 } else { 1.0_f32 },
                        stroke_color,
                    ))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            drive_icon(
                                ui,
                                if is_selected {
                                    colors.accent
                                } else {
                                    colors.text_secondary
                                },
                            );
                            if ui
                                .selectable_label(
                                    is_selected,
                                    RichText::new(&display_name)
                                        .font(FontId::new(14.5, display_family()))
                                        .color(colors.text),
                                )
                                .clicked()
                            {
                                self.archive = Some(path.clone());
                                self.acknowledged = false;
                                self.status.clear();
                                self.error = false;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let fs_tone = if volume.filesystem.eq_ignore_ascii_case("FAT32")
                                    {
                                        Tone::Warning
                                    } else {
                                        Tone::Neutral
                                    };
                                    pill(ui, &volume.filesystem, fs_tone);
                                },
                            );
                        });
                        ui.add_space(6.0);
                        let used = volume.capacity.saturating_sub(volume.available);
                        let used_ratio = if volume.capacity > 0 {
                            (used as f64 / volume.capacity as f64) as f32
                        } else {
                            0.0
                        };
                        progress_track(ui, used_ratio, 6.0, colors.accent);
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                mono_caption(format!(
                                    "{} available of {}",
                                    size(volume.available),
                                    size(volume.capacity)
                                ))
                                .color(colors.text_secondary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        mono_caption(path.display().to_string())
                                            .color(colors.muted),
                                    );
                                },
                            );
                        });
                    });
                ui.add_space(4.0);
            }
        }

        let mut capacity_ok = false;
        let mut fat32_blocked = false;
        let mut overlaps_source = false;

        if let (Some(archive), Some(report)) = (&self.archive, &self.report) {
            card(ui, |ui| {
                ui.label(eyebrow("Selected archive folder").color(colors.muted));
                ui.label(mono_caption(archive.display().to_string()).color(colors.text));

                overlaps_source = self
                    .roots
                    .iter()
                    .any(|root| paths_overlap(archive, &root.source));
                if overlaps_source {
                    ui.add_space(6.0);
                    banner(
                        ui,
                        Tone::Danger,
                        "Destination overlaps scanned source folders",
                        "Choose a backup location completely outside every scanned folder so the archive never copies into or encloses a scanned source.",
                    );
                }

                if sapphire_migration::volumes::is_on_system_drive(archive) {
                    ui.add_space(6.0);
                    banner(
                        ui,
                        Tone::Warning,
                        "Folder is on the Windows system drive",
                        "Installing Linux can erase this internal disk. Select a separate external USB or backup drive instead.",
                    );
                }

                let already_committed = archive.join("manifest.json").exists();
                if already_committed {
                    ui.add_space(6.0);
                    banner(
                        ui,
                        Tone::Warning,
                        "Completed migration archive already present",
                        "This folder already contains a committed manifest.json. Verify it from Restore or choose a new destination folder.",
                    );
                }

                let on_fat32 = self.volumes.iter().any(|volume| {
                    archive.starts_with(&volume.root)
                        && volume.filesystem.eq_ignore_ascii_case("FAT32")
                });
                let has_over_4gib = report.files.iter().enumerate().any(|(index, file)| {
                    self.included.contains(&file.category)
                        && !self.excluded_files.contains(&index)
                        && file.bytes > u32::MAX as u64
                });
                fat32_blocked = on_fat32 && has_over_4gib;
                if fat32_blocked {
                    ui.add_space(6.0);
                    banner(
                        ui,
                        Tone::Danger,
                        "FAT32 4 GiB file size limit exceeded",
                        "FAT32 cannot store a selected file larger than 4 GiB. Choose an NTFS or exFAT drive, or exclude files above 4 GiB.",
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
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            mono_pill(ui, &format!("{} available", size(available)));
                            mono_pill(ui, &format!("{} minimum", size(estimate.minimum_bytes)));
                            mono_pill(
                                ui,
                                &format!("{} recommended", size(estimate.recommended_bytes)),
                            );
                        });
                        if !already_committed {
                            let partial_resume = archive.exists();
                            capacity_ok = available >= estimate.minimum_bytes || partial_resume;
                            if available < estimate.minimum_bytes {
                                ui.add_space(6.0);
                                if partial_resume {
                                    banner(
                                        ui,
                                        Tone::Warning,
                                        "Low free space for partial resume",
                                        "Free space is below the full backup minimum. Resuming an existing partial archive may still succeed if most files are already copied.",
                                    );
                                } else {
                                    banner(
                                        ui,
                                        Tone::Danger,
                                        "Insufficient drive capacity",
                                        "This drive has less free space than the estimated minimum archive allocation.",
                                    );
                                }
                            }
                        }
                    }
                    _ => {
                        ui.add_space(4.0);
                        ui.label(
                            supporting("Free space could not be checked for this location.")
                                .color(colors.muted),
                        );
                    }
                }
            });
        }

        ui.add_space(4.0);
        subtle_card(ui, |ui| {
            ui.checkbox(
                &mut self.acknowledged,
                body("I selected separate backup storage and kept an independent copy of irreplaceable files.")
                    .color(colors.text),
            );
        });

        self.status_banner(ui);

        let can_create = capacity_ok && !fat32_blocked && !overlaps_source && self.acknowledged;
        let (back, next) = navigation(ui, "Create and verify backup", can_create);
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
                .any(|root| paths_overlap(&archive, &root.source))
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
            let metadata = serde_json::json!({
                "application_inventory": self.applications,
                "skipped_entries": report.skipped,
                "target_distribution": self.distribution.map(Distribution::name),
            });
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

    fn install(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        page_header(
            ui,
            Some("Step 5 · Archive verified & media preparation"),
            "Your archive is verified",
            "Keep your backup drive separate from your bootable installation USB. Prepare the USB using your distribution’s official guide, and unplug the backup drive before running the OS installer.",
            compact,
        );

        if !self.status.is_empty() {
            banner(
                ui,
                if self.error {
                    Tone::Danger
                } else {
                    Tone::Success
                },
                if self.error {
                    "Verification check reported an issue"
                } else {
                    "SHA-256 readback verification passed"
                },
                &self.status,
            );
            ui.add_space(4.0);
        }

        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pill(ui, "Drive inspection: Read-only", Tone::Neutral);
                pill(
                    ui,
                    "USB preparation: Official distribution guide",
                    Tone::Accent,
                );
            });
            ui.add_space(6.0);
            banner(
                ui,
                Tone::Warning,
                "Verify target device before flashing USB media",
                "The USB writing tool will erase its selected device. Confirm the physical model, bus, and capacity before writing, and keep your backup drive disconnected during OS installation.",
            );
            if let Some(distribution) = self.distribution {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.hyperlink_to(
                        button_text(distribution.name()).color(colors.accent),
                        distribution.download(),
                    );
                    ui.label(supporting("·").color(colors.muted));
                    match distribution {
                        Distribution::Ubuntu => ui.hyperlink_to(
                            supporting("Ubuntu installation guide"),
                            "https://ubuntu.com/desktop/docs/en/26.04/tutorial/install-ubuntu-desktop/",
                        ),
                        Distribution::Mint => ui.hyperlink_to(
                            supporting("Linux Mint installation guide"),
                            "https://linuxmint-installation-guide.readthedocs.io/en/latest/",
                        ),
                    };
                });
            }
        });

        if cfg!(windows) {
            ui.add_space(4.0);
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(section_title("Physical disk inventory").color(colors.text));
                        ui.label(
                            supporting("Distinguish your internal system drive, backup drive, and USB target.")
                                .color(colors.muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(secondary_button(
                                ui,
                                "Review connected installation and backup drives",
                            ))
                            .clicked()
                        {
                            self.start_simple(|sender| {
                                send_result(
                                    &sender,
                                    sapphire_migration::volumes::physical_disks().map(Event::Disks),
                                )
                            });
                        }
                    });
                });

                if !self.disks.is_empty() {
                    ui.add_space(8.0);
                    let backup_disk = self.archive.as_deref().and_then(|archive| {
                        sapphire_migration::volumes::disk_containing(&self.disks, archive)
                    });
                    let disk_count = self.disks.len();
                    for (pos, disk) in self.disks.iter().enumerate() {
                        let (role_label, role_tone) =
                            if backup_disk == Some(disk.number) && disk.system {
                                ("System + Backup", Tone::Danger)
                            } else if backup_disk == Some(disk.number) {
                                ("Migration backup", Tone::Success)
                            } else if disk.system {
                                ("System", Tone::Warning)
                            } else {
                                ("Connected storage", Tone::Neutral)
                            };

                        ui.horizontal(|ui| {
                            drive_icon(ui, colors.text_secondary);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(
                                    RichText::new(format!("Disk {} · {}", disk.number, disk.model))
                                        .font(FontId::new(14.0, display_family()))
                                        .color(colors.text),
                                );
                                let details = if disk.serial.is_empty() {
                                    format!(
                                        "{} · {} · {}",
                                        size(disk.capacity),
                                        disk.bus,
                                        disk.health
                                    )
                                } else {
                                    format!(
                                        "{} · {} · {} · Serial {}",
                                        size(disk.capacity),
                                        disk.bus,
                                        disk.health,
                                        disk.serial
                                    )
                                };
                                ui.label(mono_caption(details).color(colors.muted));
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    pill(ui, role_label, role_tone);
                                },
                            );
                        });
                        if pos + 1 < disk_count {
                            hairline(ui);
                        }
                    }

                    if self
                        .disks
                        .iter()
                        .any(|disk| disk.system && backup_disk == Some(disk.number))
                    {
                        ui.add_space(6.0);
                        banner(
                            ui,
                            Tone::Danger,
                            "Backup resides on the Windows system disk",
                            "Copy the archive folder to a separate external drive and verify that copy before installing Linux.",
                        );
                    } else if backup_disk.is_none() {
                        ui.add_space(6.0);
                        ui.label(
                            supporting(
                                "Windows did not identify the backup disk in this inventory. Disconnect the backup drive before preparing the installation USB.",
                            )
                            .color(colors.muted),
                        );
                    }
                }
            });
        }

        ui.add_space(4.0);
        subtle_card(ui, |ui| {
            ui.collapsing(
                RichText::new("Check an existing ISO image")
                    .font(FontId::new(14.0, display_family()))
                    .color(colors.text),
                |ui| {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.hyperlink_to(
                            supporting("Authenticate Ubuntu checksums"),
                            "https://documentation.ubuntu.com/security/software-integrity/image-verification/",
                        );
                        ui.label(supporting("·").color(colors.muted));
                        ui.hyperlink_to(
                            supporting("Authenticate Linux Mint checksums"),
                            "https://linuxmint-installation-guide.readthedocs.io/en/latest/verify.html",
                        );
                    });
                    ui.add_space(4.0);
                    if ui.add(secondary_button(ui, "Choose ISO file…")).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("ISO image", &["iso"])
                            .pick_file()
                        {
                            self.iso = Some(path);
                            self.status.clear();
                            self.error = false;
                        }
                    }
                    if let Some(path) = self.iso.clone() {
                        ui.add_space(4.0);
                        ui.label(mono_caption(path.display().to_string()).color(colors.text));
                        ui.label(
                            supporting("SHA-256 from the authenticated publisher list")
                                .color(colors.muted),
                        );
                        ui.add_sized(
                            [ui.available_width(), 30.0],
                            egui::TextEdit::singleline(&mut self.iso_sha256)
                                .font(FontId::monospace(12.0))
                                .hint_text("64-character SHA-256 hex digest…"),
                        );
                        ui.add_space(4.0);
                        if ui.add(primary_button(ui, "Compare checksum")).clicked() {
                            let expected = self.iso_sha256.trim().to_owned();
                            self.start(move |sender, cancel| {
                                let mut last = Instant::now();
                                let result = workflow::iso_checksum(
                                    &path,
                                    &expected,
                                    &cancel,
                                    |n, total| {
                                        if last.elapsed() >= Duration::from_millis(100) {
                                            let percent = (total > 0)
                                                .then(|| (n as f32 / total as f32).min(1.0));
                                            let _ = sender.send(Event::Progress(
                                                format!("Checked {}", size(n)),
                                                percent,
                                            ));
                                            last = Instant::now();
                                        }
                                    },
                                );
                                send_result(&sender, result.map(|_| Event::IsoMatched));
                            });
                        }
                    }
                },
            );
        });

        ui.add_space(6.0);
        ui.label(
            supporting(
                "Sapphire’s Windows-to-Linux installation workflow is awaiting disposable-VM validation. Keep the verified archive for restoration.",
            )
            .color(colors.muted),
        );
        ui.add_space(6.0);
        hairline(ui);
        if ui.add(secondary_button(ui, "Return to welcome")).clicked() {
            self.go(Page::Welcome);
        }
    }

    fn restore(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        page_header(
            ui,
            Some("Step 6 · Verified restoration"),
            "Restore personal files",
            "Select a Sapphire migration archive and verify every stored object against its SHA-256 manifest before choosing where your files will be restored.",
            compact,
        );

        card(ui, |ui| {
            ui.horizontal(|ui| {
                pill(ui, "Step 1", Tone::Accent);
                ui.label(section_title("Select and verify migration archive").color(colors.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.verified {
                        pill(ui, "Verified", Tone::Success);
                    } else {
                        pill(ui, "Required", Tone::Neutral);
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let choose_btn = if self.archive.is_none() {
                    primary_button(ui, "Choose migration folder…")
                } else {
                    secondary_button(ui, "Choose migration folder…")
                };
                if ui.add(choose_btn).clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        self.archive = Some(path);
                        self.restore_to = None;
                        self.verified = false;
                        self.status.clear();
                        self.error = false;
                    }
                }
                if let Some(archive) = self.archive.clone() {
                    let verify_btn = if self.verified {
                        secondary_button(ui, "Verify archive")
                    } else {
                        primary_button(ui, "Verify archive")
                    };
                    if ui.add(verify_btn).clicked() {
                        self.verified = false;
                        self.start(move |sender, cancel| {
                            let result = storage::verify(&archive, &cancel, progress(&sender));
                            send_result(
                                &sender,
                                result.map(|manifest| Event::Verified(manifest.files.len())),
                            );
                        });
                    }
                }
            });
            if let Some(archive) = &self.archive {
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(colors.surface_subtle)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(mono_caption(archive.display().to_string()).color(colors.text));
                    });
            }
        });

        ui.add_space(4.0);
        if self.verified {
            if let Some(archive) = self.archive.clone() {
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        pill(ui, "Step 2", Tone::Success);
                        ui.label(
                            section_title("Choose destination and approve restore")
                                .color(colors.text),
                        );
                    });
                    ui.add_space(4.0);
                    ui.label(
                        supporting(
                            "Existing destination files with different contents are preserved and reported as conflicts rather than overwritten.",
                        )
                        .color(colors.text_secondary),
                    );
                    ui.add_space(6.0);

                    #[cfg(target_os = "linux")]
                    {
                        if ui
                            .add(primary_button(
                                ui,
                                "Approve restore to my Linux personal folders",
                            ))
                            .on_hover_text(
                                "Known folders go into your Linux home. Files without a matching folder go into Sapphire Restored Files.",
                            )
                            .clicked()
                        {
                            let archive = archive.clone();
                            self.start(move |sender, cancel| {
                                let result = workflow::restore_personal_folders(
                                    &archive,
                                    &cancel,
                                    progress(&sender),
                                );
                                send_result(&sender, result.map(Event::Restored));
                            });
                            return;
                        }
                        ui.add_space(4.0);
                    }

                    if ui
                        .add(secondary_button(
                            ui,
                            "Choose parent folder for restored files…",
                        ))
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new().pick_folder() {
                            self.restore_to = Some(path.join("Sapphire Restored Files"));
                        }
                    }

                    if let Some(destination) = self.restore_to.clone() {
                        ui.add_space(6.0);
                        egui::Frame::new()
                            .fill(colors.surface_subtle)
                            .stroke(Stroke::new(1.0_f32, colors.border))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(
                                    mono_caption(destination.display().to_string())
                                        .color(colors.text),
                                );
                            });
                        ui.add_space(8.0);
                        if ui
                            .add(primary_button(ui, "Approve and restore files"))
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
                });
            }
        } else {
            subtle_card(ui, |ui| {
                ui.horizontal(|ui| {
                    pill(ui, "Step 2", Tone::Neutral);
                    ui.label(
                        supporting("Verify the selected archive in Step 1 to unlock destination selection.")
                            .color(colors.muted),
                    );
                });
            });
        }

        self.status_banner(ui);

        ui.add_space(6.0);
        hairline(ui);
        if ui.add(secondary_button(ui, "Back")).clicked() {
            self.go(Page::Welcome);
        }
    }

    fn done(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        if self.restore_failed {
            page_header(
                ui,
                Some("Step 6 · Restoration interrupted"),
                "Restore could not finish",
                "Review the error below and retry from the same verified archive. Sapphire preserves both the source archive and any files already restored.",
                compact,
            );
            if !self.status.is_empty() {
                banner(ui, Tone::Danger, "Restoration error", &self.status);
                ui.add_space(8.0);
            }
            if ui.add(primary_button(ui, "Back to restore")).clicked() {
                self.restore_failed = false;
                self.go(Page::Restore);
            }
            return;
        }

        if self.conflicts.is_empty() {
            page_header(
                ui,
                Some("Step 6 · Migration complete"),
                "Restoration complete",
                "Sapphire verified every restored file against the archive manifest. Keep your external migration archive as an independent recovery backup.",
                compact,
            );
            if !self.status.is_empty() {
                banner(
                    ui,
                    Tone::Success,
                    "All selected files restored and verified",
                    &self.status,
                );
                ui.add_space(6.0);
            }
        } else {
            page_header(
                ui,
                Some("Step 6 · Conflicts preserved"),
                "Some files need your attention",
                "Existing destination files with different contents were left untouched. Restore into an empty folder to inspect the archived versions.",
                compact,
            );
            if !self.status.is_empty() {
                banner(
                    ui,
                    Tone::Warning,
                    "Existing destination files were preserved",
                    &self.status,
                );
                ui.add_space(6.0);
            }
            card(ui, |ui| {
                ui.collapsing(
                    RichText::new("Show conflicting paths")
                        .font(FontId::new(14.0, display_family()))
                        .color(colors.text),
                    |ui| {
                        ui.add_space(4.0);
                        for path in self.conflicts.iter().take(100) {
                            ui.label(
                                mono_caption(path.display().to_string())
                                    .color(colors.text_secondary),
                            );
                        }
                        if self.conflicts.len() > 100 {
                            ui.label(
                                supporting(format!(
                                    "{} additional conflicts",
                                    self.conflicts.len() - 100
                                ))
                                .color(colors.muted),
                            );
                        }
                    },
                );
            });
            ui.add_space(6.0);
        }

        subtle_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(section_title("Browser bookmarks").color(colors.text));
                    ui.label(
                        supporting(
                            "Convert a restored Chromium, Chrome, Edge, or Brave Bookmarks file into standard HTML for import on Linux.",
                        )
                        .color(colors.muted),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(secondary_button(
                            ui,
                            "Export restored browser bookmarks…",
                        ))
                        .clicked()
                    {
                        let input = rfd::FileDialog::new()
                            .set_title("Select a restored Bookmarks file")
                            .pick_file();
                        if let Some(input) = input {
                            if let Some(output) = rfd::FileDialog::new()
                                .set_file_name("Sapphire Bookmarks.html")
                                .save_file()
                            {
                                self.start_simple(move |sender| {
                                    let result = sapphire_migration::bookmarks::export_bookmarks(
                                        &input, &output,
                                    )
                                    .map(Event::BookmarksExported);
                                    send_result(&sender, result);
                                });
                            }
                        }
                    }
                });
            });
        });

        ui.add_space(8.0);
        hairline(ui);
        if ui.add(secondary_button(ui, "Return to welcome")).clicked() {
            self.go(Page::Welcome);
        }
    }

    fn operation(&mut self, ui: &mut egui::Ui, compact: bool) {
        let colors = palette(ui);
        let cancellable = self
            .busy
            .as_ref()
            .is_some_and(|(_, cancel)| cancel.is_some());
        let (phase_badge, heading) = match self.page {
            Page::Permission => ("System scan", "Scanning your system"),
            Page::Destination if cancellable => ("Backup & verify", "Preparing your backup"),
            Page::Destination => ("Storage discovery", "Looking for backup storage"),
            Page::Restore if self.verified => ("File restore", "Restoring your files"),
            Page::Restore => ("Integrity check", "Verifying your backup"),
            Page::Install if cancellable => ("ISO SHA-256", "Checking the installation image"),
            Page::Install => ("Disk inventory", "Reading connected drives"),
            Page::Welcome => ("Session", "Opening your saved migration"),
            Page::Review => ("Session", "Saving your selections"),
            Page::Done => ("Bookmarks", "Exporting bookmarks"),
            _ => ("Working", "Migration in progress"),
        };

        page_header(
            ui,
            Some("Active operation"),
            heading,
            if cancellable {
                "You can cancel safely at any time and resume later using the same folders."
            } else {
                "Sapphire will return to the current step automatically as soon as this check finishes."
            },
            compact,
        );

        let anim_time = self.anim_time();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                pill(ui, phase_badge, Tone::Accent);
                if let Some(fraction) = self.progress {
                    let clamped = fraction.clamp(0.0, 1.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            mono_caption(format!("{:.0}%", clamped * 100.0)).color(colors.text),
                        );
                    });
                }
            });
            ui.add_space(8.0);

            if let Some(fraction) = self.progress {
                let target = fraction.clamp(0.0, 1.0);
                let smoothed = ui.ctx().animate_value_with_time(
                    egui::Id::new("operation_progress_fraction"),
                    target,
                    anim_time,
                );
                progress_track(ui, smoothed, 8.0, colors.accent);
                ui.add_space(6.0);
                ui.label(mono_caption(&self.status).color(colors.text_secondary));
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(body(&self.status).color(colors.text));
                });
            }

            if self.page == Page::Permission {
                ui.add_space(10.0);
                hairline(ui);
                ui.add_space(6.0);
                ui.columns(2, |cols| {
                    cols[0].label(eyebrow("Files discovered").color(colors.muted));
                    cols[0].label(
                        RichText::new(self.scan_files.to_string())
                            .font(FontId::new(20.0, display_family()))
                            .color(colors.text),
                    );
                    cols[1].label(eyebrow("Data discovered").color(colors.muted));
                    cols[1].label(
                        RichText::new(size(self.scan_bytes))
                            .font(FontId::new(20.0, display_family()))
                            .color(colors.text),
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    supporting(
                        "Installed application inventory and storage estimates are calculated right after file enumeration.",
                    )
                    .color(colors.muted),
                );
            }
        });

        if let Some((_, Some(cancel))) = &self.busy {
            ui.add_space(8.0);
            let is_canceling = cancel.load(Ordering::Relaxed);
            if ui
                .add_enabled(!is_canceling, secondary_button(ui, "Cancel"))
                .clicked()
            {
                cancel.store(true, Ordering::Relaxed);
                self.status = "Canceling…".into();
            }
        }
    }

    fn status_banner(&self, ui: &mut egui::Ui) {
        if self.status.is_empty() || self.busy.is_some() {
            return;
        }
        ui.add_space(6.0);
        let (tone, heading) = if self.error {
            (Tone::Danger, "Action required")
        } else {
            (Tone::Success, "Status")
        };
        banner(ui, tone, heading, &self.status);
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let colors = palette_for_ctx(ctx);
        let screen = ctx.screen_rect();
        let width = (screen.width() * 0.235).clamp(176.0, 232.0);
        let compact = screen.height() < 590.0;
        let anim_time = self.anim_time();

        egui::SidePanel::left("migration_stages")
            .resizable(false)
            .exact_width(width)
            .frame(
                egui::Frame::new()
                    .fill(colors.sidebar)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .inner_margin(egui::Margin::symmetric(14, if compact { 12 } else { 18 })),
            )
            .show(ctx, |ui| {
                if compact {
                    ui.spacing_mut().item_spacing.y = 4.0;
                } else {
                    ui.spacing_mut().item_spacing.y = 6.0;
                }

                ui.horizontal(|ui| {
                    logo(ui, if compact { 26.0 } else { 30.0 });
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(app_title("Sapphire").color(colors.text));
                        ui.label(
                            RichText::new("Migration Tool")
                                .size(11.5)
                                .color(colors.muted),
                        );
                    });
                });

                ui.add_space(if compact { 10.0 } else { 20.0 });
                ui.label(eyebrow("Workflow").color(colors.muted));
                ui.add_space(2.0);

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
                    stage_row(ui, stage, label, current, complete, compact, anim_time);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    let settings_btn = egui::Button::new(
                        RichText::new("Settings and help")
                            .font(FontId::new(12.5, display_family()))
                            .color(colors.text_secondary),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::new(1.0_f32, colors.border))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(vec2(ui.available_width(), 32.0));

                    if ui.add(settings_btn).clicked() {
                        self.show_settings = true;
                    }
                    ui.add_space(6.0);
                    hairline(ui);
                });
            });
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = self.show_settings;
        let mut reduce_motion = self.reduce_motion;
        let mut load_requested = false;
        let idle = self.busy.is_none();

        egui::Window::new("Settings and help")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(390.0)
            .show(ctx, |ui| {
                let colors = palette(ui);
                ui.label(section_title("Appearance").color(colors.text));
                ui.label(
                    supporting("Switch between OLED Dark and Editorial Light palettes.")
                        .color(colors.muted),
                );
                ui.add_space(4.0);
                egui::widgets::global_theme_preference_buttons(ui);

                ui.add_space(6.0);
                hairline(ui);
                ui.add_space(4.0);

                ui.label(section_title("Motion & accessibility").color(colors.text));
                if ui
                    .checkbox(
                        &mut reduce_motion,
                        body("Reduce motion").color(colors.text),
                    )
                    .changed()
                {
                    set_reduce_motion(ctx, reduce_motion);
                }
                ui.label(
                    supporting("Disables page entry transitions, hover interpolation, and progress bar smoothing.")
                        .color(colors.muted),
                );

                ui.add_space(6.0);
                hairline(ui);
                ui.add_space(4.0);

                ui.label(section_title("Recovery & data safety").color(colors.text));
                ui.label(
                    supporting(
                        "Resume an interrupted backup by selecting the same source folders and destination archive. Always retain an independent copy of irreplaceable files.",
                    )
                    .color(colors.text_secondary),
                );
                if cfg!(windows) && idle {
                    ui.add_space(6.0);
                    if ui.add(secondary_button(ui, "Open saved migration")).clicked() {
                        load_requested = true;
                    }
                }
            });

        self.show_settings = open;
        if self.reduce_motion != reduce_motion {
            self.reduce_motion = reduce_motion;
            if reduce_motion {
                self.page_entered_at = None;
            }
        }
        if load_requested {
            self.show_settings = false;
            self.load_saved_migration();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        if self.busy.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        // Short 160ms page-entry transition that terminates cleanly to 0% idle CPU.
        let (entry_alpha, entry_offset) = if self.reduce_motion {
            self.page_entered_at = None;
            (1.0_f32, 0.0_f32)
        } else if let Some(started) = self.page_entered_at {
            let elapsed = started.elapsed().as_secs_f32();
            if elapsed < TRANSITION_SECS {
                let t = 1.0 - (1.0 - (elapsed / TRANSITION_SECS).clamp(0.0, 1.0)).powi(3);
                ctx.request_repaint();
                (0.76 + 0.24 * t, (1.0 - t) * 4.0)
            } else {
                self.page_entered_at = None;
                (1.0, 0.0)
            }
        } else {
            (1.0, 0.0)
        };

        self.sidebar(ctx);
        let panel_bg = palette_for_ctx(ctx).window;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(panel_bg))
            .show(ctx, |ui| {
                let wide = ui.available_width() >= 680.0;
                let compact = ui.available_height() < 560.0 || !wide;
                let h_margin: i8 = if wide { 38 } else { 20 };
                let v_margin: i8 = if compact { 18 } else { 28 };

                egui::ScrollArea::vertical()
                    .id_salt(("stage_content", self.page as u8, self.busy.is_some()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(h_margin, v_margin))
                            .show(ui, |ui| {
                                if entry_alpha < 1.0 {
                                    ui.multiply_opacity(entry_alpha);
                                }
                                if entry_offset > 0.0 {
                                    ui.add_space(entry_offset);
                                }
                                let content_width = ui.available_width().min(780.0);
                                ui.set_max_width(content_width);
                                ui.set_min_width(content_width);

                                if self.busy.is_some() {
                                    self.operation(ui, compact);
                                } else {
                                    match self.page {
                                        Page::Welcome => self.welcome(ui, compact),
                                        Page::Permission => self.permission(ui, compact),
                                        Page::Analysis => self.analysis(ui, compact),
                                        Page::Compatibility => self.compatibility(ui, compact),
                                        Page::Review => self.review(ui, compact),
                                        Page::Distribution => self.distribution(ui, compact),
                                        Page::Destination => self.destination(ui, compact),
                                        Page::Restore => self.restore(ui, compact),
                                        Page::Install => self.install(ui, compact),
                                        Page::Done => self.done(ui, compact),
                                    }
                                }
                            });
                    });
            });

        self.settings_window(ctx);
    }
}

// --- Shared Layout, Icons & Visual Primitives ---

fn page_header(
    ui: &mut egui::Ui,
    step_eyebrow: Option<&str>,
    heading: &str,
    description: &str,
    compact: bool,
) {
    let colors = palette(ui);
    if let Some(step) = step_eyebrow {
        ui.label(eyebrow(step).color(colors.accent));
    }
    ui.label(page_heading(heading, compact).color(colors.text));
    ui.label(body(description).color(colors.text_secondary));
    ui.add_space(if compact { 8.0 } else { 14.0 });
}

fn card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let colors = palette(ui);
    egui::Frame::new()
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            content(ui);
        });
}

fn subtle_card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let colors = palette(ui);
    egui::Frame::new()
        .fill(colors.surface_subtle)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            content(ui);
        });
}

fn hairline(ui: &mut egui::Ui) {
    let color = palette(ui).border;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0_f32, color),
    );
}

fn banner(ui: &mut egui::Ui, tone: Tone, heading: &str, message: &str) {
    let colors = palette(ui);
    let (bg, border, fg) = tone.colors(&colors);
    let anim_time = ui.style().animation_time;
    let appear = ui.ctx().animate_bool_with_time(
        ui.make_persistent_id(("banner_appear", heading, message)),
        true,
        anim_time,
    );
    ui.scope(|ui| {
        if appear < 1.0 {
            ui.multiply_opacity(0.65 + 0.35 * appear);
        }
        egui::Frame::new()
            .fill(bg)
            .stroke(Stroke::new(1.0_f32, border))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    match tone {
                        Tone::Success => check_circle_icon(ui, fg),
                        Tone::Warning | Tone::Danger => alert_icon(ui, fg),
                        Tone::Accent | Tone::Neutral => shield_icon(ui, fg),
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new(heading)
                                .font(FontId::new(13.0, display_family()))
                                .color(fg),
                        );
                        ui.label(supporting(message).color(colors.text));
                    });
                });
            });
    });
}

fn assurance_column(ui: &mut egui::Ui, heading: &str, detail: &str) {
    let colors = palette(ui);
    ui.spacing_mut().item_spacing.y = 3.0;
    ui.label(
        RichText::new(heading)
            .font(FontId::new(13.0, display_family()))
            .color(colors.text),
    );
    ui.label(supporting(detail).color(colors.muted));
}

fn metric_card(ui: &mut egui::Ui, label: &str, value: &str, caption: &str, tone: Tone) {
    let colors = palette(ui);
    let (_, _, accent_color) = tone.colors(&colors);
    egui::Frame::new()
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(eyebrow(label).color(colors.muted));
            ui.label(
                RichText::new(value)
                    .font(FontId::new(22.0, display_family()))
                    .color(if tone == Tone::Neutral {
                        colors.text
                    } else {
                        accent_color
                    }),
            );
            ui.label(supporting(caption).color(colors.muted));
        });
}

fn metric_inline(ui: &mut egui::Ui, label: &str, value: impl Into<String>) {
    let colors = palette(ui);
    ui.horizontal_wrapped(|ui| {
        ui.label(supporting(label).color(colors.muted));
        ui.label(
            RichText::new(value.into())
                .font(FontId::new(14.0, display_family()))
                .color(colors.text),
        );
    });
}

fn progress_track(ui: &mut egui::Ui, fraction: f32, height: f32, fill_color: Color32) {
    let colors = palette(ui);
    let radius = height * 0.5;
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
    ui.painter().rect_filled(bar, radius, colors.surface_subtle);
    ui.painter().rect_stroke(
        bar,
        radius,
        Stroke::new(1.0_f32, colors.border),
        egui::StrokeKind::Inside,
    );
    let clamped = fraction.clamp(0.0, 1.0);
    if clamped > 0.0 {
        let width = (bar.width() * clamped).max(height);
        let filled = egui::Rect::from_min_size(bar.min, vec2(width.min(bar.width()), height));
        ui.painter().rect_filled(filled, radius, fill_color);
    }
}

fn storage_summary(ui: &mut egui::Ui, estimate: &analyzer::Estimate, anim_time: f32) {
    let colors = palette(ui);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(section_title("Estimated backup storage").color(colors.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                pill(
                    ui,
                    &format!("{} selected", size(estimate.included_bytes)),
                    Tone::Accent,
                );
            });
        });
        ui.add_space(6.0);

        // Segmented storage bar: selected logical data + archive overhead vs excluded data.
        let (bar, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 9.0), egui::Sense::hover());
        ui.painter().rect_filled(bar, 4.5, colors.surface_subtle);
        ui.painter().rect_stroke(
            bar,
            4.5,
            Stroke::new(1.0_f32, colors.border),
            egui::StrokeKind::Inside,
        );

        let grand_total = estimate
            .minimum_bytes
            .saturating_add(estimate.excluded_bytes);
        if grand_total > 0 {
            let target_min_ratio =
                (estimate.minimum_bytes as f64 / grand_total as f64).clamp(0.0, 1.0) as f32;
            let target_inc_ratio =
                (estimate.included_bytes as f64 / grand_total as f64).clamp(0.0, 1.0) as f32;
            let min_ratio = ui.ctx().animate_value_with_time(
                ui.make_persistent_id("storage_bar_min"),
                target_min_ratio,
                anim_time,
            );
            let inc_ratio = ui.ctx().animate_value_with_time(
                ui.make_persistent_id("storage_bar_inc"),
                target_inc_ratio,
                anim_time,
            );

            if min_ratio > 0.0 {
                let w = (bar.width() * min_ratio).max(6.0).min(bar.width());
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(bar.min, vec2(w, bar.height())),
                    4.5,
                    colors.border_strong,
                );
            }
            if inc_ratio > 0.0 {
                let w = (bar.width() * inc_ratio).max(6.0).min(bar.width());
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(bar.min, vec2(w, bar.height())),
                    4.5,
                    colors.accent,
                );
            }
        }

        ui.add_space(8.0);
        if ui.available_width() >= 520.0 {
            ui.columns(4, |cols| {
                storage_stat(
                    &mut cols[0],
                    "Selected (logical)",
                    &size(estimate.included_bytes),
                );
                storage_stat(&mut cols[1], "Excluded", &size(estimate.excluded_bytes));
                storage_stat(&mut cols[2], "Minimum space", &size(estimate.minimum_bytes));
                storage_stat(
                    &mut cols[3],
                    "Recommended",
                    &size(estimate.recommended_bytes),
                );
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                mono_pill(ui, &format!("{} minimum", size(estimate.minimum_bytes)));
                mono_pill(
                    ui,
                    &format!("{} recommended", size(estimate.recommended_bytes)),
                );
                mono_pill(ui, &format!("{} excluded", size(estimate.excluded_bytes)));
            });
        }

        let downloads = estimate
            .categories
            .iter()
            .filter(|row| {
                !row.included && matches!(row.category, Category::Software | Category::Games)
            })
            .fold(0u64, |sum, row| sum.saturating_add(row.bytes));
        if downloads > 0 {
            ui.add_space(4.0);
            ui.label(
                supporting(format!(
                    "{} of downloadable apps and games excluded by default",
                    size(downloads)
                ))
                .color(colors.muted),
            );
        }
    });
    ui.add_space(6.0);
}

fn storage_stat(ui: &mut egui::Ui, label: &str, value: &str) {
    let colors = palette(ui);
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.label(RichText::new(label).size(11.5).color(colors.muted));
    ui.label(mono_caption(value).color(colors.text));
}

fn stage_row(
    ui: &mut egui::Ui,
    index: usize,
    label: &str,
    current: bool,
    complete: bool,
    compact: bool,
    anim_time: f32,
) {
    let colors = palette(ui);
    let active_t = ui.ctx().animate_bool_with_time(
        ui.make_persistent_id(("stage_rail", index)),
        current,
        anim_time,
    );
    let fill = lerp_color(Color32::TRANSPARENT, colors.surface_hover, active_t);
    let stroke_color = lerp_color(Color32::TRANSPARENT, colors.border, active_t);

    let frame_resp = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke_color))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, if compact { 4 } else { 7 }))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
                if complete && !current {
                    ui.painter()
                        .circle_filled(rect.center(), 9.0, colors.success_bg);
                    ui.painter().circle_stroke(
                        rect.center(),
                        9.0,
                        Stroke::new(1.0_f32, colors.success_border),
                    );
                    let at = |x: f32, y: f32| rect.min + vec2(x, y) * (20.0 / 24.0);
                    ui.painter().add(Shape::line(
                        vec![at(18.5, 7.5), at(10.0, 16.0), at(5.5, 11.5)],
                        Stroke::new(1.6_f32, colors.success),
                    ));
                } else {
                    let ring_color = if current {
                        colors.accent
                    } else {
                        colors.border_strong
                    };
                    if current {
                        ui.painter()
                            .circle_filled(rect.center(), 9.0, colors.accent_subtle);
                    }
                    ui.painter().circle_stroke(
                        rect.center(),
                        9.0,
                        Stroke::new(1.1_f32, ring_color),
                    );
                    let ink = if current { colors.accent } else { colors.muted };
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        (index + 1).to_string(),
                        FontId::new(10.5, display_family()),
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
                let label_color = if current {
                    colors.text
                } else if complete {
                    colors.text_secondary
                } else {
                    colors.muted
                };
                let font = if current {
                    FontId::new(13.0, display_family())
                } else {
                    FontId::proportional(13.0)
                };
                let response = ui.label(RichText::new(label).font(font).color(label_color));
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Label,
                        true,
                        format!("{label}, {status}"),
                    )
                });
            });
        })
        .response;

    if active_t > 0.02 {
        let bar_h = (frame_resp.rect.height() - 12.0).max(8.0) * active_t;
        let bar_rect = egui::Rect::from_center_size(
            pos2(frame_resp.rect.left() + 1.5, frame_resp.rect.center().y),
            vec2(2.5, bar_h),
        );
        ui.painter().rect_filled(bar_rect, 1.5, colors.accent);
    }
}

fn navigation(ui: &mut egui::Ui, next: &str, enabled: bool) -> (bool, bool) {
    ui.add_space(10.0);
    hairline(ui);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let back = ui.add(secondary_button(ui, "Back")).clicked();
        let next = ui
            .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled(enabled, primary_button(ui, next)).clicked()
            })
            .inner;
        (back, next)
    })
    .inner
}

// --- Clean Geometric Vector Icons (18pt coordinate box, 1.4px stroke) ---

fn shield_icon(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * (18.0 / 24.0);
    let stroke = Stroke::new(1.5_f32, color);
    ui.painter().add(Shape::closed_line(
        vec![
            at(12.0, 3.0),
            at(19.0, 6.0),
            at(19.0, 12.0),
            at(16.5, 17.5),
            at(12.0, 21.0),
            at(7.5, 17.5),
            at(5.0, 12.0),
            at(5.0, 6.0),
        ],
        stroke,
    ));
}

fn check_circle_icon(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * (18.0 / 24.0);
    let stroke = Stroke::new(1.5_f32, color);
    ui.painter().circle_stroke(rect.center(), 7.2, stroke);
    ui.painter().add(Shape::line(
        vec![at(16.5, 9.0), at(10.8, 15.0), at(7.5, 11.8)],
        stroke,
    ));
}

fn alert_icon(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * (18.0 / 24.0);
    let stroke = Stroke::new(1.5_f32, color);
    ui.painter().add(Shape::closed_line(
        vec![at(12.0, 3.5), at(21.0, 19.5), at(3.0, 19.5)],
        stroke,
    ));
    ui.painter()
        .line_segment([at(12.0, 9.5), at(12.0, 13.8)], stroke);
    ui.painter().circle_filled(at(12.0, 16.8), 0.9, color);
}

fn folder_icon(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * (18.0 / 24.0);
    let stroke = Stroke::new(1.5_f32, color);
    ui.painter().add(Shape::closed_line(
        vec![
            at(3.0, 6.0),
            at(9.5, 6.0),
            at(11.5, 8.5),
            at(21.0, 8.5),
            at(21.0, 19.0),
            at(3.0, 19.0),
        ],
        stroke,
    ));
}

fn drive_icon(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * (18.0 / 24.0);
    let stroke = Stroke::new(1.5_f32, color);
    let box_rect = egui::Rect::from_min_max(at(3.0, 6.5), at(21.0, 17.5));
    ui.painter()
        .rect_stroke(box_rect, 2.0, stroke, egui::StrokeKind::Inside);
    ui.painter()
        .line_segment([at(3.5, 13.0), at(20.5, 13.0)], stroke);
    ui.painter().circle_filled(at(17.2, 15.3), 0.9, color);
}

fn search_icon(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * (16.0 / 24.0);
    let stroke = Stroke::new(1.5_f32, color);
    ui.painter()
        .circle_stroke(at(10.5, 10.5), 6.5 * (16.0 / 24.0), stroke);
    ui.painter()
        .line_segment([at(15.5, 15.5), at(20.5, 20.5)], stroke);
}

// --- Pure Domain / UI Helpers ---

const fn compatibility_badge(compatibility: Compatibility) -> (&'static str, Tone) {
    match compatibility {
        Compatibility::Native => ("Native", Tone::Success),
        Compatibility::PackageManager => ("Package", Tone::Success),
        Compatibility::Flatpak => ("Flatpak", Tone::Success),
        Compatibility::OfficialDownload => ("Official", Tone::Accent),
        Compatibility::Web => ("Web app", Tone::Accent),
        Compatibility::Alternative => ("Alternative", Tone::Warning),
        Compatibility::WineUnverified => ("Wine unverified", Tone::Warning),
        Compatibility::Unknown => ("Unknown", Tone::Neutral),
    }
}

const fn category_hint(category: Category) -> &'static str {
    match category {
        Category::Personal => "Documents, desktop files, and downloads",
        Category::Media => "Photos, videos, and music libraries",
        Category::Browser => "Exportable bookmark trees",
        Category::Settings => "Portable application configuration",
        Category::GameContent => "Local saves, mods, and custom maps",
        Category::Projects => "Source code and project workspaces",
        Category::Other => "Unclassified user files preserved by default",
        Category::Software => "Excluded — reinstall native Linux versions",
        Category::Games => "Excluded — redownload via Steam or launcher",
        Category::Cache => "Excluded — temporary caches and logs",
    }
}

fn sanitize_loaded_selection(
    included: &[Category],
    excluded: &HashSet<usize>,
    file_count: usize,
) -> (Vec<Category>, HashSet<usize>) {
    let clean_included = Category::ALL
        .into_iter()
        .filter(|category| included.contains(category))
        .collect();
    let clean_excluded = excluded
        .iter()
        .copied()
        .filter(|&index| index < file_count)
        .collect();
    (clean_included, clean_excluded)
}

fn filtered_file_indices(files: &[ScannedFile], query: &str) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    files
        .iter()
        .enumerate()
        .filter(|(_, file)| {
            needle.is_empty()
                || file
                    .destination
                    .to_string_lossy()
                    .to_lowercase()
                    .contains(&needle)
        })
        .map(|(index, _)| index)
        .collect()
}

fn filtered_application_indices(
    applications: &[analyzer::Application],
    query: &str,
    filter: AppFilter,
) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    applications
        .iter()
        .enumerate()
        .filter(|(_, app)| {
            filter.matches(app.compatibility)
                && (needle.is_empty()
                    || app.name.to_lowercase().contains(&needle)
                    || app
                        .publisher
                        .as_deref()
                        .is_some_and(|pub_name| pub_name.to_lowercase().contains(&needle)))
        })
        .map(|(index, _)| index)
        .collect()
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

fn resolve_through_existing_ancestor(path: &Path) -> Option<PathBuf> {
    for ancestor in path.ancestors() {
        if let Ok(canonical) = ancestor.canonicalize() {
            let suffix = path.strip_prefix(ancestor).ok()?;
            return Some(if suffix.as_os_str().is_empty() {
                canonical
            } else {
                canonical.join(suffix)
            });
        }
    }
    None
}

fn path_starts_with(child: &Path, base: &Path) -> bool {
    #[cfg(windows)]
    {
        let mut child_parts = child.components();
        for base_part in base.components() {
            let Some(child_part) = child_parts.next() else {
                return false;
            };
            if !child_part
                .as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(&base_part.as_os_str().to_string_lossy())
            {
                return false;
            }
        }
        true
    }
    #[cfg(not(windows))]
    {
        child.starts_with(base)
    }
}

/// Checks whether `archive` is inside `source` OR `source` is inside `archive`.
/// Fails closed (`true`) if `archive` has no resolvable existing parent directory.
fn paths_overlap(archive: &Path, source: &Path) -> bool {
    let Ok(resolved_source) = source.canonicalize() else {
        return false;
    };
    if archive.parent().is_none() {
        return true;
    }
    let Some(resolved_archive) = resolve_through_existing_ancestor(archive) else {
        return true;
    };
    path_starts_with(&resolved_archive, &resolved_source)
        || path_starts_with(&resolved_source, &resolved_archive)
}

fn progress(sender: &mpsc::Sender<Event>) -> impl FnMut(storage::Progress) + '_ {
    let mut last = Instant::now() - Duration::from_secs(1);
    move |progress| {
        if last.elapsed() >= Duration::from_millis(100) {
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
            last = Instant::now();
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

    #[test]
    fn sanitizes_loaded_session_categories_and_clamps_excluded_indices() {
        let raw_included = vec![Category::Media, Category::Personal, Category::Media];
        let raw_excluded = HashSet::from([0, 2, 99, usize::MAX]);
        let (included, excluded) = sanitize_loaded_selection(&raw_included, &raw_excluded, 3);
        assert_eq!(included, vec![Category::Personal, Category::Media]);
        assert_eq!(excluded, HashSet::from([0, 2]));
    }

    #[test]
    fn file_search_preserves_original_indices_for_exclusion_set() {
        let files = vec![
            ScannedFile {
                source: "a".into(),
                destination: PathBuf::from("Documents/Report.pdf"),
                bytes: 100,
                category: Category::Personal,
            },
            ScannedFile {
                source: "b".into(),
                destination: PathBuf::from("Pictures/Holiday.png"),
                bytes: 200,
                category: Category::Media,
            },
            ScannedFile {
                source: "c".into(),
                destination: PathBuf::from("Documents/Budget-2026.xlsx"),
                bytes: 300,
                category: Category::Personal,
            },
        ];
        assert_eq!(filtered_file_indices(&files, "documents"), vec![0, 2]);
        assert_eq!(filtered_file_indices(&files, "BUDGET"), vec![2]);
        assert_eq!(filtered_file_indices(&files, ""), vec![0, 1, 2]);
    }

    #[test]
    fn application_filter_combines_category_and_publisher_search() {
        let apps = vec![
            analyzer::application("Steam".into(), Some("2.10".into()), Some("Valve".into())),
            analyzer::application(
                "Microsoft Office 365".into(),
                None,
                Some("Microsoft Corporation".into()),
            ),
            analyzer::application("Contoso Studio".into(), None, Some("Contoso".into())),
        ];
        assert_eq!(
            filtered_application_indices(&apps, "", AppFilter::Ready),
            vec![0]
        );
        assert_eq!(
            filtered_application_indices(&apps, "microsoft", AppFilter::Alternatives),
            vec![1]
        );
        assert_eq!(
            filtered_application_indices(&apps, "contoso", AppFilter::Unverified),
            vec![2]
        );
    }

    #[test]
    fn detects_forward_and_reverse_archive_source_overlap() {
        let temp = tempfile::tempdir().unwrap();
        let scanned = temp.path().join("ScannedWorkspace");
        let sibling = temp.path().join("ExternalDrive");
        std::fs::create_dir_all(&scanned).unwrap();
        std::fs::create_dir_all(&sibling).unwrap();

        // Archive planned inside scanned source (even before archive directory exists).
        let archive_inside = scanned.join("Sapphire Migration");
        assert!(paths_overlap(&archive_inside, &scanned));

        // Reverse overlap: scanned source is inside the planned archive directory.
        let planned_archive = sibling.join("Sapphire Migration");
        let nested_source = planned_archive.join("Subfolder");
        std::fs::create_dir_all(&nested_source).unwrap();
        assert!(paths_overlap(&planned_archive, &nested_source));

        // Disjoint sibling folders do not overlap.
        assert!(!paths_overlap(&planned_archive, &scanned));
    }

    #[test]
    fn queries_system_reduced_motion_without_panicking() {
        let _ = system_prefers_reduced_motion();
    }
}
