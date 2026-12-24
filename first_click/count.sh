#!/usr/bin/env bash
# count.sh HALF CLIPS NOTES PROGRAM COMMIT
#
# Counts what one click does. CLIPS is made and filled if it is not there yet, NOTES is a new
# folder, PROGRAM is the built example `first_click`, and COMMIT is what it was built from.
# Needs ffmpeg, python3-numpy, curl and about 2 GB of space. The rules are in count.py.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
[ -d "$2" ] || bash "$here/fetch.sh" "$2"
mkdir "$3"
/usr/bin/python3 "$here/count.py" clicks "$1" "$2" "$3"
time "$4" "$2" "$3/clicks.csv" > "$3/answers.txt"
/usr/bin/python3 "$here/count.py" table "$1" "$3" "$3/answers.txt" "$5" | sed 's/^/COUNT /'
