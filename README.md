# andro

Offline-first Android build & deploy tool. A fast, lightweight alternative to Android Studio for the edit-build-run loop.

## Features

- **Global dependency cache** - Download once, use everywhere. Content-addressed (SHA256), shared across all projects.
- **Offline builds** - `andro sync` once, then `andro build`/`install`/`logcat` need zero network.
- **Incremental compilation** - Single `.kt` change → build in <3s (no full `assembleDebug`).
- **TUI dashboard** - Devices, logcat, build output, status in one terminal.
- **Emulator snapshots** - Save/restore emulator state in 2s (qemu savevm).
- **Vendor mode** - `andro vendor` copies all deps to project for fully offline CI.
- **Single binary** - No JVM daemon, no Gradle wrapper, instant startup.

## Installation

```bash
cargo install --git https://github.com/DOMN-git/andro
```

Or build from source:
```bash
git clone https://github.com/DOMN-git/andro
cd andro
cargo build --release
./target/release/andro --help
```

## Quick Start

```bash
cd your-android-project
andro init          # Detects project, creates andro.toml
andro sync          # Downloads all deps to global cache (~/.cache/andro/maven)
andro dev           # TUI: devices | logcat | build | status
# In TUI: press 'b' to build, 'i' to install, 'l' to launch
```

## Commands

| Command | Description |
|---------|-------------|
| `andro init` | Auto-detect project, create config |
| `andro sync` | Download all dependencies to global cache |
| `andro sync --offline` | Verify all deps available offline |
| `andro build` | Incremental build (default: `assembleDebug`) |
| `andro build --watch` | File watcher → auto rebuild + push |
| `andro install` | Fast deploy (`adb install --fastdeploy`) + launch |
| `andro launch` | Launch app on device |
| `andro logcat` | Colored, filtered logcat |
| `andro device list` | List connected devices |
| `andro snapshot save <name>` | Save emulator snapshot |
| `andro snapshot load <name>` | Load emulator snapshot (2s) |
| `andro vendor` | Copy deps to `.andro/vendor/` for offline CI |
| `andro cache stats` | Show cache size/hit rate |
| `andro cache prune --days 30` | Remove old unused artifacts |

## TUI Keybindings

| Key | Action |
|-----|--------|
| `1-4` / `Tab` | Switch tabs (Devices, Logcat, Build, Status) |
| `↑↓` | Scroll / select device |
| `PgUp/PgDn` | Page scroll |
| `Home/End` | Jump to start/end |
| `b` | Build |
| `i` | Install to selected device |
| `l` | Launch app |
| `s` | Sync dependencies |
| `r` | Refresh device list |
| `/` | Filter logcat (tag/regex) |
| `c` | Clear logcat |
| `f` | Toggle follow mode |
| `q` / `Esc` | Quit |

## Configuration

`andro.toml` (created by `andro init`):

```toml
[project]
root = "."
modules = ["app"]
default_module = "app"
flavor = null
build_type = "debug"

[gradle]
jvm_args = ["-Xmx2g", "-XX:+UseG1GC"]
daemon = true
offline = false
parallel = true
configure_on_demand = true

[cache]
global_dir = "~/.cache/andro/maven"
vendor_dir = null
max_size_gb = 10
mirrors = []

[device]
preferred_serial = null
emulator_snapshots_dir = "~/.cache/andro/snapshots"
auto_start_emulator = false

[build]
incremental = true
hot_reload = false
fast_deploy = true
tasks = ["compileDebugKotlin", "assembleDebug"]
```

## Offline Workflow

```bash
# Once (with internet)
andro sync

# Thereafter (fully offline)
andro build
andro install
andro logcat --follow
```

## Cache Management

```bash
andro cache stats
# Cache Statistics:
#   Artifacts: 1,247
#   Size: 2,847.3 MB / 10.0 GB

andro cache prune --days 30
# Pruned 42 artifacts, freed 156.7 MB

andro vendor --dir .andro/vendor
# Add to build.gradle.kts:
# repositories { mavenLocal(); maven(url = ".andro/vendor") }
```

## Architecture

```
andro/
├── andro-core/      # Build engine, cache, device, logcat, project parsing
├── andro-gradle/    # JNI bridge to Gradle Tooling API (stub)
├── andro-tui/       # ratatui-based dashboard
├── andro-cli/       # CLI command handlers
└── andro/           # Binary entry point
```

## Requirements

- Rust 1.70+
- Android SDK (adb, emulator)
- Java 17+ (for Gradle)
- Gradle wrapper in project (`./gradlew`)

## License

MIT