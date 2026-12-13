#!/bin/sh
# SSH_ASKPASS helper: prints the password given in PW_SSH. Holds no secret itself.
printf '%s\n' "$PW_SSH"
