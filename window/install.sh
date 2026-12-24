#!/usr/bin/env bash
# install.sh FOLDER : install base.run and then upgrade.run, if they are the files expected.
# What an installer prints is shown only if it fails, and then only its last lines.
set -euo pipefail
from=$1

# Another program's text, made safe for this log: no commands to the runner, no odd signs.
plain() { LC_ALL=C tr -cd '\11\12\40-\176' | sed 's/::/: :/g' | cut -c 1-300; }

ends() { # file
  grep -vE '^ *(Unpacking|Unpacked|Creating directory|Directory already exists)' "$1" | grep -v '^ *$' | tail -n 8 | plain | sed 's/^/    /' || true
}

(
  cd "$from"
  sha256sum --check --strict <<'SUMS'
f2774f0829620b862b8a5d539e042b978664416f99282827aff56eb0bbe16778  base.run
60d1ad332389f7358a02378947ffd67ef9a71b9aa9ffe044d723c71206459dbe  upgrade.run
SUMS
)

# The installer runs `xdg-user-dirs-update` and then reads the list of folders that it
# makes, in the home folder it was given. A runner points that program at another home, so
# the list was never where the installer looked. Here both use the home that sudo gives.
as_root() { sudo env -u XDG_CONFIG_HOME "$@"; }
home=$(as_root sh -c 'echo "$HOME"')
as_root sh -c '
  mkdir -p "$HOME/.config"
  for pair in DESKTOP:Desktop DOWNLOAD:Downloads TEMPLATES:Templates PUBLICSHARE:Public \
    DOCUMENTS:Documents MUSIC:Music PICTURES:Pictures VIDEOS:Videos; do
    mkdir -p "$HOME/${pair#*:}"
    echo "XDG_${pair%:*}_DIR=\"\$HOME/${pair#*:}\""
  done > "$HOME/.config/user-dirs.dirs"
  xdg-user-dirs-update
'
if as_root grep -qxF 'XDG_DOCUMENTS_DIR="$HOME/Documents"' "$home/.config/user-dirs.dirs"; then
  echo "list of folders in place: yes"
else
  echo "list of folders in place: no"
  exit 1
fi
mkdir -p "$HOME/Documents" "$HOME/.config"

for part in base upgrade; do
  chmod 755 "$from/$part.run"
  touch "$from/before"
  status=0
  as_root timeout 600 "$from/$part.run" --mode unattended > "$from/$part.out" 2> "$from/$part.err" < /dev/null || status=$?
  echo "$part installer ended with $status"
  if [ "$status" != 0 ]; then
    echo "  its output:"; ends "$from/$part.out"
    echo "  its errors:"; ends "$from/$part.err"
    # The maker of the installer says that its log is written to /tmp.
    while read -r log; do
      sudo cat "$log" > "$from/log"
      echo "  the end of $(basename "$log"):"; ends "$from/log"
    done < <(sudo find /tmp/ /opt/tracker/ -maxdepth 1 -name '*install*.log' -newer "$from/before" 2> /dev/null || true)
    exit 1
  fi
done
# The program is started without sudo, so it must be able to use its own settings.
sudo chown -R "$(id -u):$(id -g)" "$HOME/Documents" "$HOME/.config"
if [ -x /opt/tracker/tracker.sh ] && [ -r /opt/tracker/tracker.jar ]; then
  echo "start file found, and the program can be read: yes"
else
  echo "start file found, and the program can be read: no"
  exit 1
fi
