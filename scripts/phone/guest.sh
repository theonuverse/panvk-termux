#!/bin/sh
# Run one shell command inside the Fedora guest on the phone, as the guest user.
# The command travels base64-encoded, so no quoting can break it; stdin is passed through.
# Usage: PW_SSH=<from the owner> scripts/phone/guest.sh 'vulkaninfo --summary'
#        PW_SSH=<from the owner> scripts/phone/guest.sh -d 'long job >~/logs/job.log 2>&1'
#   -d  start a detached session and return at once (long jobs). Its output goes
#       to /dev/null and stdin is not passed, so redirect to a log in the command.
#       nohup and & are no substitute: the login waits for every process in it.
#   PAVE_PHONE       user@host of Termux's sshd (default: from phone.local next to this file, which git ignores)
#   PAVE_GUEST_USER  guest user (default pave)
# The password comes from PW_SSH, set for this one command only; without it ssh asks as usual.
set -e
here=$(cd "$(dirname "$0")" && pwd)
[ -f "$here/phone.local" ] && . "$here/phone.local"
: "${PAVE_PHONE:?set PAVE_PHONE=user@host, or write it to scripts/phone/phone.local}"
if [ -n "${PW_SSH:-}" ]; then
    export SSH_ASKPASS="$here/askpass.sh" SSH_ASKPASS_REQUIRE=force
fi
mode=--no-kill-on-exit
if [ "${1:-}" = -d ]; then
    mode=--detach
    shift
fi
b64=$(printf '%s' "$*" | base64 -w0)
exec ssh -o ConnectTimeout=10 -o ServerAliveInterval=15 -p 8022 "$PAVE_PHONE" \
  "proot-distro login fedora --user ${PAVE_GUEST_USER:-pave} --shared-tmp $mode -- bash -lc \"\$(echo $b64 | base64 -d)\""
