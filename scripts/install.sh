#!/bin/zsh
# Builds pawel-todo, installs it to ~/Applications and registers autostart (LaunchAgent).
set -euo pipefail
cd "$(dirname "$0")/.."

APP="$HOME/Applications/PawelTodo.app"
LABEL="pl.pawel.todo"
AGENT="$HOME/Library/LaunchAgents/$LABEL.plist"

cargo build --release

# stop the running instance (if any)
launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
pkill -x pawel-todo 2>/dev/null || true

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/pawel-todo "$APP/Contents/MacOS/pawel-todo"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>PawelTodo</string>
  <key>CFBundleDisplayName</key><string>pawel-todo</string>
  <key>CFBundleIdentifier</key><string>$LABEL</string>
  <key>CFBundleExecutable</key><string>pawel-todo</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$APP" >/dev/null 2>&1 || echo "uwaga: codesign nie powiódł się (aplikacja i tak powinna działać)"

mkdir -p "$(dirname "$AGENT")"
cat > "$AGENT" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key>
  <array>
    <string>$APP/Contents/MacOS/pawel-todo</string>
    <string>--hidden</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ProcessType</key><string>Interactive</string>
  <key>StandardErrorPath</key><string>/tmp/pawel-todo.log</string>
</dict>
</plist>
PLIST
launchctl bootstrap "gui/$(id -u)" "$AGENT"

echo "Zainstalowano: $APP"
echo "Autostart:     $AGENT"
echo "Dane:          $HOME/Library/Application Support/pawel-todo/data.json"
echo "Naciśnij ⌃⌥1, żeby otworzyć pierwszą przestrzeń."
