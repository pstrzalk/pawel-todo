#!/bin/zsh
# Removes the app and autostart. Your data (~/Library/Application Support/pawel-todo) stays.
set -uo pipefail
LABEL="pl.pawel.todo"
launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null
rm -f "$HOME/Library/LaunchAgents/$LABEL.plist"
rm -rf "$HOME/Applications/PawelTodo.app"
echo "Odinstalowano. Dane zostały w ~/Library/Application Support/pawel-todo/"
