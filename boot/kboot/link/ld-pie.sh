#!/bin/sh
# Wraps ld.lld for xore: the same link, but as a position-independent executable without an interpreter.
exec "${KBOOT_LLD:-ld.lld}" "$@" -pie --no-dynamic-linker -z norelro -z nognustack
