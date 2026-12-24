#!/usr/bin/env bash
# Tries install.sh with pretend installers. This one wants the list of folders, as the real one does.
set -uo pipefail
new=$(mktemp -d)
pretend() { cat > "$new/base.run"; cp "$new/base.run" "$new/upgrade.run"; }
pin() { sum=$(sha256sum "$new/base.run" | cut -d ' ' -f 1); sed -E "s/^[0-9a-f]{64}/$sum/" window/install.sh > "$new/install.sh"; }
echo "== sudo's home: $(sudo sh -c 'echo "$HOME"'), and its XDG_CONFIG_HOME: $(sudo sh -c 'echo "${XDG_CONFIG_HOME:-none}"')"
echo "== its list there before: $(sudo sh -c 'test -e "$HOME/.config/user-dirs.dirs" && echo yes || echo no')"
sudo xdg-user-dirs-update; echo "== after a plain sudo xdg-user-dirs-update ($?): $(sudo sh -c 'test -e "$HOME/.config/user-dirs.dirs" && echo yes || echo no')"
pretend <<'RUN'
#!/bin/bash
[ "$*" = "--mode unattended" ] || exit 9
xdg-user-dirs-update
echo "Error reading file $HOME/.config/user-dirs.dirs" > /tmp/installbuilder_installer.log
documents=$(. "$HOME/.config/user-dirs.dirs" && echo "$XDG_DOCUMENTS_DIR") || exit 1
[ -d "$documents" ] || exit 2
[ -e /tmp/fail ] && { echo "Unpacking a file"; echo "::error::shown safely"; exit 3; }
mkdir -p /opt/tracker && touch /opt/tracker/tracker.jar && printf '#!/bin/sh\n' > /opt/tracker/tracker.sh && chmod 755 /opt/tracker/tracker.sh
RUN
bash window/install.sh "$new" > /dev/null 2>&1; echo "== wrong files refused: $?"
pin; touch /tmp/fail; bash "$new/install.sh" "$new" | sed 's/^/== /'; echo "== failing installer: ${PIPESTATUS[0]}"
rm /tmp/fail; bash "$new/install.sh" "$new" | sed 's/^/== /'; right=${PIPESTATUS[0]}; echo "== working installer: $right"
exit "$right"
