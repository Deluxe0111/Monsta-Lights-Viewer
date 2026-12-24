# Monsta Lights Viewer

A 3D Second Life® viewer for Android phones and handhelds, with touch controls, gamepad support and an optional second-screen menu for the AYN Thor.

**Android preview** · ARM64 · Android 9 or later · Vulkan 1.1

[Android builds](https://github.com/Deluxe0111/Monsta-Lights-Viewer/actions/workflows/monsta-android.yml) · [Testing guide](ANDROID.md) · [Report an issue](https://github.com/Deluxe0111/Monsta-Lights-Viewer/issues/new) · [Build from source](mobile/README.md)

## Try the viewer

1. Sign in to GitHub and open the latest successful **Monsta Android** run on `feat/android-port`.
2. Download **Monsta-Lights-Update-arm64**, extract the ZIP and install `Monsta-Lights.apk`. Install over your existing signed preview to keep local data. If Android rejects the update, keep the installed app and check the signing certificate before proceeding.
3. Try moving and orbiting the camera in the offline plaza. For live testing, use a test account and a familiar location.

**Disposable** builds use temporary signing keys and are for isolated testing only.

## What to test

- Explore a region in first or third person, orbit your avatar or detach the camera. Tap an object to touch it or hold to open the radial menu.
- Switch between local chat and IMs, browse inventory and use landmarks. On a dual-screen handheld, move the menu to the lower display.
- Review restrictions in the RLVa menu. Support is partial and enabled by default.
- Enable **Settings → General and storage → Stay online in background** to keep a live session for up to eight hours. Your avatar stays in-world and scripts can remain active. Android power management and network interruptions can end a session sooner.

This preview is under active development. Avatar appearance, scenery and some scripted interactions can differ from desktop viewers. See the [test guide](ANDROID.md) for limitations and reproducible checks.

## Feedback and privacy

Open **Menu → Report issue** to review recent diagnostics or save a text log. GitHub issues are public. Remove personal information before sharing logs or screenshots. Never post passwords, login codes, session tokens or signing keys.

## Origins and licence

Monsta Lights is independently maintained and based on [Aurora Viewer](https://github.com/Aurora-Viewer/Aurora-Viewer). The repository retains the original desktop source, history and attribution. See the [inherited desktop documentation](https://github.com/Deluxe0111/Monsta-Lights-Viewer/blob/46b5f79b1d0e72bba4a821c16a9be8a8712dd620/README.md).

Copyright © 2026 the Aurora Viewer contributors. Distributed under the [GNU General Public License v3 or later](LICENSE). See [third-party notices](NOTICE.md) and [trademark information](TRADEMARKS.md).

Monsta Lights is unaffiliated with Linden Lab, Aurora Viewer and the Firestorm project. Second Life® is a trademark of Linden Research, Inc.
