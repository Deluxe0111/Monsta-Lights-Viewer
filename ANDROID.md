# Monsta Lights Android preview 0.2.1

The ARM64 build starts in an offline plaza on Android 9+ with Vulkan 1.1.
The optional Log in button connects to the Second Life main grid. This is an
early test client. Use an alternate account whose last location is safe to visit.
The avatar can appear incomplete to others. There is no RLVa enforcement,
HUD, chat, terrain, mesh decoding, inventory or outfit management in this build.

## Install and check input

1. Open the **Monsta Android** run for the branch, download **Monsta-Lights-arm64**
   and extract **Monsta-Lights.apk**. Each CI build uses a fresh test key.
   Uninstall the older preview before installing a new CI build.
2. In the plaza, walk with the left stick and look with the right. Try both at
   once and release both. The camera should stop. Repeat by dragging on the
   left and right halves of the screen. The sticks use a radial dead zone.
3. Rotate the device or disconnect the controller. Check for stuck movement.
   Return from Home and check that the offline plaza still appears.

## Check login on the device

1. Log out of other viewers for the same account. Tap **Log in** and use
   the account name, password and a fresh authenticator code if enabled.
   Enter them only in the app. There is no remember-password option.
2. The viewer waits for the simulator to confirm arrival before showing
   **Online**. Required agreements and unexpected login server changes stop
   the attempt. Review any account notices in a desktop viewer.
3. The live preview shows nearby root objects as boxes, with other avatars
   shown as teal markers. Walking affects the real avatar. A sparsely
   populated location may have little visible geometry. Do not rely on the
   boxes to judge collisions, walls or floor height.
4. Check that movement stops when the stick is released. Tap **Log out** and
   verify the plaza returns. Moving the app to the background requests logout.
   If reconnecting too quickly, wait for the previous session to close.

If a login fails, report just the short L code where shown. L12–L13 are local startup errors, L14 is a region socket error after authentication, L15–L19 identify transport problems, and L20–L28 describe login service responses and redirects. L09 is an unclassified failure.

For other failures, report the displayed status, device model, Android version and
action taken. Never include credentials, codes or private session data.

## Build locally

Use Linux x86-64, stable Rust, JDK 17 or later, CMake, Ninja, zip, Android SDK platform 35,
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
