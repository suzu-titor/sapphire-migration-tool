# SAPPHIRE MIGRATION TOOL
## Master Product Specification and Autonomous Development Directive

Product name: Sapphire Migration Tool

Short names: Sapphire, SMT

Ecosystem: Sapphire

Product position: The first official product of the Sapphire ecosystem.

Tagline: New operating system. Same digital life.

# 1. PRODUCT VISION

Build a professional, reliable, privacy-conscious Windows-to-Linux migration application that removes as much friction as possible from switching operating systems.

Most users hesitate to switch to Linux because they fear losing their files, applications, browser data, settings, desktop organization and familiar environment.

Sapphire should intelligently preserve and reconstruct that environment on Linux.

The migration experience should be comparable to transferring personal data from an old smartphone to a new smartphone.

The user should not need extensive Linux knowledge.

Sapphire must be a real, functional migration utility, not a mockup, wrapper around unrelated applications or collection of unfinished scripts.

# 2. CORE ARCHITECTURE

Prefer a Rust-first architecture with a lightweight, professionally designed graphical interface.

Evaluate suitable UI frameworks based on:

- Windows and Linux compatibility.
- Native desktop integration.
- Visual quality.
- Accessibility.
- Performance.
- Maintainability.
- Packaging.
- Licensing.

Avoid Electron and unnecessary heavyweight runtimes unless a compelling technical justification exists.

Separate the project into independent components:

- Sapphire Core: shared migration logic.
- Sapphire Scanner: Windows system discovery.
- Sapphire Analyzer: data classification and migration planning.
- Sapphire Backup: verified migration archive creation.
- Sapphire Media: Linux installation media preparation.
- Sapphire Restore: native Linux restoration application.
- Sapphire Compatibility: application and settings compatibility mappings.
- Sapphire UI: graphical user interface.
- Sapphire CLI: command-line recovery and diagnostic capabilities.

Keep privileged operations isolated from the main graphical application.

Use a documented, versioned migration manifest shared between the Windows and Linux components.

Do not unnecessarily require cloud services.

# 3. FIRST-LAUNCH EXPERIENCE

When Sapphire launches, present a clean, welcoming interface explaining what the application does.

The initial screen should contain:

- Sapphire branding.
- A short explanation of migration.
- Start system scan.
- Resume previous migration.
- Restore existing backup.
- Settings and help.

Before scanning, explain:

- What information will be inspected.
- Why that information is needed.
- Where migration data will be stored.
- That personal information remains local by default.
- That scanning does not modify or delete existing files.

Request explicit permission to begin the scan.

The application should be understandable to an ordinary Windows user who has never installed Linux.

# 4. COMPREHENSIVE WINDOWS SYSTEM SCAN

Implement an efficient, read-only system discovery mechanism.

Discover:

- User documents.
- Desktop files.
- Pictures.
- Videos.
- Music.
- Downloads.
- Personal project directories.
- Additional user-created folders.
- Installed applications.
- Portable applications.
- Microsoft Store applications.
- Browser profiles.
- Bookmarks.
- Browser preferences.
- Application configuration.
- Wallpaper.
- Desktop shortcuts.
- Desktop icon positions.
- Display configuration.
- Keyboard layouts.
- Language and regional preferences.
- Accessibility preferences.
- Selected fonts.
- Game saves.
- Development projects.
- Local virtual machines.
- Other potentially valuable user data.

Allow optional inspection of additional drives and directories.

Respect user permissions.

Do not bypass operating-system protections.

Do not silently inspect other Windows users' private files.

Handle inaccessible files gracefully.

Recognize cloud-only placeholders and files that are not actually available locally.

Do not silently download enormous cloud-storage directories.

Provide meaningful scan progress, cancellation and resumability.

Avoid unnecessary CPU, disk and memory consumption.

# 5. INTELLIGENT DATA CLASSIFICATION

Sapphire must understand that not every installed file needs to be transferred.

Classify discovered data into categories:

A. Irreplaceable personal data.

B. Application configuration and preferences.

C. Downloadable applications.

D. Downloadable games.

E. Game saves, modifications and custom content.

