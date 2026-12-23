#!/bin/sh
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
ALPINE=$ROOT/build/alpine
exec bwrap --bind "$ALPINE" / --bind "$ROOT" /kosix --dev /dev --proc /proc --tmpfs /tmp \
	--ro-bind /etc/resolv.conf /etc/resolv.conf --unshare-user --uid 0 --gid 0 \
	--setenv HOME /root --setenv PATH /root/.cargo/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin \
	--chdir /kosix /bin/sh -c "$*"
