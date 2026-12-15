#!/usr/bin/env bash
# Upload build/apt-repo to the Cloudflare R2 bucket behind https://apt.openwaterplotter.com.
# Needs rclone (MIT) and the bucket's S3 token in the environment, which the maintainer holds.
# The packages go first and the signed lists last, so a Pi
# that updates in the middle never sees a list naming a file that isn't there yet.
#
#   bash tools/apt/upload-r2.sh        (reads ~/.secrets/openwater-apt.json, or R2_SECRETS=<file>)
# or export R2_ACCOUNT_ID, R2_ACCESS_KEY_ID, R2_SECRET_ACCESS_KEY [and R2_BUCKET=openwater-apt] first.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
src="$repo/build/apt-repo"
bucket=${R2_BUCKET:-openwater-apt}
# The token: from the environment, or from the maintainer's secrets file (outside the repo; JSON with
# account_id, access_key_id, secret_access_key).
secrets=${R2_SECRETS:-$HOME/.secrets/openwater-apt.json}
if [[ -z "${R2_SECRET_ACCESS_KEY:-}" && -f "$secrets" ]]; then
    eval "$(python3 - "$secrets" <<'PY'
import json, shlex, sys
d = json.load(open(sys.argv[1], encoding="utf-8-sig"))
for env, key in (("R2_ACCOUNT_ID", "account_id"), ("R2_ACCESS_KEY_ID", "access_key_id"), ("R2_SECRET_ACCESS_KEY", "secret_access_key")):
    print(f"export {env}={shlex.quote(d[key])}")
PY
)"
fi
: "${R2_ACCOUNT_ID:?} ${R2_ACCESS_KEY_ID:?} ${R2_SECRET_ACCESS_KEY:?}"
[[ -f "$src/dists/stable/InRelease" ]] || { echo "Nothing to upload: run tools/apt/publish.sh first." >&2; exit 1; }

export RCLONE_CONFIG_R2_TYPE=s3 RCLONE_CONFIG_R2_PROVIDER=Cloudflare
export RCLONE_CONFIG_R2_ACCESS_KEY_ID=$R2_ACCESS_KEY_ID RCLONE_CONFIG_R2_SECRET_ACCESS_KEY=$R2_SECRET_ACCESS_KEY
export RCLONE_CONFIG_R2_ENDPOINT="https://$R2_ACCOUNT_ID.r2.cloudflarestorage.com"
# The token is limited to this bucket, so rclone must not try to create or list buckets.
export RCLONE_CONFIG_R2_NO_CHECK_BUCKET=true

rclone copy "$src/pool" "r2:$bucket/pool" --progress
# The lists change at every release: a short cache time so a Pi sees a new one within minutes.
rclone copy "$src/dists" "r2:$bucket/dists" --header-upload "Cache-Control: max-age=300"
# The public key, for anyone adding the source by hand.
rclone copyto "$src/openwater-archive-keyring.gpg" "r2:$bucket/openwater-archive-keyring.gpg"
echo "Uploaded. Check: apt update on a Pi with the OpenWater source."
