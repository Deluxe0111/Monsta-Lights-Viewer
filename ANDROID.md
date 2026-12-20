# Monsta Lights Android preview

This is an offline rendering test for ARM64 Android 9+ with Vulkan 1.1.
The app requests no network access. It opens directly into a small part of the
desktop demo plaza. Only procedural prim geometry is shared with the viewer.
No login, online regions, avatars, textures, HUDs or RLVa commands are available yet.

## Try the preview

1. Open the **Monsta Android** run for your branch in GitHub Actions. Download
   **Monsta-Lights-arm64**, extract it, and install **Monsta-Lights.apk**.
   Each CI build uses a fresh test key. If Android reports a signature conflict,
   remove the previous **Monsta Lights Preview** first.
2. Check for a purple ring above a dark circular platform with teal lamps.
   In portrait, turn to see the outer columns.
3. Drag from the left half to walk or strafe. Drag on the right to turn and
   tilt. Use both together, then lift either thumb. Only the remaining gesture
   should continue. The camera stays within the plaza boundary.
4. Rotate the phone while walking. Movement should stop until a new touch.
5. Press Home and return. The scene should reappear, with no stuck movement.
   The renderer sleeps between input events when stationary.

On failure record the phone model, Android version, orientation and the action
that triggered it. Startup errors use the MonstaLights logcat tag.

## Build locally

Use Linux x86-64, stable Rust, JDK 17 or later, zip, Android SDK platform 35,
Build Tools 35.0.0 and NDK r28. Set ANDROID_HOME to the SDK and
ANDROID_NDK_HOME to the NDK directory. From the repository root run

```sh
rustup target add aarch64-linux-android
bash mobile/build.sh
```

The script runs host tests, builds the ARM64 library, checks its activity
entry point, packages and signs the APK and verifies alignment and signing.
The local test key stays in the ignored mobile/out directory. Keep it local.
The APK is at mobile/out/Monsta-Lights.apk.
