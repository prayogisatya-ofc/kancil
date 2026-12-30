#!/usr/bin/env bash
# Runs inside a clean container: installs the package given as $1, starts it,
# waits for the window, closes it and removes the package.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends xvfb xauth xdotool >/dev/null 2>&1
apt-get install -y -qq --no-install-recommends "$1" >/dev/null 2>&1
. /etc/os-release; echo "$PRETTY_NAME"
useradd -m tester
su tester -c 'cd; export WINIT_UNIX_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1
  xvfb-run -a -s "-screen 0 1280x800x24" sh -c "kancil & p=\$!; for i in \$(seq 100); do xdotool search --name Kancil >/dev/null 2>&1 && { echo window shown; ok=1; break; }; sleep 0.2; done; kill \$p; [ -n \"\$ok\" ]"'
apt-get remove -y -qq kancil >/dev/null 2>&1
[ ! -e /usr/bin/kancil ] && echo removed