F. System-generated data and caches.

G. Unsupported or unidentified data.

Use application metadata, known directory structures, package identifiers and documented compatibility mappings.

Do not rely exclusively on filenames.

Default to preserving uncertain personal data rather than excluding it.

Clearly explain why each major category is included or excluded.

# 6. SMART APPLICATION MIGRATION

Do not blindly copy Windows executables into Linux and pretend that applications have been migrated.

Build an application compatibility system.

Classify installed applications as:

- Available natively on Linux.
- Available through a supported package manager.
- Available through Flatpak.
- Available through another legitimate installation method.
- Potentially compatible through Wine or an equivalent compatibility layer.
- Available through a web application.
- Replaceable by an alternative application.
- Unsupported or unverified.

Present the results to the user.

Examples:

- Steam → reinstall native Linux Steam.
- Firefox → install compatible Linux Firefox.
- Visual Studio Code → install Linux Visual Studio Code.
- VLC → install native Linux VLC.
- Microsoft Office → offer appropriate alternatives without claiming full compatibility.
- Unsupported Windows software → preserve relevant personal files and provide compatibility guidance.

Never claim that an application is compatible without sufficient evidence.

Do not install substitute applications without user approval.

Use trusted software repositories and official distribution channels.

Verify packages and signatures where supported.

Do not transfer software licenses or authentication credentials through unsupported mechanisms.

# 7. INTELLIGENT GAME HANDLING

Detect installed game libraries belonging to:

- Steam.
- Epic Games.
- GOG.
- Xbox and Microsoft Store.
- Other recognized game launchers.

By default, exclude large downloadable game installation files from the migration backup.

However, preserve or offer to preserve:

- Local game saves.
- Configuration files.
- Screenshots.
- Custom maps.
- Mods.
- User-created game content.
- Relevant launcher preferences.
- Non-cloud-backed progress.

Do not assume that every game supports cloud saves.

Provide optional full-game-library transfer for users with limited internet access.

Where compatibility information is available, explain whether individual games have native Linux support, Proton compatibility, known limitations or unknown compatibility.

Do not promise that anti-cheat-protected games will work on Linux.

Allow users to override migration decisions.

# 8. MIGRATION STORAGE ESTIMATION

After scanning, calculate the storage required for the selected migration.

Provide a transparent breakdown showing:

- Documents.
- Pictures and videos.
- Browser data.
- Application settings.
- Game saves.
- Development projects.
- Other personal files.
- Excluded downloadable software.
- Excluded game installations.
- Migration metadata.
- Estimated archive overhead.
- Installation media requirements.
- Recommended free-space margin.

Distinguish logical file sizes from actual storage requirements.

Account for compression uncertainty.

Do not assume every file compresses significantly.

Show both minimum estimated storage and recommended storage.

Detect connected external drives and their available capacity.

Warn about insufficient capacity, filesystem limitations and unhealthy storage where detectable.

Never begin destructive drive operations during the scan.

# 9. MIGRATION REVIEW

Before creating the migration backup, present a detailed review screen.

Allow users to:

- Include or exclude categories.
- Select individual files and folders.
- Choose applications to reinstall.
- Preserve additional application settings.
- Include or exclude game installations.
- Review unsupported applications.
- Review storage estimates.
- Select a destination drive.
- Enable optional backup encryption.

Present clear explanations rather than overwhelming users with technical information.

Provide an advanced view for experienced users.

# 10. LINUX DISTRIBUTION SELECTION

Provide a clean Linux distribution selection menu.

Initially prioritize:

- Ubuntu.
- Linux Mint.

Additional supported distributions may include:

- Fedora.
- Debian.
- Zorin OS.
- Kubuntu.
- Other distributions after meaningful compatibility verification.

For each distribution, display:

- Official name and branding.
- Desktop environment.
- Brief description.
- Hardware requirements.
- Sapphire compatibility status.
- Official download source.
- Available supported versions.

Only list distributions as fully supported after testing their installation and restoration workflows.

Retrieve distribution metadata from trusted official sources.

Verify downloaded installation images using published checksums and signatures where available.

Allow the user to select an existing verified ISO.

