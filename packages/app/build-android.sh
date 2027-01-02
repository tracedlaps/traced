#!/usr/bin/env bash
# Builds a debug APK and prints its path last. Args go to `cargo build`, --target choosing the ABI:
# aarch64-linux-android unless given, or x86_64-linux-android for the emulator.
# --release signs with $TRACED_KEYSTORE (default ~/.config/traced/release.jks), password in
# $TRACED_KEYSTORE_PASS (default: release.pass beside the keystore).
# --aab builds a signed release bundle for Google Play instead, with the `play` feature (no self-updater).
set -euo pipefail
cd "$(dirname "$0")"
target=aarch64-linux-android profile=dev task=assembleGithubDebug out=apk/github/debug/traced-github-debug.apk args=()
while (($#)); do
    case $1 in
    --target) target=$2 && shift ;;
    --release) profile=app-release task=assembleGithubRelease out=apk/github/release/traced-github-release.apk ;;
    --aab) aab=1 ;;
    *) args+=("$1") ;;
    esac
    shift
done
[[ ${aab-} ]] && profile=app-release task=bundlePlayRelease out=bundle/playRelease/traced-play-release.aab args+=(--features play)
case $target in
aarch64-linux-android) abi=arm64-v8a ;;
x86_64-linux-android) abi=x86_64 ;;
*) echo "no ABI for $target" >&2 && exit 1 ;;
esac

root=$(realpath ../..) env=${target//-/_}
export PATH="$(echo ~/.rustup/toolchains/stable-*/bin):$PATH" # a system Rust lacks the Android targets
llvm=${ANDROID_NDK_HOME:-$NDK_HOME}/toolchains/llvm/prebuilt/linux-x86_64/bin
export "CARGO_TARGET_${env^^}_LINKER=$llvm/${target}26-clang" "CC_$env=$llvm/${target}26-clang" "AR_$env=$llvm/llvm-ar"
cargo build -p app --lib --profile $profile --target $target "${args[@]}"
# Gradle packs every ABI it finds here
rm -rf "$root/target/android/jniLibs"
install -D "$root/target/$target/${profile/dev/debug}/libtraced_app.so" -t "$root/target/android/jniLibs/$abi"

if [[ $profile == app-release ]]; then
    export TRACED_KEYSTORE=${TRACED_KEYSTORE:-$HOME/.config/traced/release.jks}
    export TRACED_KEYSTORE_PASS=${TRACED_KEYSTORE_PASS:-$(<"$(dirname "$TRACED_KEYSTORE")/release.pass")}
fi
rune=$(cargo metadata --format-version 1 | jq -r '.packages[] | select(.name == "rune").manifest_path')
android/gradlew -q -p android "-PjniLibs=$root/target/android/jniLibs" "-PruneHost=$(dirname "$rune")/android/src/main/java" $task
out=$root/target/android/gradle/outputs/$out named=${out%/*}/traced.${out##*.} # the site links to a release's traced.apk
ln -f "$out" "$named"
echo "$named"
