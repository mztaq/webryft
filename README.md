# Webryft

A free, open-source native web development environment written in Rust.

The `experiment/rune-native` branch develops the primary Rune desktop interface.
It currently supports local projects, 43 source formats, native code editing,
safe saving, recovery, recent history, searchable commands, light/dark themes
and resizable workspace panels. Windows builds offer WebView2 Design, Split
and Live views, source-preserving text/attribute/CSS edits, direct canvas selection,
double-click text editing and right-click element actions. Compact icon Insert
tools add standard HTML and local media; Format code supports HTML/CSS/JSON.
Split can preview HTML while editing its external CSS. Home opens without an
example site. LSP, terminal, Git and full feature parity remain migration gates.

Optional [native Discord Rich Presence](docs/discord-presence.md) shares editing
mode, language and session time. Preferences → Settings controls integration and
filename sharing (off by default); exam mode blocks Discord activity and IPC.

## Run the native workspace

Install Rust 1.99.1 with rustfmt and Clippy, the Windows MSVC build tools and
Microsoft Edge WebView2 Runtime. The runtime must be installed before offline use.

```powershell
python scripts/prepare-rune.py
cargo +1.99.1 run --manifest-path experimental/rune/Cargo.toml
```

The first build downloads pinned framework dependencies. The built application
uses local fonts/assets and does not require an internet connection. Website
creation writes ordinary HTML, CSS and JavaScript into an empty local folder.

```powershell
powershell -File scripts/verify-rune.ps1
```

Validation includes formatting, compilation, Clippy, tests, an optimized build,
Rune screenshots/element trees, actual WebView2 browser tests and a scripted
desktop authoring session. See [authoring workflows](docs/authoring.md) for
operation, test evidence and current editing limits.

## Preserved legacy frontend

The root Cargo workspace retains the existing Iced frontend until Rune reaches
all migration gates. Internal `websmith-*` crate names and its historical data
directory are retained for compatibility. New application branding is Webryft.

```powershell
cargo run -p websmith-app
cargo test --workspace
```

See [migration gates](docs/rune-migration.md), [design tokens](docs/design-system.md),
[reference review](docs/reference-review.md) and the [feature checklist](FEATURE_PARITY.md).
