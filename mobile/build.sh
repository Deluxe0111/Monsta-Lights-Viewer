#!/usr/bin/env bash
# Linux x86_64, JDK 17+, SDK 35, NDK r28+, stable Rust.
set -euo pipefail
cd "$(dirname "$0")"
tools="${ANDROID_HOME:?}/build-tools/35.0.0"
bin="${ANDROID_NDK_HOME:?}/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android28-clang"
export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
export AR_aarch64_linux_android="$bin/llvm-ar"
export CXX_aarch64_linux_android="$bin/aarch64-linux-android28-clang++"
export CARGO_BUILD_JOBS=3
export ANDROID_NDK_ROOT="$ANDROID_NDK_HOME"
export CMAKE_GENERATOR=Ninja
jar="$ANDROID_HOME/platforms/android-35/android.jar"
mkdir -p out/{gen,classes,dex}
"$tools/aapt2" compile --dir res -o out/resources.zip
"$tools/aapt2" link -I "$jar" --manifest AndroidManifest.xml --java out/gen -o out/raw.apk out/resources.zip
javac -encoding UTF-8 --release 8 -classpath "$jar" -d out/classes ViewerActivity.java SessionService.java BackgroundPolicy.java Report.java Accounts.java LoginRecord.java WorldOverlay.java MenuPanel.java ChatDock.java Options.java out/gen/org/monstalights/preview/R.java
javac -encoding UTF-8 --release 8 -classpath out/classes -d out/tests tests/LoginRecordTest.java tests/BackgroundPolicyTest.java
java -classpath out/classes:out/tests org.monstalights.preview.LoginRecordTest
java -classpath out/classes:out/tests org.monstalights.preview.BackgroundPolicyTest
"$tools/d8" --min-api 28 --lib "$jar" --output out/dex out/classes/org/monstalights/preview/*.class
(cd out/dex && zip -q -0 ../raw.apk classes.dex)
cargo test --lib
cargo build --locked --lib --target aarch64-linux-android
mkdir -p out/lib/arm64-v8a
"$bin/llvm-strip" -o out/lib/arm64-v8a/libmonsta.so target/aarch64-linux-android/debug/libmonsta.so
"$bin/llvm-nm" -D out/lib/arm64-v8a/libmonsta.so > out/symbols.txt
grep ' T ANativeActivity_onCreate$' out/symbols.txt
for method in input connect logout status panel command portrait; do
    grep " T Java_org_monstalights_preview_ViewerActivity_${method}$" out/symbols.txt
done
cd out
cp "$bin/../sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" lib/arm64-v8a/
zip -q -0 raw.apk lib/arm64-v8a/*.so
"$tools/zipalign" -P 16 -f 4 raw.apk aligned.apk
# A disposable key for local testing. No production signing credentials.
if [[ ! -f preview.jks ]]; then
    keytool -genkeypair -keystore preview.jks -alias preview -keyalg RSA -keysize 2048 \
        -validity 365 -dname "CN=Monsta Preview" -storepass android -keypass android
fi
"$tools/apksigner" sign --ks preview.jks --ks-pass pass:android --out Monsta-Lights.apk aligned.apk
"$tools/apksigner" verify --verbose Monsta-Lights.apk
"$tools/zipalign" -c -P 16 4 Monsta-Lights.apk
