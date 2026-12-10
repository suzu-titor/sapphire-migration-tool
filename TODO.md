# Next milestones

- Exercise Windows discovery against disposable Windows 10 and 11 users, including redirected folders, cloud placeholders and alternate Steam libraries.
- Add partial scan checkpoints and folder-level selection. Add guarded write-time drive inspections for the media helper.
- Extend encrypted transport into the desktop flow. Exercise archive metadata, durability and recovery with large files and disconnected media.
- Exercise restored paths on Ubuntu GNOME and Mint Cinnamon. Add localized directory mapping and desktop preferences.
- Add supported app reinstall and browser bookmark import flows with explicit approval.
- Implement official ISO download and wire Win32 volume lock/dismount into the isolated `sapphire-media-worker` after verifying it in a disposable Windows VM. Keep single-drive preparation gated on preservation tests.
- Complete accessibility, rendering, security, performance and clean Windows guest packaging tests. The experimental per-user installer uses Inno Setup. Keep physical USB writing gated until disposable Windows media tests pass.
