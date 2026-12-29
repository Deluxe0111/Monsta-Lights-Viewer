# Monsta Lights Android preview 0.26.2

The ARM64 build starts in an offline plaza on Android 9+ with Vulkan 1.1.
The optional Log in button connects to the Second Life main grid. This is an
early test client. Use an alternate account whose last location is safe to visit.
The avatar can appear incomplete to others. RLVa is on by default with partial command support.
There is no HUD renderer, terrain or whole-outfit replacement in this build.

## Inventory order (0.26.2)

When browsing, system folders come first, then custom folders, then loose items.
The selected sort applies within each group. Search and the Outfits gallery
keep their previous ordering. This only changes how inventory is displayed.

## Glossy avatar checks (0.26.1)

Orbit a glossy layered outfit while standing and moving. Check highlights at
UV splits, alpha edges and close-fitting layers. If a line persists, compare
with scene reflections at zero, then restore reflections and try disabling
PBR detail maps separately. Check heat and frame pacing on phones as well.
The 32 detail slots now use 256 px maps, adding 8 MiB with mipmaps.
Depth storage increases by two bytes per pixel.

## Rendering controls (0.26.0)

- Avatars: choose Standard, Self, Self and friends, Everyone or Selected only.
  In People → Nearby → More, choose high priority, standard or automatic per
  person for this login. Base colour and bakes can reach 512, 1024 or 2048 px
  within a separate GPU budget. The CPU keeps a similar sized copy. Source
  resolution and streaming limits still apply. Start at 1024 and 64 MiB.
- Graphics → Transparency: compare cutouts, material blending (including
  face alpha), and blending legacy texture alpha. Check hair, glass, layered
  garments and opaque signs. Sorting is per face instance, not per triangle.
- Check a scaled wall with planar mapping, flipped tiles and rotation. Check
  that touches line up. Default mapping uses the mesh UVs.
- Experimental: enable lighting. Adjust sun, ambient, emission and up to
  eight local point lights. Increase scene reflections on a metallic or shiny
  object. The avatar-centred cube captures opaque scenery within about 48 m
  one face at a time. It excludes avatars and blended glass. It can lag while
  moving and is approximate away from the avatar. Check heat and frame pacing.

## Inventory, Outfits and movement (0.25.0)

- Inventory starts at My inventory. Tap a disclosure arrow to expand a branch
  in place, or the folder name to focus it. Filter or sort visible items.
  Search checks folder names and open items first. Search all inventory folders
  explicitly scans ordinary folders in batches of 12, up to 2,500 matching items.
  Back or changing folders stops the scan. No inventory index is saved to disk.
- Outfits shows saved folders and available thumbnail images. Open one to
  add or replace, rename, wear individual pieces or unlink a saved piece.
  Pick Add to saved outfit on an original, then select a destination and confirm.
  Save current as creates a new folder. Test with a disposable outfit first.
- Home is in the main menu. Interface controls the bottom-right shortcuts.
  Test ground sit, a chair, Stand with shortcuts hidden, flight altitude,
  Controls bindings and RLVa locks. Release script controls is in Controls.

## Experimental lighting (0.24.0)

In a live scene open Settings → Experimental. Both switches start off.

1. Compare the same room with **Soft lighting and highlights** off and on.
   Orbit a curved metal object. Check that highlights move, cutouts still
   work and fullbright signs stay readable.
2. With PBR base colours enabled, turn on **PBR detail maps**. Wait for
   streaming. Compare a normal-mapped wall, rough fabric and an emissive sign.
   Up to 32 extra maps at 128×128 share a separate bank. Missing maps
   use simple shading. Emission brightens the surface only.
3. Walk the same route with the same frame cap and draw distance on each
   setting. Compare frame pacing, warmth and battery use after ten minutes.
   Disable both switches to return to the original renderer.

Version 0.26.0 extends this pass with local lights and scene reflections.

## Background timeout and issue reports (0.23.0)

Stay online in background remains opt-in. Each continuous hidden interval ends after eight hours of elapsed time. A return resets the next interval. The service holds a partial CPU wake lock for at most the remaining time. This costs battery. Android sleep policies, task removal, process death, network loss and simulator disconnects may end it sooner. No automatic credential replay. Check Settings → General and storage → Battery optimisation if connections drop during sleep.