Do not redistribute modified distribution images unnecessarily.

Respect third-party trademarks and distribution licenses.

# 11. SAFE MIGRATION MEDIA ARCHITECTURE

Support two migration configurations.

## Recommended configuration

Use:

- One bootable installation USB drive.
- One separate external storage drive containing the verified migration backup.

This should be the recommended initial implementation because it provides clearer separation between installation media and personal data.

## Advanced single-drive configuration

Where technically supported, allow a sufficiently large external drive to contain:

- Bootable Linux installation media.
- A separate migration data partition.
- Sapphire Restore.
- Recovery instructions.

The migration data partition must remain protected throughout the installation process.

Do not implement single-drive preparation until it has been thoroughly tested.

Never assume that flashing an ISO preserves existing partitions or files.

Clearly distinguish the selected installation drive, backup drive and internal system drive.

Require explicit confirmation immediately before any destructive formatting or flashing operation.

Display device model, capacity and relevant device identifiers.

Prevent accidental formatting of the Windows system drive.

Do not automatically erase or repartition the user's internal storage.

# 12. VERIFIED MIGRATION BACKUP

Create a robust, portable migration format.

Include:

- Versioned migration manifest.
- Selected personal files.
- Original file metadata.
- Content hashes.
- Application inventory.
- Compatibility mappings.
- Browser migration data.
- Desktop preferences.
- Restoration instructions.
- Migration status information.

Support resumable copying.

Handle interrupted migrations gracefully.

Preserve file timestamps where supported.

Handle large files, Unicode filenames and filesystem differences.

Detect symbolic links, junctions and filesystem reparse points safely.

Do not blindly follow links into unrelated directories.

Avoid archive path traversal vulnerabilities.

Support optional authenticated encryption using established cryptographic libraries.

Never implement custom cryptography.

Verify the backup by reading the stored data and comparing integrity information against the manifest.

Do not declare backup completion merely because copy operations returned success.

Do not proceed to installation readiness when essential selected files remain unverified.

Provide clear instructions to retain an independent backup of irreplaceable data.

# 13. STANDARD LINUX INSTALLATION

The Linux distribution should install normally using its official installer.

Sapphire should not replace the distribution's installation process.

Do not require a permanently customized Linux distribution.

Do not secretly modify the operating system.

Where a documented, supported installer integration exists, provide a safe mechanism to make Sapphire Restore available after installation.

Otherwise, provide Sapphire Restore on the migration drive, with a simple clearly documented launch procedure.

Do not promise automatic first-login execution on distributions where this cannot be reliably and safely implemented.

Do not weaken Secure Boot, disk encryption or operating-system security.

The user must retain control over installation, partitioning and disk erasure.

Support both clean installation and appropriate migration from a retained Windows partition.

Never depend on the old Windows partition surviving installation.

The verified external migration backup must be sufficient to restore selected data even if Windows is completely removed.

# 14. FIRST-BOOT RESTORATION EXPERIENCE

After Linux installation, Sapphire Restore should guide the user through reconstructing their environment.

Where supported and authorized, launch it automatically during the first-login experience.

Otherwise, allow the user to open it directly from the migration drive.

The restoration workflow should:

1. Detect compatible migration archives.
2. Validate the archive format and integrity.
3. Detect the Linux distribution and desktop environment.
4. Identify the current Linux user.
5. Display a restoration summary.
6. Request approval.
7. Restore selected personal files.
8. Install approved compatible applications.
9. Restore compatible settings.
10. Reconstruct the desktop environment.
11. Verify restored files.
12. Present a migration completion report.

The restore process must be resumable.

Do not overwrite unrelated existing Linux files without explicit approval.

Provide conflict handling and recovery options.

Do not delete the migration backup after restoration.

# 15. PERSONAL FILE RESTORATION

Restore selected personal data into appropriate Linux user directories.

For example:

Windows Documents → Linux Documents.

Windows Pictures → Linux Pictures.

Windows Desktop → Linux Desktop, where supported.

Windows Music → Linux Music.

Windows Videos → Linux Videos.

Respect localized and user-configured directory locations.

