# Source this on a dev machine where osslsigncode / rpm / createrepo_c are not installed: it puts wrappers on PATH that run
# copies unpacked (without root) from the distribution's .deb files in ~/.voidforge-work/tools/x through the dynamic loader
# with an explicit library path (works even where LD_LIBRARY_PATH is ignored). CI installs the real packages with apt instead.
T=${VF_TOOLS:-$HOME/.voidforge-work/tools/x}
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
W=$T/wrap; mkdir -p "$W"
for b in rpmbuild rpmsign rpm rpmkeys createrepo_c osslsigncode; do
  # (this sandbox runs with euid 0 / real uid 1000: child shells drop to 1000, so build dirs created by rpmbuild must be world-writable)
  [ -x "$T/usr/bin/$b" ] && printf '#!/bin/sh\numask 000\nexec /lib64/ld-linux-x86-64.so.2 --library-path "%s/usr/lib/x86_64-linux-gnu" "%s/usr/bin/%s" "$@"\n' "$T" "$T" "$b" > "$W/$b" && chmod +x "$W/$b"
done
export PATH="$W:$PATH"
export RPM_CONFIGDIR=$T/usr/lib/rpm
export GNUPGHOME=${GNUPGHOME:-$ROOT/.deploy/signing/gnupg}
export SIGN_PFX=${SIGN_PFX:-$ROOT/.deploy/signing/voidforge-codesign.pfx}
export SIGN_PFX_PASSWORD=${SIGN_PFX_PASSWORD:-$(cat "$ROOT/.deploy/signing/pfx.pass")}
