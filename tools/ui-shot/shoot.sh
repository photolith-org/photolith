#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Photolith contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Runs photolith-gtk under headless mutter at a given display scale inside the
# `cargo xtask ui-shot` container.
# Usage: shoot.sh <scale> <app option>...

set -euo pipefail

# Divisible by 1, 1.25, 1.5, and 2 (required by mutter fractional scales).
readonly MONITOR='3000x2400'
readonly SOCKET='photolith'
readonly SERVER_LOG='/tmp/server.log'

fail() {
  echo "error: $*" >&2
  exit 1
}

# Guard against running on a host desktop, where a second session bus
# hijacks and unmounts the host document portal on exit.
require_container() {
  if [[ ! -e /run/.containerenv ]]; then
    fail 'this runs only in a container; use: cargo xtask ui-shot'
  fi
}

prepare() {
  export HOME='/tmp/home' XDG_RUNTIME_DIR='/tmp/run'
  export XDG_CONFIG_HOME='/tmp/config' XDG_STATE_HOME='/tmp/state'
  local folder
  for folder in "${HOME}" "${XDG_RUNTIME_DIR}" "${XDG_CONFIG_HOME}" \
    "${XDG_STATE_HOME}"; do
    mkdir -m 700 "${folder}"
  done
  # Software Cairo renderer keeps screenshots deterministic across machines.
  export GSK_RENDERER='cairo' GDK_BACKEND='wayland'
  # no accessibility service to talk to
  export GTK_A11Y='none'
}

wait_for_server() {
  local _
  for _ in {1..60}; do
    if [[ -S "${XDG_RUNTIME_DIR}/${SOCKET}" ]]; then
      return
    fi
    sleep 0.25
  done
  tail -n 20 "${SERVER_LOG}" >&2
  fail 'the display server did not start within 15 seconds'
}

display_config() {
  local method="$1"
  shift
  gdbus call --session --dest org.gnome.Mutter.DisplayConfig \
    --object-path /org/gnome/Mutter/DisplayConfig \
    --method "org.gnome.Mutter.DisplayConfig.${method}" "$@"
}

set_scale() {
  local scale="$1"
  local state serial mode
  state="$(display_config GetCurrentState)" \
    || fail 'the display server does not say what it shows'
  serial="$(sed -E 's/^\(uint32 ([0-9]+).*/\1/' <<< "${state}")"
  mode="$(grep -oE -m 1 "${MONITOR}@[0-9.]+" <<< "${state}" | head -n 1)"
  # Method 1 = temporary (valid until mutter exits).
  display_config ApplyMonitorsConfig "${serial}" 1 \
    "[(0, 0, ${scale}, 0, true, [('Meta-0', '${mode}', {})])]" '{}' \
    > /dev/null || fail "the display server cannot show at scale ${scale}"
}

main() {
  require_container
  if [[ "${1:-}" != '--on-bus' ]]; then
    prepare
    exec dbus-run-session -- "$0" --on-bus "$@"
  fi
  local scale="$2"
  shift 2
  mutter --headless --wayland --no-x11 --wayland-display="${SOCKET}" \
    --virtual-monitor="${MONITOR}" > "${SERVER_LOG}" 2>&1 &
  wait_for_server
  set_scale "${scale}"
  WAYLAND_DISPLAY="${SOCKET}" /in/photolith-gtk "$@" \
    || fail 'the app took no screenshot'
}

main "$@"