Preserve relevant folder structures.

Handle incompatible filenames safely.

Translate paths where necessary.

Do not carry Windows filesystem permissions directly into Linux without appropriate conversion.

Ensure restored files belong to the intended Linux user.

Protect private files from unnecessary access by other users.

# 16. BROWSER MIGRATION

Initially support major browsers where their profile formats permit safe migration:

- Chrome.
- Chromium.
- Firefox.
- Microsoft Edge.
- Brave.
- Other browsers after compatibility testing.

Preserve where supported:

- Bookmarks.
- Bookmark folders.
- Browsing preferences.
- Search engine preferences.
- Homepage settings.
- Approved browsing history.
- Extension inventories.
- Compatible extension settings.

Do not blindly copy entire encrypted Windows browser profiles into Linux.

Windows-protected credentials may not be decryptable or portable.

Do not bypass DPAPI, browser encryption or credential protections.

Do not export passwords into plaintext automatically.

Use supported browser import/export mechanisms and legitimate password-manager workflows.

Treat cookies, session tokens and authentication data as sensitive.

Require explicit consent for optional sensitive browser data transfers and only support documented safe methods.

Reinstall compatible extensions through trusted sources.

Clearly identify settings that cannot be migrated.

# 17. DESKTOP RECONSTRUCTION

Sapphire should preserve more than just files.

It should attempt to reconstruct the user's familiar desktop environment.

Discover:

- Wallpaper and wallpaper configuration.
- Dark or light appearance.
- Desktop shortcut names.
- Desktop icon positions.
- Screen resolution.
- Display arrangement.
- Keyboard layouts.
- Regional preferences.
- Selected accessibility preferences.
- Frequently used applications.
- Taskbar and pinned application information where safely discoverable.

Implement desktop-environment-specific restoration adapters.

Initially prioritize Cinnamon and GNOME because of Linux Mint and Ubuntu support.

Consider KDE Plasma and XFCE afterward.

Restore wallpaper.

Recreate compatible application shortcuts using legitimate Linux desktop entries.

Reconstruct desktop icon layouts where the target desktop environment supports reliable placement.

Translate icon positions proportionally when resolution or display arrangement differs.

Recreate pinned application arrangements where supported.

Do not blindly copy Windows shortcut files.

Do not execute arbitrary commands extracted from shortcuts.

Resolve and validate shortcut targets.

Where exact reconstruction is impossible, preserve the closest practical arrangement and explain the limitation.

Do not turn the Linux desktop into a fake Windows clone.

The goal is familiarity, not imitation.

# 18. PROFESSIONAL USER INTERFACE

Sapphire must look like a polished, independently designed consumer product.

The design should be calm, trustworthy and straightforward.

Draw inspiration from:

- Apple Migration Assistant.
- Windows Backup.
- GNOME's native applications.
- Modern Linux installation wizards.
- Professional desktop backup utilities.

Borrow design principles rather than proprietary branding or assets.

Visual direction:

- Restrained sapphire-blue identity.
- Neutral light and dark backgrounds.
- Clear typography.
- Consistent spacing.
- Thoughtful iconography.
- Minimal visual clutter.
- Accessible contrast.
- Simple progress indicators.
- Clear descriptions of irreversible actions.

Do not make the application look like an AI-generated SaaS dashboard.

Avoid:

- Gratuitous gradients.
- Neon effects.
- Excessive rounded cards.
- Glassmorphism.
- Decorative statistics.
- Generic AI sparkle icons.
- Emoji-based controls.
- Huge headings.
- Excessive borders.
- Unnecessary animations.
- Fake functionality.
- Debugging information in normal screens.

Use a centralized design system.

Implement responsive desktop layouts and proper DPI scaling.

Verify the actual rendered application at common laptop and desktop resolutions.

# 19. PRIMARY APPLICATION SCREENS

Implement the following workflow:

1. Welcome.
2. Scan permission.
3. System scan.
4. Migration analysis.
5. Application compatibility.
6. Data selection.
7. Storage requirements.
8. Distribution selection.
9. Drive selection.
10. Final safety confirmation.
11. Backup preparation.
12. Backup integrity verification.
13. Installation media preparation.
14. Ready to install.
15. Linux restoration.
16. Migration verification.
17. Welcome to Linux.