Menu → Report issue works offline. The local log holds at most 6,000 characters. Times are seconds since boot. Phase 3 means online, 4 logging out and 11 disconnected. eventAge measures seconds since a viewer network event, not necessarily a simulator packet. lost is the network library loss flag. The log contains no message bodies, account names, locations, device IDs or raw errors. GitHub is public. By default only version and API level enter the draft. Opting in puts recent events in the URL, which may remain in browser history. Save a reviewed full text file separately to attach it manually. The tester submits the issue.

Test Home and lock for 2, 10 and 60 minutes, return, then try a continuous eight-hour run. Compare service and network events. Check manual logout, task removal, notification logout, report drafts with and without diagnostics, log deletion and export.

## Returning from another app (0.22.1)

With background sessions enabled, test quick app switching, a longer switch and a screen lock in portrait and landscape. Verify the menu and world both return, check the online status and compare chat continuity. The viewer retries the graphics context after three seconds without a submitted frame. If no frame has been submitted after seven seconds, use Retry 3D view without logging out. If the controls are visible over a blank view, Camera also provides Retry 3D view. Frame submission cannot verify the final Android compositor output.

## Background sessions (0.22.0)

Settings → General and storage → Stay online in background is off by default. Enable it and allow notifications. After login, wait for the online notification before switching apps. The avatar remains in-world, including active scripts and restrictions. The notification has no account or message content. Tap it to return or use Log out. Background chat is available in the existing viewer history, without individual message alerts.

Test Home, short screen lock, return, movement release, an IM from a second account, a region change, notification logout, denied permission and removing the task. Verify normal logout with the switch off. Android may suspend networking, kill the process or reclaim the activity. The service now retains the session across activity loss where the process survives. There is no automatic re-login.

## Indoor scenery regression (0.21.2)

Use the same graphics preset and avatar as in 0.21.1. Check the lounge from the railing while stationary, then orbit, walk downstairs and return. Compare the sofa, chairs, plants and table at the same angle. Record whether missing parts reappear on rotation or only after waiting. The viewer again submits all admitted scenery, which may increase GPU work. A nearby mesh that needs a smaller level of detail can request it whenever a slot is available.

## Movement and battery test (0.21.1)

Settings → Graphics → Adaptive frame rate defaults to on. With a 60 fps limit, walk a repeatable indoor route, orbit and stop. After two quiet seconds the limit drops to 30 (a lower selected cap stays lower). A main-screen menu limits the covered world to 5 fps. A lower-display menu does not. Disable adaptive pacing to use the selected limit everywhere, including uncapped mode. Tap the main status text to toggle statistics.

Turn through 360 degrees in a furnished room. Check long walls at the screen edges and repeated furniture. Scenery outside the view stays cached under the normal distance policy.

Compare identical routes with the same brightness, refresh rate, draw distance and warmed cache. Record frame times and battery drain separately, with screen recording off. Check short simulator gaps, a full stop, stairs, touch and stick camera recovery, menu close and switching displays.

## One-time setup for in-place updates (0.20.0)

The 0.19.0 preview used a temporary CI certificate that cannot be reused.
Keep it installed until you have the first **Monsta-Lights-Update-arm64**
artifact. Record any custom settings before the one-time uninstall.
Do not install a **Disposable** build to start saving accounts.

