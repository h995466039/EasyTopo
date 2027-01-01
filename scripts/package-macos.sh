#!/usr/bin/env bash

set -Eeuo pipefail
export LC_ALL=C
export TZ=UTC
umask 022

APP_NAME="EasyTopo"
BUNDLE_ID="com.easytopo.desktop"
APP_VERSION="0.1.0"
APP_BUILD_NUMBER="1"
REPRODUCIBLE_TIMESTAMP="202001010000"

usage() {
    cat <<'EOF'
Usage: scripts/package-macos.sh [--no-build]

Build the desktop and plugin-runner crates offline (unless --no-build is
supplied), rebuild the sample plugin from source, assemble an ad-hoc signed
arm64 EasyTopo.app bundle, create EasyTopo.zip, and verify the signature after
extracting the archive into a temporary directory.
EOF
}

fail() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

require_command() {
    local command_name="$1"
    command -v "$command_name" >/dev/null 2>&1 ||
        fail "required command not found: $command_name"
}

no_build=0
while (($# > 0)); do
    case "$1" in
        --no-build)
            no_build=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            usage >&2
            fail "unknown argument: $1"
            ;;
    esac
done

[[ "$(uname -s)" == "Darwin" ]] ||
    fail "macOS packaging must run on macOS"
[[ "$(uname -m)" == "arm64" ]] ||
    fail "macOS packaging must run on arm64"

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_dir/.." && pwd)"
if [[ -z "${CARGO_TARGET_DIR:-}" ]]; then
    target_root="$repo_root/target"
elif [[ "${CARGO_TARGET_DIR}" = /* ]]; then
    target_root="${CARGO_TARGET_DIR}"
else
    target_root="$repo_root/${CARGO_TARGET_DIR}"
fi
binary_path="$target_root/release/desktop"
runner_binary_path="$target_root/release/plugin-runner"
icon_source="$repo_root/apps/desktop/assets/EasyTopo.icns"
notice_source="$repo_root/apps/desktop/THIRD_PARTY_NOTICES.md"
samples_source="$repo_root/samples"
sample_plugin_builder="$repo_root/scripts/build-sample-plugin.sh"
sample_plugin_bundle="$samples_source/plugins/campus-dual-table.etplugin"
sample_plugin_wasm="$target_root/wasm32-unknown-unknown/release/campus_dual_table.wasm"
expected_sample_files=(
    "access-chain.topo.json"
    "branch-security.topo.json"
    "campus-10000.topo.json"
    "campus-3000.topo.json"
    "campus-fabric.topo.json"
    "campus-workbench.topo.json"
    "collapsed-core-campus.topo.json"
    "core-access-composites.topo.json"
    "dual-hub-campus.topo.json"
    "enterprise-mesh.topo.json"
    "evpn-datacenter.topo.json"
    "ip-bearer-dual-homing.topo.json"
    "ip-bearer-mesh.topo.json"
    "metro-ring.topo.json"
    "minimal-campus.topo.json"
    "mixed-enterprise.topo.json"
    "provider-mpls-wan.topo.json"
    "sd-wan-hub-spoke.topo.json"
    "security-edge-ha.topo.json"
    "spine-leaf-datacenter.topo.json"
    "wlan-campus.topo.json"
)
expected_plugin_assets=(
    "plugins/campus-dual-table.etplugin"
    "plugin-inputs/campus-dual-table/dual-table/inventory.csv"
    "plugin-inputs/campus-dual-table/dual-table/circuits.csv"
    "plugin-inputs/campus-dual-table/merged/campus.dump"
    "plugin-inputs/campus-dual-table/expected.topo.json"
)
expected_sample_bundle_files=(
    "README.md"
    "${expected_sample_files[@]}"
    "${expected_plugin_assets[@]}"
)
# Source-only developer fixtures accepted for the LLDP sample tree but excluded
# from desktop bundles.
source_dev_sample_files=(
    "open-parser/lldp/README.md"
    "open-parser/lldp/lldp_neighbors.csv"
    "open-parser/lldp/lldp_to_package.py"
    "open-parser/lldp/inputs/duplicate-sources.csv"
    "open-parser/lldp/inputs/parallel.csv"
    "open-parser/lldp/inputs/port-id-conflict.csv"
    "open-parser/lldp/expected/campus-lldp.topo.json"
    "open-parser/lldp/expected/duplicate-sources.topo.json"
    "open-parser/lldp/expected/parallel.topo.json"
    "open-parser/lldp/expected/port-id-conflict.topo.json"
    "open-parser/lldp/expected/broken-target.topo.json"
)
lockfile="$repo_root/Cargo.lock"
dist_dir="$repo_root/dist"
app_destination="$dist_dir/$APP_NAME.app"
zip_destination="$dist_dir/$APP_NAME.zip"

assert_sample_bundle() {
    local directory="$1"
    local include_source_dev_files="${2:-0}"
    local readme_path="$directory/README.md"
    local actual_sample_count
    local readme_text
    local sample_file
    local asset_file
    local asset_path
    local actual_entries
    local expected_entries

    [[ -d "$directory" ]] ||
        fail "missing curated samples directory at $directory"
    [[ -f "$readme_path" ]] ||
        fail "missing curated samples README at $readme_path"
    readme_text="$(< "$readme_path")"
    actual_sample_count="$(
        find "$directory" -maxdepth 1 -type f -name '*.topo.json' | wc -l | tr -d ' '
    )"
    [[ "$actual_sample_count" -eq "${#expected_sample_files[@]}" ]] ||
        fail "expected ${#expected_sample_files[@]} curated .topo.json files in $directory, found $actual_sample_count"
    for sample_file in "${expected_sample_files[@]}"; do
        [[ -f "$directory/$sample_file" ]] ||
            fail "missing curated sample file: $directory/$sample_file"
        [[ "$readme_text" == *"$sample_file"* ]] ||
            fail "curated samples README at $readme_path does not list $sample_file"
    done

    actual_entries="$(
        cd "$directory"
        find . ! -type d -print | sed 's#^\./##' | LC_ALL=C sort
    )"
    expected_entries="$(
        {
            printf '%s\n' "${expected_sample_bundle_files[@]}"
            if [[ "$include_source_dev_files" == "1" ]]; then
                printf '%s\n' "${source_dev_sample_files[@]}"
            fi
        } | LC_ALL=C sort
    )"
    [[ "$actual_entries" == "$expected_entries" ]] ||
        fail "samples directory $directory does not match the strict file allowlist"

    for asset_file in "${expected_plugin_assets[@]}"; do
        asset_path="$directory/$asset_file"
        [[ -f "$asset_path" && -s "$asset_path" ]] ||
            fail "missing or empty plugin asset: $asset_path"
    done
}

copy_sample_bundle() {
    local source_directory="$1"
    local destination_directory="$2"
    local relative_file
    local relative_parent

    [[ -d "$source_directory" ]] ||
        fail "missing samples source directory at $source_directory"
    mkdir -p "$destination_directory"
    for relative_file in "${expected_sample_bundle_files[@]}"; do
        [[ -f "$source_directory/$relative_file" ]] ||
            fail "missing curated sample bundle file: $source_directory/$relative_file"
        relative_parent="$(dirname "$relative_file")"
        if [[ "$relative_parent" != "." ]]; then
            mkdir -p "$destination_directory/$relative_parent"
        fi
        cp "$source_directory/$relative_file" "$destination_directory/$relative_file"
    done
}

assert_plugin_bundle_matches_wasm() {
    local bundle_path="$1"
    local wasm_path="$2"
    local built_digest
    local bundled_digest

    [[ -f "$bundle_path" && -s "$bundle_path" ]] ||
        fail "missing or empty sample plugin bundle: $bundle_path"
    [[ -f "$wasm_path" && -s "$wasm_path" ]] ||
        fail "missing or empty freshly built sample plugin module: $wasm_path"

    built_digest="$(shasum -a 256 "$wasm_path" | awk '{ print $1 }')"
    bundled_digest="$(
        unzip -p "$bundle_path" parser.wasm | shasum -a 256 | awk '{ print $1 }'
    )" || fail "could not read parser.wasm from $bundle_path"
    [[ "$built_digest" == "$bundled_digest" ]] ||
        fail "parser.wasm in $bundle_path does not match freshly built $wasm_path"
}

assert_macos_arm64_executable() {
    local executable_path="$1"
    local binary_arches
    local build_info

    [[ -x "$executable_path" ]] ||
        fail "missing executable: $executable_path"
    binary_arches="$(lipo -archs "$executable_path")"
    case " $binary_arches " in
        *" arm64 "*) ;;
        *) fail "$executable_path does not contain an arm64 architecture ($binary_arches)" ;;
    esac
    build_info="$(vtool -show-build "$executable_path")"
    printf '%s\n' "$build_info" |
        awk '$1 == "platform" && $2 == "MACOS" { found = 1 } END { exit !found }' ||
        fail "could not confirm a macOS LC_BUILD_VERSION in $executable_path"
}

for required in vtool lipo codesign plutil ditto iconutil shasum awk sed unzip cargo; do
    require_command "$required"
done

[[ -f "$lockfile" ]] || fail "missing Cargo.lock at $lockfile"
[[ -f "$notice_source" ]] ||
    fail "missing third-party notices at $notice_source"
[[ -f "$icon_source" ]] ||
    fail "missing $icon_source; regenerate it with scripts/make-macos-icon.swift"
[[ -x "$sample_plugin_builder" ]] ||
    fail "missing executable $sample_plugin_builder"

iced_version="$(
    awk '
        /^\[\[package\]\]$/ { name = "" }
        /^name = "iced"$/ { name = "iced" }
        name == "iced" && /^version = "/ {
            gsub(/"/, "", $3)
            print $3
            exit
        }
    ' "$lockfile"
)"
[[ -n "$iced_version" ]] ||
    fail "could not determine the locked iced crate version"

iced_license=""
find_iced_license() {
    local cargo_root="$1"
    local candidate
    for candidate in \
        "$cargo_root"/registry/src/*/"iced-$iced_version"/LICENSE; do
        if [[ -f "$candidate" ]]; then
            iced_license="$candidate"
            return 0
        fi
    done
    return 1
}

if [[ -n "${CARGO_HOME:-}" ]]; then
    find_iced_license "$CARGO_HOME" || true
fi
if [[ -z "$iced_license" ]]; then
    find_iced_license "$HOME/.cargo" || true
fi
if [[ -z "$iced_license" ]]; then
    find_iced_license "$HOME/.cargo-easycodex" || true
fi
[[ -n "$iced_license" ]] ||
    fail "could not find the local iced-$iced_version LICENSE in the Cargo registry cache"

if ((no_build == 0)); then
    printf 'Building desktop and plugin-runner releases offline...\n'
    (
        cd "$repo_root"
        cargo build --offline --release --locked -p desktop -p plugin-runner
    )
fi

printf 'Rebuilding sample plugin from source offline...\n'
(
    cd "$repo_root"
    CARGO_NET_OFFLINE=true "$sample_plugin_builder"
)
assert_plugin_bundle_matches_wasm "$sample_plugin_bundle" "$sample_plugin_wasm"
assert_sample_bundle "$samples_source" 1

assert_macos_arm64_executable "$binary_path"
assert_macos_arm64_executable "$runner_binary_path"

build_info="$(vtool -show-build "$binary_path")"
minimum_macos="$(
    printf '%s\n' "$build_info" |
        awk '$1 == "minos" { print $2; exit }'
)"
[[ "$minimum_macos" =~ ^[0-9]+(\.[0-9]+){0,2}$ ]] ||
    fail "could not parse a minimum macOS version from vtool output"

temporary_parent="${TMPDIR:-/tmp}"
while [[ "$temporary_parent" == */ ]]; do
    temporary_parent="${temporary_parent%/}"
done
stage_dir="$(mktemp -d "$temporary_parent/easytopo-package.XXXXXX")"

publish_complete=0
app_backup_moved=0
zip_backup_moved=0
new_app_installed=0
new_zip_installed=0

cleanup() {
    if ((publish_complete == 0)); then
        if ((new_app_installed == 1)) && [[ -e "$app_destination" || -L "$app_destination" ]]; then
            mv "$app_destination" "$stage_dir/failed-EasyTopo.app" || true
        fi
        if ((app_backup_moved == 1)) && [[ -e "$stage_dir/previous-EasyTopo.app" || -L "$stage_dir/previous-EasyTopo.app" ]]; then
            mv "$stage_dir/previous-EasyTopo.app" "$app_destination" || true
        fi
        if ((new_zip_installed == 1)) && [[ -e "$zip_destination" || -L "$zip_destination" ]]; then
            mv "$zip_destination" "$stage_dir/failed-EasyTopo.zip" || true
        fi
        if ((zip_backup_moved == 1)) && [[ -e "$stage_dir/previous-EasyTopo.zip" || -L "$stage_dir/previous-EasyTopo.zip" ]]; then
            mv "$stage_dir/previous-EasyTopo.zip" "$zip_destination" || true
        fi
    fi

    if [[ -n "${stage_dir:-}" && -d "$stage_dir" ]]; then
        case "$stage_dir" in
            "$temporary_parent"/easytopo-package.*)
                rm -rf -- "$stage_dir"
                ;;
        esac
    fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

app_bundle="$stage_dir/$APP_NAME.app"
contents_dir="$app_bundle/Contents"
macos_dir="$contents_dir/MacOS"
resources_dir="$contents_dir/Resources"
info_plist="$contents_dir/Info.plist"
app_executable="$macos_dir/$APP_NAME"
runner_executable="$macos_dir/plugin-runner"
zip_artifact="$stage_dir/$APP_NAME.zip"

mkdir -p "$macos_dir" "$resources_dir/Licenses" "$stage_dir/icon-check"

iconutil -c iconset "$icon_source" \
    -o "$stage_dir/icon-check/$APP_NAME.iconset"

cat > "$info_plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>$APP_NAME</string>
    <key>CFBundleExecutable</key>
    <string>$APP_NAME</string>
    <key>CFBundleIconFile</key>
    <string>$APP_NAME.icns</string>
    <key>CFBundleIdentifier</key>
    <string>$BUNDLE_ID</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>$APP_NAME</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$APP_VERSION</string>
    <key>CFBundleVersion</key>
    <string>$APP_BUILD_NUMBER</string>
    <key>LSMinimumSystemVersion</key>
    <string>$minimum_macos</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

cp "$binary_path" "$app_executable"
cp "$runner_binary_path" "$runner_executable"
chmod 0755 "$app_executable" "$runner_executable"
cp "$icon_source" "$resources_dir/$APP_NAME.icns"
cp "$notice_source" "$resources_dir/THIRD_PARTY_NOTICES.md"
cp "$iced_license" "$resources_dir/Licenses/iced-LICENSE"
copy_sample_bundle "$samples_source" "$resources_dir/samples"
assert_sample_bundle "$resources_dir/samples"
chmod 0644 \
    "$resources_dir/$APP_NAME.icns" \
    "$resources_dir/THIRD_PARTY_NOTICES.md" \
    "$resources_dir/Licenses/iced-LICENSE"
chmod -R u+rwX,go+rX "$resources_dir/samples"

plutil -lint "$info_plist"
codesign --force --sign - --timestamp=none "$runner_executable"
codesign --force --sign - --timestamp=none "$app_bundle"
find "$app_bundle" -exec touch -t "$REPRODUCIBLE_TIMESTAMP" {} +
codesign --verify --deep --strict --verbose=2 "$app_bundle"
codesign --verify --strict --verbose=2 "$runner_executable"

ditto -c -k --keepParent \
    --norsrc --noextattr --noqtn --noacl \
    "$app_bundle" "$zip_artifact"

mkdir -p "$stage_dir/archive-check"
ditto -x -k "$zip_artifact" "$stage_dir/archive-check"
extracted_app="$stage_dir/archive-check/$APP_NAME.app"
[[ -d "$extracted_app" ]] ||
    fail "archive did not extract to $APP_NAME.app"
assert_sample_bundle "$extracted_app/Contents/Resources/samples"
assert_macos_arm64_executable "$extracted_app/Contents/MacOS/$APP_NAME"
assert_macos_arm64_executable "$extracted_app/Contents/MacOS/plugin-runner"
plutil -lint "$extracted_app/Contents/Info.plist"
codesign --verify --deep --strict --verbose=2 "$extracted_app"
codesign --verify --strict --verbose=2 "$extracted_app/Contents/MacOS/plugin-runner"

mkdir -p "$dist_dir"

if [[ -e "$app_destination" || -L "$app_destination" ]]; then
    mv "$app_destination" "$stage_dir/previous-EasyTopo.app"
    app_backup_moved=1
fi
mv "$app_bundle" "$app_destination"
new_app_installed=1

if [[ -e "$zip_destination" || -L "$zip_destination" ]]; then
    mv "$zip_destination" "$stage_dir/previous-EasyTopo.zip"
    zip_backup_moved=1
fi
mv "$zip_artifact" "$zip_destination"
new_zip_installed=1

codesign --verify --deep --strict --verbose=2 "$app_destination"
publish_complete=1

zip_bytes="$(stat -f '%z' "$zip_destination")"
zip_checksum="$(shasum -a 256 "$zip_destination" | awk '{ print $1 }')"
app_size="$(du -sh "$app_destination" | awk '{ print $1 }')"

printf 'Packaged %s\n' "$app_destination"
printf 'Archive: %s\n' "$zip_destination"
printf 'Minimum macOS: %s\n' "$minimum_macos"
printf 'App size: %s\n' "$app_size"
printf 'Archive size: %s bytes\n' "$zip_bytes"
printf 'Archive SHA-256: %s\n' "$zip_checksum"