Each screen must have a clear purpose.

Preserve selections when navigating backward.

Provide meaningful cancellation and recovery behavior.

Do not make users repeat completed scans unnecessarily.

# 20. PRIVACY AND SECURITY

Privacy must be a fundamental Sapphire ecosystem principle.

By default:

- All scanning happens locally.
- All migration data stays local.
- No unauthorized telemetry.
- No cloud uploads.
- No advertisements.
- No sale of user information.
- No account required.
- No AI service required to classify personal files.

Use deterministic classification and compatibility rules.

Any future optional cloud or AI functionality must require separate explicit approval.

Do not include personal filenames, credentials or user identifiers in diagnostic reports unnecessarily.

Prevent untrusted migration archives from executing arbitrary code.

Validate all archive paths and manifests.

Treat downloaded installation images and third-party packages as untrusted until verified.

Use least-privilege operation.

Maintain a clear security threat model.

Provide understandable explanations before requesting administrator privileges.

# 21. DATA LOSS PREVENTION

Data integrity is the highest engineering priority.

Never sacrifice data protection for development speed, visual quality or convenience.

Enforce the following:

- No automatic deletion of source files.
- No silent formatting.
- No destructive operations without explicit confirmation.
- No installation-readiness declaration before backup verification.
- No automatic deletion of migration archives.
- No unverified claims of successful restoration.
- No silent overwriting of existing destination files.
- No assumptions that cloud synchronization protects all personal data.

Maintain a migration journal.

Support recovery from interrupted operations.

Where possible, support a dry-run mode that previews actions without modifying disks.

Test destructive storage operations exclusively against disposable disk images, virtual machines or explicitly designated test drives.

Never use my actual operating-system drive as a destructive test target.

# 22. PERFORMANCE AND HARDWARE REQUIREMENTS

Sapphire should work well on older laptops and ordinary consumer computers.

Optimize:

- Filesystem scanning.
- Disk throughput.
- Memory consumption.
- Large directory enumeration.
- Archive creation.
- Hash verification.
- Restoration performance.
- Cancellation responsiveness.

Avoid loading enormous files entirely into memory.

Use bounded worker pools.

Avoid unnecessary duplicate copying.

Provide meaningful progress estimates based on actual measured throughput.

Do not fabricate completion times.

Keep the interface responsive during long operations.

# 23. SAPPHIRE ECOSYSTEM FOUNDATION

Sapphire Migration Tool is the first product in a future software ecosystem.

Establish reusable foundations for future Sapphire products:

- Shared visual identity.
- Shared design tokens.
- Consistent application terminology.
- Reusable UI components.
- Shared privacy principles.
- Secure update architecture.
- Common diagnostic conventions.
- Consistent documentation standards.

Do not build an unnecessary ecosystem account system.

Do not introduce background services merely to prepare for hypothetical future products.

Keep SMT independently usable.

# 24. DEVELOPMENT MILESTONES

## Milestone 1 — Foundation

Establish the repository, Rust architecture, GUI framework, design system, migration manifest and basic test infrastructure.

## Milestone 2 — Windows scanner

Implement real filesystem scanning, application inventory and data discovery.

## Milestone 3 — Migration intelligence

Implement data classification, application compatibility, game handling and storage estimation.

## Milestone 4 — Verified backup

Implement safe archive creation, integrity verification, optional encryption and resumability.

## Milestone 5 — Linux restoration

Implement Linux archive validation, personal file restoration, conflict handling and verification.

## Milestone 6 — Installation media

Implement verified distribution downloads and safe bootable media preparation.

## Milestone 7 — Application restoration

Implement supported native package installation and compatibility recommendations.

## Milestone 8 — Personalization restoration

Implement browser bookmarks, wallpapers, preferences, desktop shortcuts and desktop-environment adapters.

## Milestone 9 — Complete migration testing

Verify end-to-end Windows-to-Ubuntu and Windows-to-Linux Mint migration in disposable virtual environments.

