#!/bin/sh
# Wraps ld.lld for the test kernel: adds the C object with the Limine requests.
exec "${KBOOT_LLD:-ld.lld}" "$@" "$KBOOT_TEST_OBJECT"
