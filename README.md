# Open To Do

Open To Do is a local desktop application for managing tasks and lists, designed as an alternative to Microsoft To Do while storing everything in plain `todo.txt` and Markdown files that other programs can read and edit.

![Open To Do main window](docs/screenshot.png)

Your data stays on your computer: no account is required and there is no proprietary backend. The only network request is the optional update check against GitHub Releases, which sends no personal data or telemetry.

## Features

- custom lists and the default “Attività” list;
- smart views: My Day, Important, Planned and All tasks;
- create, edit, complete and delete tasks;
- due dates, recurrence, notes and steps;
- move tasks between lists;
- search across titles and notes;
- manual ordering with drag and drop;
- automatic import of external file changes;
- light and dark theme;
- due-date badge on Linux/KDE and Windows;
- full backups, portable exports and verified restore from ZIP;
- local read-only MCP server for compatible assistants and clients;
- interface localized in English, Italian, Spanish, German and French;
- lightweight update check through GitHub Releases;
- compatibility with data from previous installations.

## Languages

The interface detects the system language among Italian, Spanish, English, German and French, falling back to English for other languages. You can force a language with the `OPEN_TO_DO_LANG` environment variable, for example `OPEN_TO_DO_LANG=de`.

## Updates

By default, Open To Do checks the public GitHub Releases API once at startup and shows the result in the Settings window, where you can also run the check manually or open the release page. Automatic checks can be disabled from Settings → Updates; the manual check remains available. When offline, the check fails silently without blocking the app.

## Platforms

Linux is the primary platform and is used on KDE Wayland. Windows is supported for builds and packaging, but the runtime and the MSIX package have not yet been tested on a real Windows machine.

## Installation

### AppImage (Linux)

Download `open-to-do-X.Y.Z-linux-x86_64.AppImage` from the releases page, then:

```bash
chmod +x open-to-do-X.Y.Z-linux-x86_64.AppImage
./open-to-do-X.Y.Z-linux-x86_64.AppImage
```

The AppImage does not require installation. If your system does not provide FUSE, run it with:

```bash
./open-to-do-X.Y.Z-linux-x86_64.AppImage --appimage-extract-and-run
```

To integrate it into the application menu, use a tool compatible with AppImage or the desktop entry included in the Linux archive. Integration is also required to display the due-date badge on KDE.

### Linux archive

Alternatively, use `open-to-do-X.Y.Z-linux-x86_64.tar.gz`, which contains the binary, desktop entry, icons and installation script:

```bash
tar -xzf open-to-do-X.Y.Z-linux-x86_64.tar.gz
./open-to-do/install.sh
```

The default prefix is `$HOME/.local`. A different prefix can be passed as the first argument:

```bash
./open-to-do/install.sh /tmp/open-to-do-prefix
```

### Windows

- `open-to-do-X.Y.Z-windows-x86_64.zip`: portable executable.
- `open-to-do-X.Y.Z-windows-x86_64.msix`: MSIX package, installable only if signed with a trusted certificate on the destination computer.

## Data and privacy

Default paths:

- Linux data: `$XDG_DATA_HOME/OpenToDo/Liste`, normally `~/.local/share/OpenToDo/Liste`;
- Linux settings: `$XDG_CONFIG_HOME/OpenToDo/settings.json`;
- Windows data: `%LOCALAPPDATA%\OpenToDo\Liste`;
- Windows settings: `%LOCALAPPDATA%\OpenToDo\settings.json`.

The data folder can be changed from the Settings window. It may be a folder already synchronized by an external service.

Inside the data folder:

- `<List>.txt` stores tasks in `todo.txt` format;
- `<List>.notes.md` stores notes and steps indexed by task ID;
- `ordering.json` keeps the manual ordering of smart views;
- `.trash/` contains deleted lists;
- `.local-conflict-<timestamp>.*` files are safety copies created during concurrent edits.

Previous installations that used the name Giorno are read automatically when `OpenToDo` is still empty. New saves always use the `OpenToDo` paths.

### Backup, export and restore

- A **full backup** includes all managed files, including `.trash` and conflict copies.
- A **portable export** includes only data and settings useful for migration.
- **Restore** accepts only a new or empty folder and never overwrites the active data folder.

Archives are ZIP files with a manifest and SHA-256 checksums; legacy archives with the `giorno-backup` manifest are also accepted.

## MCP server

Open To Do includes a local read-only [MCP](https://modelcontextprotocol.io/) server that can be started from the same binary or AppImage:

```bash
open-to-do --mcp
```

The server communicates over `stdin`/`stdout`, opens no ports and sends no data over the network. It uses the data folder configured in the app; to point it elsewhere:

```bash
open-to-do --mcp --data-dir /path/to/data/folder
```

Available tools:

- `list_lists`: lists lists with counts of open, completed, due, overdue, My Day and Important tasks;
- `list_tasks`: filters by list, view, text and completion state;
- `get_task`: returns full task details including notes and steps.

MCP mode never creates, modifies or deletes files. Every call re-reads current data, so changes made in the app are visible without restarting the server. The server does not send data over the network; results are returned to the MCP client you configured.

Example configuration for an MCP client:

```json
{
  "mcpServers": {
    "open-to-do": {
      "command": "/home/your-user/.local/bin/open-to-do",
      "args": ["--mcp"]
    }
  }
}
```

With the AppImage, use the `.AppImage` file path as `command` and add `"--mcp"` to the arguments.

## Development

Requirements:

- Rust, version pinned by `rust-toolchain.toml` (1.100.1);
- `pkg-config` and the native dependencies listed in `.github/workflows/release.yml`;
- on Linux, a Wayland or X11 desktop environment.

Main commands:

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --locked
```

To run the app with temporary data:

```bash
mkdir -p /tmp/open-to-do-home/.local/share/OpenToDo/Liste
mkdir -p /tmp/open-to-do-home/.config/OpenToDo
HOME=/tmp/open-to-do-home \
XDG_DATA_HOME=/tmp/open-to-do-home/.local/share \
XDG_CONFIG_HOME=/tmp/open-to-do-home/.config \
cargo run
```

### Building an AppImage locally

```bash
cargo build --release --locked
curl -fL -o /tmp/appimagetool \
  https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x /tmp/appimagetool
VERSION=1.3.2 APPIMAGETOOL=/tmp/appimagetool packaging/linux/build-appimage.sh
```

The file is created at `dist/open-to-do-1.3.2-linux-x86_64.AppImage`.

## Project structure

| Path | Contents |
| --- | --- |
| `src/` | model, storage, UI, badge, data transfer, i18n, updates and MCP server |
| `assets/` | desktop entry, icons and Windows resources |
| `docs/` | documentation assets such as screenshots |
| `packaging/linux/` | local installation, `AppRun` and AppImage build |
| `packaging/windows/` | MSIX manifest, assets and PowerShell script |
| `.github/workflows/release.yml` | build and release publication |
| `CHANGELOG.md` | version history |
| `RELEASING.md` | release procedure |
| `AGENTS.md` | technical notes and project constraints |

## Current limitations

- there are no accounts, proprietary cloud sync or automatic conflict merge;
- list renaming is not supported;
- search covers titles and notes, not steps;
- Windows packaging and the native Windows badge still need testing on real hardware;
- the Linux badge requires an environment supporting `com.canonical.Unity.LauncherEntry`, such as KDE;
- the AppImage uses the host distribution's graphics and system libraries;
- the MCP server is currently read-only: task creation, editing and completion are planned for a later release.

## License

Open To Do is distributed under the MIT license.