## Milestone 10 — Beta release preparation

Prepare verified installers, documentation, security review, recovery instructions and a polished user experience.

# 25. TESTING REQUIREMENTS

Use synthetic test data and disposable virtual machines.

Test:

- Windows 10 and Windows 11 source environments.
- Ubuntu restoration.
- Linux Mint restoration.
- Large personal file collections.
- Non-English filenames.
- Long filesystem paths.
- Large Steam libraries.
- Non-cloud-backed game saves.
- Corrupted migration archives.
- Interrupted scans.
- Interrupted backups.
- Interrupted restorations.
- Insufficient storage.
- Incorrect passwords.
- Unexpected drive disconnection.
- Duplicate filenames.
- Unsupported applications.
- Unavailable internet connections.
- Invalid installation images.
- Malicious archive contents.
- Desktop environment differences.

Verify restored content using hashes and appropriate metadata comparisons.

Do not claim an operating system or desktop environment is supported without meaningful testing.

# 26. AUTONOMOUS MULTI-AGENT DEVELOPMENT

If native subagents are available, use the established hierarchical model-routing strategy.

- Sol: orchestration and substantial implementation.
- Astra: difficult architecture and storage safety decisions.
- Terra: routine implementation and UI work.
- Luna: exploration, routine testing and documentation.
- Connor: independent security, privacy and data-loss prevention reviews.

Use the smallest sufficient model for each task.

Work on independent components concurrently where safe and beneficial.

Initially limit concurrent subagents to two.

Avoid conflicting modifications.

Do not spend development sessions unnecessarily configuring or experimenting with agents.

If delegation is unsupported, continue development directly.

Conserve subscription usage through focused context, deterministic scripts and concise handoffs.

# 27. PERSISTENT PROJECT DOCUMENTATION

Maintain:

- AGENTS.md — development and operating instructions.
- SAPPHIRE_SPEC.md — authoritative product specification.
- ARCHITECTURE.md — technical architecture.
- STATUS.md — verified implementation state.
- TODO.md — actionable development tasks.
- HANDOFF.md — session continuation.
- SECURITY.md — security requirements and reporting.
- COMPATIBILITY.md — verified migration compatibility.

HANDOFF.md must include the latest verified commit, current blockers, test results and exact next action.

Keep these documents concise and avoid unnecessary duplication.

# 28. CONTINUOUS EXECUTION

Develop across consecutive milestones.

Do not stop after generating a project skeleton.

Do not stop after creating a design mockup.

Do not stop after an isolated test passes.

Do not stop merely because a commit is created.

When one component becomes blocked, advance another independent component.

Continuously implement, verify, integrate and update HANDOFF.md.

Only stop for genuine execution limits, essential authorization, unacceptable data-loss risks, unavoidable blockers or verified completion.

Do not attempt to bypass platform restrictions or administrator permissions.

Do not publish, push or upload the repository without my explicit authorization.

# 29. BETA ACCEPTANCE CRITERIA

Sapphire Migration Tool must demonstrate:

- A professionally designed Windows application.
- Real system discovery.
- Intelligent application and game classification.
- Accurate storage planning.
- User-controlled migration selection.
- Verified backup creation.
- Safe Linux installation media preparation.
- A functional Linux restoration application.
- Successful personal file restoration.
- Compatible application reinstallation.
- Browser bookmark restoration.
- Wallpaper restoration.
- Supported desktop personalization.
- Recovery from interrupted operations.
- No known unresolved critical security or data-loss vulnerabilities.
- Documented compatibility limitations.
- Successful end-to-end migration in disposable test environments.

A visually impressive interface without verified migration functionality does not constitute a beta.

# 30. FINAL DIRECTIVE

Sapphire should become the easiest trustworthy way for ordinary Windows users to move to Linux.

The experience should feel seamless, but the underlying implementation must prioritize reliability, transparency, security and personal data preservation.

Build a real product.

Start with the architecture and actual implementation, then continue across consecutive development milestones.

Do not substitute mockups for functionality.

Do not sacrifice safety for speed.

Welcome to the Sapphire ecosystem.

Begin immediately.