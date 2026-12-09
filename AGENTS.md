# Development instructions

Follow SAPPHIRE_SPEC.md for product requirements. Treat personal file integrity as a release gate. Use synthetic fixtures and disposable storage for tests. Preserve source files, protect destination conflicts and require user approval before destructive media actions. Never flash a host drive in a test or publish the repository without authorization.

Keep STATUS.md, TODO.md and HANDOFF.md aligned with evidence from builds and tests. Run cargo fmt, clippy and tests before recording verified results. Platform compatibility requires disposable end-to-end testing.
