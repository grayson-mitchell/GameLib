#!/bin/sh
# Stands in for osascript in steambridge_dispatch.rs: prints the argument count, then each argument.
printf '%s\n' "$#" "$@"
