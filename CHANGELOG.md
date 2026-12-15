# Changelog

## [1.3.0] - 2026-12-15

### Added

- Internationalized GUI in Italian, Spanish, English, German and French, with automatic system language detection and English fallback; override with `OPEN_TO_DO_LANG`.
- Lightweight update check through GitHub Releases, with status, release-page button and a Settings option to disable automatic checks.
- Localized diagnostic messages across storage, transfer, MCP, badge and startup paths.

### Changed

- The watcher no longer forces a UI redraw on every poll when there are no external changes.
- Deleting a task now saves ordering data only when it actually contains the removed task.
- Adding a task now clears the input and selects the task only after a successful save.
- Note loading avoids reading the notes file twice per list.
- README and CHANGELOG are now in English; README includes a screenshot.

## [1.2.0] - 2026-12-14

### Changed

- Removed “Open details” from the task context menu: the details panel opens by selecting the task directly.

## [1.1.0] - 2026-12-14

### Changed

- Redesigned the application icon with a stylized check mark inspired by Microsoft To Do, with original colors, proportions and rounded corners.
- Updated Windows assets (MSIX tile and icon) and the package background color.
- The portable Windows build no longer opens a console (DOS) window at startup: the binary uses the GUI subsystem while MCP mode over stdio continues to work.

## [1.0.0] - 2026-12-11

### Added

- First public release under the name Open To Do.
- Local management of lists and tasks in todo.txt format, with Markdown notes and steps.
- Smart views, search, due dates, recurrence, importance and manual ordering.
- Light and dark theme, configurable data folder and due-date badge.
- Settings window with the application version.
- Full backups and portable exports in ZIP with manifest and SHA-256 checksums.
- Verified restore into a new or empty folder without overwriting current data.
- Compatibility with archives, settings and data from previous Giorno installations.
- Local read-only MCP server over stdio, integrated into the binary and the AppImage.
- Release packages for Linux x86_64 and Windows x86_64: AppImage, archive with installer, portable ZIP and MSIX with optional signing.