1. On a trusted Windows PC, install [GitHub CLI](https://cli.github.com/)
   and run `gh auth login` with an account authorised to manage the
   repository's Actions secrets and rerun workflows.
2. Download **Monsta-Lights-Disposable-arm64** from the latest successful
   Monsta Android run on feat/android-port. Extract and review
   **Setup-Updates.ps1**. In Windows PowerShell run it from the extracted
   folder with `.\Setup-Updates.ps1`. If Windows blocks downloaded scripts,
   inspect the script before using `Unblock-File .\Setup-Updates.ps1`.
3. Check the repository and build shown. For first setup only, type
   **CREATE**, then **UPLOAD**. The script keeps the private signing
   certificate in Current User → Personal, stores a PKCS12 signing bundle
   in the MONSTA_ANDROID_SIGNING Actions secret and requests a rebuild.
   It refuses to overwrite an existing secret. Only grant workflow editing
   and repository write access to people trusted with this signing identity.
4. In certmgr.msc export **Monsta Lights Android Update Signing v1** with
   its private key to a password-protected PFX. Keep an offline backup and
   protect the password separately. Losing all copies prevents updates.
   If the secret ever disappears, restore the original identity. Never
   generate another key for an existing installation.
5. Download **Monsta-Lights-Update-arm64** from the successful rerun
   and extract **Monsta-Lights.apk**. Uninstall the old disposable preview
   once. Install the new APK. On subsequent releases open the new Update
   APK and choose Update. If Android refuses, check version and certificate
   before doing anything else. Uninstalling or clearing storage erases the
   saved accounts, application settings and cache.

## Saved avatars

- On first login, tick **Save or update this login on this device**. Wait
  for Online. Log out and repeat with the second avatar. Settings are shared
  on this installation. Saved logins are separate and optional.
- Choose **Saved avatars**, select a name and leave Password blank to use
  the saved password. Enter a fresh MFA code when required. To change the
  saved password, type the new one and tick the save box again. A failed
  login should leave the previous entry intact. Editing the name drops the
  saved password selection. **Forget login** removes only the selected row.
- Anyone using the unlocked device can select saved logins. Avoid saving
  accounts on shared devices. The app does not save MFA codes or back up
  the account store. If a record is unavailable, remove it and sign in again.
- Test an in-place update with two saved avatars, a changed camera distance
  and an explicit RLVa choice. Confirm all survive an update, check both
  accounts and verify forgetting one leaves the other intact.

## Vision and camera checks (0.19.0)

- Open **RLVa** from the grid. Compare the restriction and exception lists
  with your script. Try starting a blocked IM and teleporting home or via
  a landmark. Check that the message identifies RLVa.
- With a trusted attachment, test a clear centre and a dark exterior using
  `@setsphere=n,setsphere_distmin:1=force,setsphere_distmax:3=force,setsphere_valuemin:0=force`.
  Walk towards a wall, switch to first person, then release with `@setsphere=y`.
  Compare pixelation, colour separation and the two blur modes on Thor.
  Check a second issuer survives clearing the first.
- Test `@camtextures:<uuid>=n` on legacy and PBR objects, then release
  with the same UUID and `=y`. Check that worn clothing is unchanged.
- In **Camera**, adjust distance, field of view, height and shoulder.
  Choose **Detach camera**. Steer with right stick or look drag and move
  with left stick or movement drag. Aim up or down to change altitude.
  Verify the avatar stays put. **Return to avatar** resumes follow mode.
  Test a camera lock while detached and verify the view snaps back.
- Try emergency release, relaunch and confirm RLVa remains off.

## Stand-up and RLVa checks (0.18.1)

- Stand after changing poses on a linked chair, then walk and sit again.
  Compare with a second viewer. The previous seat's motions should stop,
  your AO should remain active and the new sit should be allowed to replay.
  A simulator animation without any known source cannot be safely attributed
  to furniture.
- Enable RLVa before login. Test normal speech, an emote and a channel 11
  command with a single redirect device. Compare Local on both clients.
  Duplicate callbacks for the same redirected text within 250 ms are ignored.
  After a redirect, identical echoes from the same owned object and name
  within 500 ms are filtered locally. Separate script channels remain distinct.
- In an open IM window apply sendim, recvim and startim separately. Sending
  and receiving have separate notices. Starting a conversation is distinct
  from continuing one with existing messages. Check that a draft remains
  while sending is disabled, blocked arrivals never enter history and a
  release restores the controls. Try a non-exempt contact first, then an
  explicit exception. In Settings → RLVa inspect the active rules, including
  UUID exceptions. Some products exempt the owner or locker by default.

## Furniture and texture streaming (0.18.0)

- High now admits 511 unique maps. The first bank has 255 usable 256 px
  slots and the second has 256 additional 128 px slots. A failed image
  does not reserve a visible slot during its retry delay. A missing PBR
  base image can use a resident or recovered legacy diffuse texture with
  its original UVs and tint. Intentional plain PBR colours remain plain.
- The seated avatar uses the seat linkset and simulator sit rotation,
  independent of the camera. While waiting for animations it bends the
  legs. Seat and linkset-root animations win equal-priority ties. Movement
  clips no longer carry over when sitting.
- To test, choose High and turn off **Walk and run only**. Sit on a scripted
  chair, check animation permission requests, switch between two distinct
  poses and orbit before standing. With statistics on, **Seat** shows how
  many selected local avatar clips have loaded out of the number selected
  while seated. This can include AO clips. It cannot confirm which animation
  the chair script intended. Check a second viewer for the same pose.
- Return to a dense room and watch **Tex** as you orbit. The denominator
  can pass 255 but should stay at or below 511. Check that visible surfaces
  recover after streaming and that overlays and chat portraits still work.

## Inventory (0.17.0)

Open **Menu → Inventory** on the phone or the Thor menu display.
The login folder list is searchable immediately. Search matches folder names
across personal inventory and item names inside the open folder. Open a folder
to fetch its items, 40 rows per page. Use Back to leave details, exit search
or go to the parent. Refresh reloads that folder and Current Outfit.
**In outfit** means the item is linked in Current Outfit. It does not verify
that the simulator has rezzed an attachment or that it is visible.

- Select an item for its type, description and item ID. Links load the target.
  A landmark has a confirmed Teleport action.
- Add or remove one owned clothing item or permanent object at a time.
  Tap twice to confirm. These changes persist on the account. The viewer
  changes individual Current Outfit links and requests a new appearance
  after server readback. If verification fails, refresh before retrying.
  The simulator may still reject a rez or fail to bake.
- **Requests** receives direct resident and object inventory offers.
  Accept sends the appropriate system folder ID, falling back to the root.
  Nothing is automatically worn. Check the destination after delivery.
- RLVa showinv hides the browser. recvshare blocks acceptance. Mobile
  conservatively blocks the corresponding inventory operation for any
  matching category of attachment or clothing lock, including partial locks.
  The world wheel still checks the specific attachment.
- No Library inventory, global item index, editing body parts, folder
  replacement, automatic #RLV delivery, forced wear or asset previews yet.

### Live checks

Use a test account and a spare accessory. Open nested folders, search and page
through a large folder. Verify Back, Refresh and Current Outfit on both
displays. Add the accessory, verify its link in Current Outfit, then remove
it there. Verify the original remains after relogging. Repeat with a clothing
layer and check appearance from a second viewer. Try a locked attachment,
decline an offer, then accept a separate test offer and verify delivery.

## RLVa preview

RLVa starts enabled on fresh installs. Disable it in Settings → RLVa before
login if you have untrusted objects. Saved choices take precedence.
The viewer accepts scripted commands from objects you own, including rezzed
objects, via simulator OwnerSay. An enabled script can redirect what you type
in Local to a script channel. Scripted sitting, standing, rotation and teleport
require a second switch, which defaults off.

Use **Release all and disable RLVa** in that section to clear local rules,
cancel pending named teleports and stop processing new commands. This does
not undo a completed action, remove objects or change their saved state. An
attachment may restore rules when the feature is re-enabled. The report
shows received command and version/status reply counts, active issuers,
rules and rejected behaviours. Rules belong to each object and last only
for the session. A script's clear command clears its own rules.

The implementation targets the desktop 3.4.3 / RLVa 2.4.2 protocol subset.
Numeric version probes are compatibility values. Use @getcommand to check
individual behaviours. Positive reply channels use ChatReply. MonstaCore's
negative @versionnew and @versionnum probes use the simulator's negative
dialog channel. No replies go to public chat or the debug channel.

- Chat supports send and receive filtering, emotes, volume, channel rules,
  redirection, per-resident IM exceptions, secure rules and distance ranges.
- Interaction supports touch restrictions, sit and stand locks, maximum sit
  and touch distance, attachment removal locks, Buy and object payment locks,
  landmark teleport, location, nearby list, tag visibility and always-run.
- Camera supports distance limits. The first active overlay can apply a
  texture with alpha and tint over the world. Controls remain accessible.
- Up to six vision spheres use scene depth and support distance ramps,
  origin, extension, tint, blur, chromatic aberration, pixelation and tweening.
  Object map replacement uses a neutral fallback while streaming.
- Shared #RLV inventory, forced clothing changes, third-party relay, environment changes, overlay tweening, automatic teleport offers,
  full identity masking and automatic return on stand are not implemented.
  Do not rely on the mobile build for a complete conversion sequence.

### Device check

On a test account, have an owned test attachment send @versionnew and
@versionnum on its listen channel. Confirm the report counts two replies.
Use @sendchannel_sec=n,sendchannel_sec:11=add and verify that /11 reaches
the test listener and /12 is refused. Check that a second object's @clear
does not lift the first object's rules. Test @detach=n on a child prim and
verify that a separate attachment can still be removed. Check an overlay
and camera limit, then use the release button. Confirm the view returns,
the report clears and the attachment cannot reapply rules until re-enabled.

## Install and check input

1. Follow the one-time setup above. Use the Update artifact for later builds.
2. In the plaza, walk with the left stick and look with the right. Try both at
   once and release both. The camera should stop. Repeat by dragging on the
   left and right halves of the screen. The sticks use a radial dead zone.
3. Rotate the device or disconnect the controller. Check for stuck movement.
   Return from Home and check that the offline plaza still appears.

## Interaction review and device checks (0.16.0)

| Area | Mobile behavior | Still missing |
| --- | --- | --- |
| People | Nearby and Friends open a direct IM or show actions to invite or request a teleport. Nearby can offer friendship. Friends use the login list and simulator presence updates. Groups supports chat and active group selection. | Search, friend rights, group roles and invitations |
| Requests | The Menu count leads to pending friendship, teleport and script prompts. The same window shows balance, transactions, alerts and teleport errors for this session. | Group notices, background notifications and offline retrieval |
| Script permissions | Review the object, owner and requested permissions. Accept requires a second tap. Unsupported combinations, debit and persistent experience access can only be declined. | Experience management, permissions history and individual permission selection |
| Movement | Stand, sit on ground, jump, toggle flight, step up or down, return home, cancel an eligible teleport and release script controls. | Continuous altitude input and automated navigation |

The world wheel already handles object touch, sit, inspection, contents,
payments, purchases, take/delete and attachment removal. Script dialogs and
text boxes use the main screen. The next interaction gaps, in priority order, are

1. Shared folders and forced outfit workflows for RLVa, including delivery
   into #RLV and scoped locks.
2. Experience consent, revocation and clear warnings about persistent access.
3. Group invitations with fee disclosure, notices and friend rights.
4. Resident search and profile actions outside the nearby list.
5. Persistent navigation targets, maps, voice and background notifications.

On a phone and a Thor, test the following with consenting test accounts.
A queued action has not yet been confirmed by the simulator.

1. Open People, switch tabs, start a friend IM outside nearby range and change the active group. Verify the updated group title. Check presence after the friend reconnects.
2. Exchange a friendship offer, teleport offer and teleport request. Check the Menu count, decline one and accept another. Verify the correct destination. Try jumping and flying using the new controller shortcut choices. Check land, ground sit and stand. Region rules can prevent flight.
3. Use a test seat that requests animation permission. Verify the named permission and owner before accepting. Send a second request and decline. Confirm prompts disappear after expiry or a region crossing. Never grant debit to test this.
4. With RLVa enabled, test sit, unsit, fly, jump, setgroup, tplure, tprequest, showloc and teleport restrictions. Verify release restores controls. Cancel a teleport only when offered. Verify clearing activity preserves pending requests.

## Menu and displays

Tap **Menu** or press controller Start on a phone. Back or B returns to the
grid and then closes it. Movement input is suspended while the phone panel
covers the world. The grid changes between two and three columns.

On a recognised AYN Thor the viewer looks for the compact second display.
Tap **Menu** or Start to return to the grid. **Close** hides the panel and
**Menu** reopens it on the selected display. From the main panel, tap
**Lower screen** to retry directly. Long-press **Menu** to force the main
screen. Use **Settings → Screens and interface → Menu screen** to restore automatic routing or
choose a trusted display. Main and automatic preferences persist. Explicit
display IDs are temporary. Check closing and reopening before and after
login, stick input while using the panel, and unplugging a secondary screen.

- **People** lists up to 100 other simulator avatars within the configured radius, nearest first.
- **Local chat** keeps up to 80 messages in memory. Send speaks in nearby
  chat. A numeric prefix such as `/11 example` sends on that channel.
  Unsupported slash commands are rejected.
- **IMs** shows active chats and available group memberships. Select a
  group to open its chat. Use **People → IM** to message a nearby resident.
  Opening a session invitation requests entry. Group replies require a
  connected session. Direct outgoing messages appear when queued, which
  does not confirm delivery. Group messages rely on simulator echo.

- **Landmarks** reads up to 128 folders and 1,000 direct landmark items under
  Landmarks. Selecting one opens confirmation. Cancel should leave the avatar
  in place. Test travel only to a familiar destination.
- **Camera** selects first or third person. **Region** shows coordinates
  and streaming counters. **Settings** also toggles the status counters.

### Interacting with the world

Tap a visible object to touch it. Drag to walk or orbit as before. Hold still
until the action wheel appears, lift, then tap an action. Tap the centre or
outside to cancel. The wheel stays on the 3D screen on dual-display devices.
Use Touch, Sit, Stand, Inspect, Contents, Pay, Buy or Focus on scenery. More
has Copy UUID, Take, Take copy and Delete. Object inspection shows name,
description, owner UUID and object UUID. Contents is a read-only listing.
Pay and Buy can spend real L$ after confirmation. Take and Delete can remove
a whole linked object. The simulator enforces permissions. Use a disposable
object for testing and cancel spending or removal prompts during a smoke test.

Hold on a resident for Profile or IM. Attachments support object touches and
additional wearer actions. Detaching your own attachment requires confirmation.
Script dialogs and text prompts preserve their simulator, channel and button
index. Check a multi-button panel and compare its response to the desktop
viewer. Test dragging across the panel, holding to cancel, and rotating the
device. No cancelled gesture should send a touch.

Under chat settings, choose display names (default), display names with
usernames or usernames. The choice applies to local and IM history. Until
the name service replies the legacy name is used. Name tags show both names
and the active group title when supplied. Switch tags, titles or local chat
bubbles independently. Only the latest public avatar message appears above
its speaker for ten seconds. Check with another resident that object output,
IMs and numeric channel commands stay out of the bubbles. Tags are screen
overlays and may overlap or appear through walls.

### World chat overlay

The bottom-left preview shows the latest three messages over the world.
Drag the text to keep moving. Swipe horizontally across the strip below it
to reach more conversations. Circles represent residents and rounded squares
represent group chats. Initials stand in for missing or loading pictures.
On phones, tap a tab to preview and tap the selected tab or text to open the
full conversation. On a dual-screen device with the menu on the lower
display, a tab also opens the matching full window there. The selected
conversation is visible on the world screen, including private messages.

Test with two accounts. Start with Local, open an IM from People, then
switch with an unsent draft. Check each draft stays with its recipient.
Confirm the newest message is readable after a long line and that swiping
the strip leaves the camera still. Test a group with an insignia and check
reply routing. Verify the strip clears on logout. Each session holds up to
64 IM conversations with 80 lines each. Chat and drafts are memory-only.
Offline retrieval, cross-login history and background notifications are
outside this preview.

## Settings

Open **Menu → Settings** in the offline plaza or while connected. A slider
applies when released. Preferences are local to this installation. Removing
the APK deletes them. The preview uses High initially.

| Preset | Draw | Highest LOD | Other avatars | Avatar range | Colour maps | Mesh downloads |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Battery saver | 48 m | 8 m | 6 | 32 m | 95 | 6 |
| Balanced | 72 m | 16 m | 12 | 56 m | 159 | 10 |
| High | 96 m | 24 m | 24 | 96 m | 511 | 14 |

Presets enable PBR base colours and apply the limits above plus a frame cap
(30, 45 or 60 FPS respectively). Custom
appears when those controls no longer match a preset. The map limit controls
selection per scene. The two GPU texture arrays stay allocated across preset changes.
Overall draw distance caps the avatar and People radii. Nearby assets
still depend on simulator delivery, mesh availability and geometry limits.

1. Switch from High to Battery saver, turn around and compare counters.
   Restore High and check that distant geometry reappears.
2. Under Camera, change field of view, chase distance and pivot height.
   Check first person independently. Under Touch and gamepad, adjust each
   sensitivity, vertical inversion, stick dead zone and swapped touch zones.
3. Under Screens and interface, try stats, keep awake and menu routing.
   Use Chat and people to adjust text size, scrolling, object messages
   and the People radius. Clearing chat requires a second tap.
4. Restart and check the saved settings. Section and global resets require
   confirmation and preserve the menu display choice and chat history.

### Controls and general preferences

Use the search box to filter settings categories by title, description or control.
The frame limit ranges from 15 to 120 FPS with an unlimited option. Actual
speed depends on display refresh, scene complexity and power management.
Change the shoulder offset to move left or right in third person. Always run
is applied after arrival and on changes.

| Default button | Action |
| --- | --- |
| X | Switch first and third person |
| Y | Local chat |
| L1 | People |
| R1 | Recentre behind the avatar and reset pitch |

In third person, orbit with the right stick or drag the look side of the
screen. The avatar should keep facing the same direction while stationary.
Push the movement stick towards a point on screen to walk that way. The body
turns towards travel. First person keeps body and view together. Check these
controls after logging in, since the offline plaza has no player avatar.

For a motion check, walk past a door frame, release the stick, then orbit
through 360 degrees. Check for judder, overshoot and unexpected body turns.
Repeat while watching a second wearer walking across the view. The first
visit after an uninstall will also be downloading assets.

Remap these under **Controls**. Extra choices include Landmarks, Settings,
Region and Unassigned. Test with the main menu closed or with a secondary
menu visible. Shortcuts pause while editing text. Start and B keep their
menu functions. Whisper and shout apply to public speech. Numeric channels
keep normal volume.

**General and storage** includes Home on login (off uses last location)
and a region-name toggle for the status bar. The Region panel can still
show your position. The app-private cache keeps mesh blocks by LOD, materials
and complete textures. Known avatar bakes bypass it. The default is 512 MiB.
Set zero to stop using disk storage and tap Clear to delete saved assets.
Android can also reclaim cache space. The live scene remains in memory and
new downloads can repopulate the cache.

To check caching, let a scene load, log out and revisit the same position
without uninstalling. Check disk usage and hits / lookups since launch in
General and storage. Clear the cache while offline and check usage again.
The counters cover this app process, including earlier logins.

## Check login on the device

1. Log out of other viewers for the same account. Tap **Log in** and use
   the account name, password and a fresh authenticator code if enabled.
   Enter them only in the app. Saving the login is optional.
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
   and unique maps selected for streaming (up to 511). **PBR** counts faces
   with a resolved material, including solid colours. **Others** counts
   nearby avatars. Check a printed sign, the floor and a PBR garment.
5. Compare two avatars with different heights, faces and builds after
   appearance updates arrive. Walk, stop, then watch the second avatar
   walk while the camera stays still. Check that hair, shoes and fitted
   clothing follow the correct wearer. Trigger a looping dance from the
   second account, then stop it and check that the pose clears. Switch
   first and third person and return from logout to the offline plaza.
   The preview uses the simulator's animation list and bundled walks and
   runs. A missing clip can leave a neutral pose. Only pelvis translation
   is enabled for animation tracks. Under **Settings → Avatars and animation**,
   begin with **CPU skinning** on and **Allow worn meshes to change joints**
   off. These defaults prioritise compatibility. CPU skinning can lower frame
   rates in crowds. Some custom shapes may fit differently with joint changes off.
   If the body still stretches, enable **Walk and run only** to isolate custom
   poses. If stable at defaults, try GPU skinning by disabling CPU skinning,
   then restore CPU skinning before testing mesh joint changes. Compare the same
   two outfits at the same location. These controls affect local rendering only.
   Animation constraints and facial expression morphs are still pending.
   With a mesh body using Bakes on Mesh, check for classic skin protruding
   through the shoes, hands or sleeves. Compare a dark PBR garment after
   textures load. Check a rigid hand attachment during a turn and a walk,
   including linked pieces. Walk past a fixed doorway while watching a second
   avatar move. The camera and wearer should travel together between updates.
   Check that a long teleport snaps to the destination.
   Clothing can clip. Colour maps are limited to 256 pixels with simple
   lighting and alpha cutouts. Turn a full circle within 24 metres of the centre and check for missing
   attachments and objects. Walk towards a distant chair to check that
   detail upgrades. Monitor frame pacing and memory on phones.
   Compare the same room from 10, 40 and 80 metres,
   then turn around. The default 96 metre request is a ceiling for object centres
   before accounting for object size. Simulator interest, geometry limits
   and texture availability can reduce actual coverage.
   Test a furnished interior at 128 metres draw and 32 metres highest detail.
   Walk past small decorations, turn through 180 degrees, and return. Watch
   nearby windows, floor and walls for missing sections. Broad panels and
   large building shells receive priority based on their dimensions. The
   viewer can use a complete lower LOD when a higher one exceeds the budget.
   For a repeatable streaming check, set draw distance to 32 metres. Approach
   a small stationary object from 45 metres, then back out to 45 and return.
   The object should leave the view outside 32 metres and reuse its geometry
   on return. Repeat past 64 metres, where reuse is no longer reserved.
   Compare frame pacing on both passes and check that deleted objects stay gone.
   Offscreen retention is best effort under memory pressure. Textures,
   animated avatars and attachments keep their existing budgets.
6. Check that movement stops when the stick is released. Tap **Log out** and
   verify the plaza returns. Moving the app to the background requests logout by default.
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
