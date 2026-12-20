# Monsta Lights Android preview 0.6.0

The ARM64 build starts in an offline plaza on Android 9+ with Vulkan 1.1.
The optional Log in button connects to the Second Life main grid. This is an
early test client. Use an alternate account whose last location is safe to visit.
The avatar can appear incomplete to others. There is no RLVa enforcement,
HUD, chat, terrain, inventory browser or outfit editor in this build.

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
   **Refresh appearance and wear missing Current Outfit attachments** is
   off by default. Enabling it requests a server appearance refresh and
   can wear objects visible to others, including scripted items. Use it
   only if you trust the contents of the Current Outfit folder. The client
   waits at least 12 seconds for worn objects and uses add mode once.
   It does not change folder links or request removals.
2. The viewer waits for the simulator to confirm arrival before showing
   **Online**. Required agreements and unexpected login server changes stop
   the attempt. Review any account notices in a desktop viewer.
3. The live view opens behind your avatar. Tap **1P** to move to first
   person, then **3P** to switch back. Check that your own body disappears
   in first person and reappears in third person. If a wall blocks the
   camera, use first person to move clear.
4. Watch the counters for a minute, then turn around. **Mesh** reports
   candidate instances with submitted triangles, cached instances and total
   requested instances, in that order. Offscreen and occluded geometry can
   still be submitted. **Tex** shows resident colour maps used by the batch
   and unique maps selected for streaming (up to 255). **PBR** counts faces
   with a resolved material, including solid colours. **Others** counts
   nearby avatars. Check a printed sign, the floor and a PBR garment.
5. Expect a 256-pixel maximum colour map, simple lighting, cutout transparency
   and a static pose. No normal or metallic maps are fetched. Rigged
   attachments use the shared skeleton without avatar-specific shape
   adjustments. Clothes may clip or be absent. Compare the outfit with a
   second account after 30 seconds. Check both views for head, torso,
   legs and footwear. Turn a full circle within 24 metres of the centre and check for missing
   attachments and objects. Walk towards a distant chair to check that
   detail upgrades. Monitor frame pacing and memory on phones.
   Compare the same room from 10, 40 and 80 metres,
   then turn around. The 96 metre request is a ceiling for object centres
   before accounting for object size. Simulator interest, geometry limits
   and texture availability can reduce actual coverage.
6. Check that movement stops when the stick is released. Tap **Log out** and
   verify the plaza returns. Moving the app to the background requests logout.
   If reconnecting too quickly, wait for the previous session to close.

If a login fails, report just the short L code where shown. L12–L13 are local startup errors, L14 is a region socket error after authentication, L15–L19 identify transport problems, and L20–L28 describe login service responses and redirects. L09 is an unclassified failure.

For other failures, report the displayed status, device model, Android version and
action taken. Never include credentials, codes or private session data.

## Build locally

Use Linux x86-64, stable Rust, a Vulkan driver (Mesa software Vulkan works), JDK 17 or later, CMake, Ninja, zip, Android SDK platform 35,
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
