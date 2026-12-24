app-id := "com.local.ChronoCOSMIC"
bin-name := "chronocosmic"

# Build the debug binary
build:
    cargo build

# Build the optimized release binary
build-release:
    cargo build --release

# Run ChronoCOSMIC directly from source
run:
    cargo run

# Type-check without compiling a full binary
check:
    cargo check

# Run unit tests (SQLite CRUD, settings, accounts, and notification windows)
test:
    cargo test

# Install the binary, icon, and .desktop launcher for the current user
install: build-release
    install -Dm755 target/release/{{bin-name}} "$HOME/.local/bin/{{bin-name}}"
    install -Dm644 data/icons/hicolor/scalable/apps/{{app-id}}.svg "$HOME/.local/share/icons/hicolor/scalable/apps/{{app-id}}.svg"
    install -Dm644 data/{{app-id}}.desktop "$HOME/.local/share/applications/{{app-id}}.desktop"
    sed -i "s|^Exec={{bin-name}}$|Exec=$HOME/.local/bin/{{bin-name}}|" "$HOME/.local/share/applications/{{app-id}}.desktop"
    update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
    gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
    @echo "Installed ChronoCOSMIC! Launch it from the COSMIC app launcher."

# Remove the installed binary, icon, and .desktop launcher (keeps your calendar.db safe)
uninstall:
    rm -f "$HOME/.local/bin/{{bin-name}}"
    rm -f "$HOME/.local/share/icons/hicolor/scalable/apps/{{app-id}}.svg"
    rm -f "$HOME/.local/share/applications/{{app-id}}.desktop"
    update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
    @echo "Uninstalled ChronoCOSMIC. Your data in ~/.local/share/chronocosmic/calendar.db was kept."

# Clean Cargo build artifacts
clean:
    cargo clean
