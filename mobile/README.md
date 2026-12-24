# Building Monsta Lights for Android

The Android preview combines a Rust renderer and simulator client in [src](src) with Android controls in [ViewerActivity.java](ViewerActivity.java). Build from the repository root so the shared crates are available.

## Local build

Use Linux x86-64, stable Rust, a Vulkan driver, JDK 17+, CMake, Ninja and zip. Install Android SDK platform 35, Build Tools 35.0.0 and NDK r28. Set `ANDROID_HOME` and `ANDROID_NDK_HOME` to the SDK and NDK directories respectively.

```sh
rustup target add aarch64-linux-android
bash mobile/build.sh
```

The build runs Java and Rust tests, checks native entry points and produces a local test APK in `mobile/out`. Use an isolated device or profile for local builds. A locally signed APK cannot update the project's signed preview.

## Project builds

The [Monsta Android workflow](../.github/workflows/monsta-android.yml) runs on selected changes to `feat/android-port`. Only use **Monsta-Lights-Update-arm64** for in-place updates. Keep the package ID and signing identity stable between builds. If signing is missing after a repository change, restore the existing identity from a protected backup. Do not generate a replacement for an installed preview.

See [ANDROID.md](../ANDROID.md) for test scenarios and known limitations.
