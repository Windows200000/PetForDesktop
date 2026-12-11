# Design decisions

The decisions behind this rewrite, as they were made while building it: what the owner asked for (Author: owner, with their exact words) and what was decided along the way (Author: assistant). Entries that only concerned the owner's own computer setup are left out, so some ids are missing.

Each entry: Date, Author, Scope, Status, Topics, Keywords, Words (exact words), Summary, and sometimes Links to related entries.

<!-- INDEX:START -->
D-001 Reuse existing pixel art assets [assets, petfordesktop]
D-002 Efficiency and low power first [performance, petfordesktop]
D-004 Fox follows screen content under it [petfordesktop, behaviour]
D-005 One-to-one clone first [petfordesktop, fidelity]
D-006 Optimizing is allowed if behaviour is unchanged [petfordesktop, performance]
D-007 Built-in pixel art editor [petfordesktop, features]
D-009 Polished editors for all configurable things [petfordesktop, ui]
D-010 Landing inside text is fine; no extra ground filter [petfordesktop, behaviour]
D-012 Own content folder; old original files still work [petfordesktop, config]
D-013 New additions faithful to original style and structure [petfordesktop, style]
D-014 Credit original creator; port README credits [petfordesktop, credits]
D-015 Per-pet remove and style selector [petfordesktop, features]
D-016 Climb vertical lines in screen content [petfordesktop, behaviour]
D-020 Continue on my own, do not ask what next [petfordesktop, workflow]
D-022 Patreon icon in menu; no Discord link yet [petfordesktop, credits]
D-023 Default one orange and one blue fox; pets persist [petfordesktop, workflow]
D-024 Face the jump direction after climbing [petfordesktop, behaviour]
D-029 Climb demo follows vertical edges in windows [petfordesktop, behaviour]
D-030 Settings order: toggles/buttons then sliders by use [petfordesktop, ui]
D-031 Bubble off by default; random climb + jump off [petfordesktop, behaviour]
D-032 No auto-update, releases button only [petfordesktop, security]
D-033 Never hop onto a floor it stood on recently [petfordesktop, behaviour]
D-034 Self-contained app with a real installer [petfordesktop, install]
D-035 Climb only by plan to a higher floor [petfordesktop, behaviour]
D-036 Climb demo avoids monitor edges [petfordesktop, behaviour]
D-037 Demo/Info debug overlay replaces climb demo [petfordesktop, ui]
D-038 Fox above other topmost windows except Task Manager [petfordesktop, behaviour]
D-039 Popup bubble position editable per sprite [petfordesktop, ui]
D-040 Own data format, imports the original files [petfordesktop, config]
D-041 One-off tools favour ease of use over speed [petfordesktop, ui]
D-042 Animation logic matches the original 1:1 [petfordesktop, fidelity]
D-043 Climb ends in a full arc jump onto the floor [petfordesktop, behaviour]
D-044 Clean up all panels except Settings, keep the look [petfordesktop, ui]
D-045 Sprite editor reuses common start/end frames [petfordesktop, ui]
D-046 Extra pet assets only with checked licences [petfordesktop, assets]
D-047 Code may be restructured for clarity [petfordesktop, workflow]
D-049 Demo buttons start the action at once [petfordesktop, behaviour]
D-050 Original edge rule; debug views not captured [petfordesktop, behaviour]
D-051 Vertical edges shorter than a jump are ignored [petfordesktop, behaviour]
D-052 Every climb searches wide, not only the demo [petfordesktop, behaviour]
D-053 Floors searched along the whole edge, during the climb too [petfordesktop, behaviour]
D-054 Random floor within jump range of an edge; jump on early [petfordesktop, behaviour]
D-055 Fox may stand on lines near the screen top [petfordesktop, behaviour]
D-056 Sleep-forever after a pause stays as in the original [petfordesktop, behaviour]
D-058 Speech bubbles switched on and off in a grid [petfordesktop, ui]
D-059 Drop and sleep bubbles off by default [petfordesktop, ui]
D-060 Animation categories with their own bubbles [petfordesktop, ui]
D-061 Missing pet animations checked side by side [petfordesktop, assets]
D-062 Love meter slow and a bit random [petfordesktop, behaviour]
D-063 A click pets the fox instead of dragging [petfordesktop, behaviour]
D-064 Profiling with an external profiler only [petfordesktop, workflow]
D-065 Petting plays its own animation when awake [petfordesktop, behaviour]
D-066 Love meter pauses while the PC is unused [petfordesktop, behaviour]
D-067 Jiggling the mouse over the fox pets it [petfordesktop, behaviour]
D-068 Only free art for new pets [petfordesktop, assets]
D-069 Follow only when the line itself moves [petfordesktop, behaviour]
D-070 The Zeenaz cat stays in [petfordesktop, assets]
D-071 Follow content off by default, option near the top [petfordesktop, behaviour]
D-072 Settings tabs grouped by animal [petfordesktop, ui]
D-073 Orange fox reference beside edited pictures [petfordesktop, ui]
D-074 One Bubbles tab instead of Categories [petfordesktop, ui]
D-075 Colour variants per animal [petfordesktop, ui, assets]
D-076 Create new animals [petfordesktop, ui, assets]
D-077 Public repo: GIFs on top, decisions included [petfordesktop, publishing]
<!-- INDEX:END -->

## Entries

<!-- Add new entries below this line, newest last. -->

## D-001 Reuse existing pixel art assets
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: assets, petfordesktop
- Keywords: pixel art, sprites, reuse, assets
- Words: "Reuse the assests etc, since I dont trust u to do good pixel art."
- Summary: Reuse the original project's sprites/assets; do not draw new pixel art (e.g. climbing uses the walk sprite rotated).

## D-002 Efficiency and low power first
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: performance, petfordesktop
- Keywords: efficiency, power, battery, cpu
- Words: "Focus on efficiency and low power consumption."
- Summary: Design for minimal CPU/GPU wakeups and low power draw (idle when possible, low frame rate, no busy loops).

## D-004 Fox follows screen content under it
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: cutout, screen content, window resize, drag, patch, tracking, edge detection
- Words: "the fox should move with the cutout of the screen its on (not just the window, since the window can resize and drag with elements within it responding and moving in a way that petfordesktop cant parse.)"
- Summary: The fox must follow the screen content (pixel patch) it stands on, not only window rectangles, since content inside windows can move/resize in ways window rects cannot see. Implement low-rate small-patch screen capture tracking under the feet (keep power use low, see D-002).
- Links: refines D-002

## D-005 One-to-one clone first
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, fidelity
- Keywords: clone, one to one, same size, physics, behaviour, parity, deviation
- Words: "I need u to have it actually be a one to one clone to start with, jsut with the few differences I mentioned"
- Summary: The Rust port must match the original (sizes, physics values, collision approach, behaviour, menus) exactly. Only the user-requested differences are allowed: Rust, tray, climbing along vertical edges (alongside the bubble), efficiency/low power, following screen content under the fox. Any other deviation must be asked about first and listed.
- Links: refines D-001, D-002

## D-006 Optimizing is allowed if behaviour is unchanged
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, performance
- Keywords: optimize, behaviour, parity
- Words: "Or u can optimize it if u want, but dont change behaviour"
- Summary: Internal optimizations (e.g. cheaper collision sampling, fewer wakeups) are fine as long as the visible behaviour stays identical to the original.
- Links: refines D-005, D-002

## D-007 Built-in pixel art editor
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, features
- Keywords: pixel art editor, sprites, emotes, editor, drawing
- Words: "add a builtin pixel art editor for sprites and emotes."
- Summary: Add a built-in pixel art editor (for sprite sheets and emotes) to the app, so the user draws the art themselves. This is an allowed difference from the original. Do it after the faithful core port works.
- Links: refines D-001

## D-009 Polished editors for all configurable things
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: editors, settings, config, polished, aesthetic, linux, simple, clean, transparent windows
- Words: "also go on adding POLISHED editors for all the other configurable stuff. Big focus on polished. It should have a linux-like simple clean aesthetic, not the current trendy fancy AI stuff. Possible with seethrough windows, just very similar to what the original has."
- Summary: After the core port and pixel editor, add editors for all other configurable things (settings, animation graph, etc.). Big focus on polish. Look: simple, clean, linux-like, similar to the original's ImGui windows (see-through allowed). No trendy/fancy modern styling.
- Links: refines D-005

## D-010 Landing inside text is fine; no extra ground filter
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: edge detection, text, ground, landing, has_run, original collision
- Words: "And just revert the d10 fix, it being inside text is not that bad"
- Summary: The ground test is exactly the original one (edge-pixel ratio in the foot box); the extra "horizontal run" filter against landing in the middle of text is removed. Landing inside text is acceptable.
- Links: refines D-005

## D-012 Original config files may be modified; separate folder, old files keep working
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, config
- Keywords: content folder, setting.yaml, animation.yaml, compatibility, original files
- Words: "U can modify the original files, tho they should live in another folder than teh c version, and the old fiels should still work in the new version"
- Summary: Old original config files copied into the new version must always behave as expected; new keys get defaults. The Rust version may extend/modify the original config/content files, but its copies live in its own folder (%APPDATA%\PetForDesktopRs\content), never the C version's. Original-format setting.yaml, animation.yaml and sprites must still load unchanged.
- Links: refines D-005

## D-013 New additions must be faithful to the original's style and structure
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, style
- Keywords: animation style, paged, menus, faithful, additions, climbing, UI
- Words: "remember like the animation style and stuff the old onehas, and teh way actions are paged etc. Analyze that and make sure to keep new additions faithful"
- Summary: New features (climbing, editors, menus, popups) must match the original's look and structure: nearest-neighbour pixel art in sprite sheets with fixed per-node framerates, behaviour as yaml nodes+transitions, ImGui-style flat dark windows, the context menu opening separate settings pages (not native Windows menus).
- Links: refines D-005, D-009

## D-014 Credit the original creator and the README credits
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, credits
- Keywords: credits, patreon, support original creator, contributor, readme, license, attribution
- Words: "Also port the rightclick with patreon but name it support original creator. Also include like all the other credits stuff and the credits from github readme"
- Summary: Keep the right-click Patreon entry but label it "Support original creator". Include all credits: the upstream README's Contributor list and the other credit/licence material (MIT licence, sprite artists, libraries), visible in the app (Credits page) and in a CREDITS file.
- Links: refines D-001

## D-015 Per-pet remove and style selector; climb vertical screen-content lines
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, features
- Keywords: remove pet, pet selector, style, blue, inverted, climb, vertical line, horizontal, jump
- Words: "Also it has spawn pet, but there is no remove this pet. Then each pet should have a selector, I actaully like having 2 with one being blue and inverted like this, so keep it in as both styles."
- Summary: Add "Remove pet" for the pet that was clicked. Each pet has a style selector; keep both styles: Original and Blue (inverted hue). Two pets with different styles must be possible.
- Links: refines D-005

## D-016 Climbing must work on vertical lines in screen content
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: climb, vertical line, window edge, jump to horizontal line
- Words: "Ive jsut seen it climb the edge of the screen, but no vertical lines. THats what I wanted so it climbs a vertical line and then jumps to a nearby horizontal one"
- Summary: Climbing must not be limited to the monitor edge: the fox climbs any vertical line in screen content (window edges, bars, detected from the screen pixels) and at its top jumps onto a nearby horizontal line.
- Links: refines D-004

## D-020 Continue on my own, don't ask what to do next
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, workflow
- Keywords: continue, autonomous, don't ask, next step
- Words: "just continue by urself dont ask me what to do first"
- Summary: Work through ROADMAP.md on my own, in order; do not ask which item to do next. Only ask when a real decision is the user's (deviation from the original, ambiguity about behaviour).
- Links: refines D-017

## D-022 Patreon icon in the menu; no Discord link for now
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, credits
- Keywords: patreon icon, discord, join us, menu, logo
- Words: "catually wait on the discord link, dont include it yet"
- Summary: The "Support original creator" menu entry shows the Patreon logo (as the original does). Do NOT include the Discord link/"Join us!" entry anywhere yet (menu, credits, CREDITS.md) until the user says so.
- Links: refines D-014

## D-023 Default is one orange and one blue fox; pets persist
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, workflow
- Keywords: one pet, two pets, blue, orange, spawn, default style, persistent, restart, settings
- Words: "Make default be one orange and one blue fox, but the foxes should be persistent across restarts (their settings, not positions)"
- Summary: First start (no saved pets) spawns two foxes, one Original (orange) and one Blue. After that the app restores the saved pets on every start: their count and each one's settings (style etc.), never their positions. The default style for newly spawned pets stays a setting (Original by default).
- Links: refines D-021, D-015

## D-024 After a climb jump the fox faces the jump direction
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: climb, jump, facing, direction
- Words: "WHen it jumps from climbing it should always face in the direction it jumps to."
- Summary: When the fox leaves a climb with a hop, its facing (side) must be the horizontal direction of that hop.
- Links: refines D-016

## D-029 Climb demo must follow vertical edges inside windows
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: climb demo, vertical edge, window content
- Words: "climb demo doesnt follow vertical edges inside windows, it just jumps to edge"
- Summary: The Climb demo button must find a real vertical edge in the screen content (inside windows) and walk the fox to it, falling back to the screen edge only when none exists.
- Links: refines D-016

## D-030 Settings order: toggles and buttons first, then sliders by likely use
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: settings, order, sliders, toggles
- Words: "the settings should be ordered by what is most likely used, with all the toggle ones and buttons first, then the sliders in order of what users probably want to edit the most"
- Summary: On the Settings page put all checkboxes and buttons first, then the sliders ordered by how likely users are to edit them (scale, bounciness, friction, gravity, FPS first; technical ones last).
- Links: refines D-009

## D-031 Bubble off by default; fox climbs on its own and jumps off at a random point
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: bubble, fly, climb, random, jump off, horizontal line, pause
- Words: "In the climb demo it sometimes pauses while climbing up, it should jsut continually climb up."
- Summary: Bubble flight (fly node) is off by default (setting Bubble, GamePlay section, checkbox in Settings). Instead the fox at random times makes a climb plan (D-035) to a higher floor. Climbing must be continuous with no pauses.
- Links: refines D-016, D-024

## D-032 No auto-update; only a button that opens the original's releases page
- Date: 2026-12-10
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, security
- Keywords: update, auto update, updater, download, releases, dangerous
- Words: "Yh thats better anyway, auto update is kinda dangerous"
- Summary: Never port the original's auto-updater (it downloads and runs an installer). Keep the "Original releases" button that only opens the releases page in the browser. No background network calls.
- Links: refines D-011

## D-033 Never hop onto a floor it stood on recently
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: climb, same edge, same floor, recently, repeat
- Words: "It can climb the same edge, it sjsut shouldnt climb to teh same floor it was on recently"
- Summary: Climbing the same wall again is fine. A climb must never target or land on a floor (horizontal line) the fox stood on in the last 90 s (90 s and 10 px tolerance are my choice).
- Links: refines D-035

## D-034 Self-contained app with a real installer
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, install
- Keywords: installer, uninstall, start menu, startup, autostart, self contained, original files, import, data folder
- Words: "It should have the same install and start on startup etc."
- Summary: Install like the original did: an Apps & Features uninstall entry, a Start menu shortcut, and start with Windows. The app must be self-contained (no dependency on the original being installed). At install/first run it writes its full content (sprites, settings) into its data folder, and if it finds the original's files it copies them in.
- Links: refines D-012, D-040

## D-035 Climb only by plan to a higher floor
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: climb, plan, target, higher floor, jump, arc, pathfinding, touch wall
- Words: "Maybe already start targetting some higher floor, taht is relatively close to an edge (I mean vertical by edge) and then jumps the last bit from its floor onto the edge, and then  ones its as high as th etargetted floor, ti jumps in a normal jump arc from the edge to the floor"
- Summary: The fox climbs only through a plan: pick a higher floor close to a vertical edge, walk toward that edge, jump the last bit onto it, climb until level with the floor, then jump in a normal arc onto the floor. With no reachable higher floor it does not climb at all (no random wall-touch climbing).
- Links: replaces the random climb part of D-031; refines D-016, D-024

## D-036 Climb demo avoids monitor edges
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: climb demo, monitor edge, screen edge, walk left
- Words: "climb demo should try its best to never use the monitor edge"
- Summary: The demo climb picks edges inside the screen content; it uses a monitor edge only when there is no other option.
- Links: refines D-029, D-035

## D-037 Demo/Info debug overlay replaces climb demo
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: debug overlay, demo, info, detected lines, pathfinding, follow, buttons, random actions, context menu
- Words: "Add a debug overlay, that exposes currently detected lines, that also displays the climb pathfinding, and that shows the sam ebut moving lines for follow in a different colour. The overlay also should have buttons for trigerring all the random actions and be right in the rightclick menu and replace the individual demo climb. Name it demo/info."
- Summary: A "Demo/Info" entry in the right-click menu (replacing "Climb demo") opens a debug overlay: detected lines, the climb plan path, follow-tracked moving lines in another colour, and buttons that trigger every random action.

## D-038 Fox above other topmost windows except Task Manager
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: z-order, topmost, behind, taskbar, startallback, task manager, always on top
- Words: "But be careful to not draw over always on top task manager, thats the only exception."
- Summary: The fox must stay above other windows, including other always-on-top ones and custom taskbars (StartAllBack). The one exception: it stays below an always-on-top Task Manager.

## D-039 Popup bubble position editable per sprite
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: bubble, popup, emote, position, offset, climb, sprite editor
- Words: "When climbing, the bubbles are too low, maybe bubbles position should also be set in sprite editor."
- Summary: Each sprite sheet has an emote-bubble offset that can be edited in the sprite editor; the climb sprite defaults to a higher position.

## D-040 Own data format, imports the original files
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, config
- Keywords: data structure, format, import, convert, original files, yaml
- Words: "we can have our own efficient data structure, we just need to be able to import the files from the old one and convert them."
- Summary: The Rust version may store its data in its own efficient format, as long as it can import the original's files and convert them. All pixel art stays importable and exportable as plain image files.
- Links: refines D-012

## D-041 One-off tools favour ease of use over speed
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: editor, settings, one-off, user friendly, intuitive, performance, background
- Words: "Any of this oneoff staff should focus on intuitive, user friendly over performant, teh only performant part needs to be the thing running constantly in the background."
- Summary: Editors, menus, installers and other things used now and then should be intuitive and friendly first; only the always-running background part (the pets) must be efficient.
- Links: refines D-002

## D-042 Animation logic matches the original 1:1
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, fidelity
- Keywords: animation, state machine, nodes, transitions, original, one to one, faithful
- Words: "But the animation logic, except for our pure additions, must always match 1 to 1 with the original. Its done really well"
- Summary: The animation state machine (nodes, transitions, timings, physics hooks) behaves exactly like the original. Only our own additions (climbing, plans, follow, bubble-off) may differ, and they must not change the original paths.
- Links: refines D-005, D-006

## D-043 Climb ends in a full arc jump onto the floor
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: climb, jump, arc, landing, edge, falls off
- Words: "The climb and jumps sometimes dont succeed, it lik etries but then lands too much on the edge and falls right down, it hsoul djust always do the arc jump"
- Summary: Leaving the wall is always a proper arc jump that lands well onto the target floor (not at its very edge), so the fox does not slip off.
- Links: refines D-035

## D-044 Clean up all panels except Settings, keep the look
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: panels, pets, animation editor, sprite editor, style, cleanup, usability, look
- Words: "tbh all the panels except settings need a cleanup, eespecially animations is terrible to use."
- Summary: Rework every editor panel except Settings for usability (Animation first), keeping the current visual look.
- Links: refines D-009, D-041

## D-045 Sprite editor reuses common start/end frames
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: sprite editor, frames, common frames, start frame, end frame, insert, reuse
- Words: "Sprite editor doesnt work either rn and it should have much better ui, and also identify stuff like common start/end frames from the animations and make them easily insertable."
- Summary: The sprite editor must work and be much easier to use. It finds frames that animations share (typical start and end frames) and offers them for one-click insertion.
- Links: refines D-007, D-044

## D-046 Extra pet assets only with checked licences
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, assets
- Keywords: cat, elthen, toffeecraft, itch.io, asset pack, licence, license, animations, mapping
- Words: "ensure they all match all the same animations, and if they dont I have to manually and throughly check the other corelations, so it still looks good."
- Summary: New pet types (cats etc.) may come from asset packs only after their licence is checked and followed (credits, no forbidden redistribution). Every needed movement animation must exist or be derivable; where a pack's animations do not map one to one, the owner checks the mapping by hand before it ships.
- Links: refines D-001, D-014

## D-047 Code may be restructured for clarity
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, workflow
- Keywords: refactor, rewrite, cleanup, algorithms, code quality
- Words: "you may also rewrite parts to make the codebase less of a mess and make the algorithms more straight forward."
- Summary: Parts of the code may be rewritten to be cleaner and the algorithms simpler, within D-042 (original animation logic unchanged).

## D-049 Demo buttons start the action at once
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: demo, info, buttons, actions, random, trigger, force
- Words: "The demo actions should act the exact same as if the fox got them, why does there need to be a check? They should just trigger the event as if it was triggered randomly"; "THe demo buttons should trigger immediately, but then play out as if it happened randomly, climb now demo should just say climb."
- Summary: A Demo/Info action button switches the fox into that action at once, the same way a random transition switches nodes; from there it plays out exactly like a randomly chosen action. No other handling. The climb button is labelled "Climb".
- Links: refines D-037, D-042

## D-050 Original edge rule; debug views not captured
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: edge detection, lines, noise, debug view, overlay, screen capture, revert
- Words: "the debug view should not read its own thing"; "revert line detection, I think it was just it detecting its own detection voerlay"
- Summary: Keep the original per-pixel edge rule (colour differs from the pixel above); the stricter line detector was reverted. The debug windows (Demo/Info lines, Settings debug view) are kept out of our own screen captures so they are never read back as edges; the foxes and other windows stay capturable. Vertical edges are always shown in the debug views.
- Links: refines D-042

## D-051 Vertical edges shorter than a jump are ignored
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: vertical edges, walls, climb, jump height, debug view, filter
- Words: "Discard all vertical edges smaller than  the foxes jump height, it detects them everywhere and I think tahts part of the climb issue"
- Summary: Vertical edges (used only by our climbing and the debug views, never by the original physics) count only where an unbroken vertical run is at least as tall as the fox's jump height; shorter ones are dropped everywhere they are found and shown.
- Links: refines D-035, D-050

## D-052 Every climb searches wide, not only the demo
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: climb, search, reach, view area, performance, demo, wider
- Words: "And the climb demo shouldnt be a wider search, all jumps should be a wieder search, did u do the performance assesment of expanding their view area I told u about?"
- Summary: Random climbs and the climb demo use the same wide search area (whole monitor width, 800 px up); its cost is measured on the real screen before and after changes. The demo keeps only its monitor-edge avoidance (D-036).
- Links: refines D-035, D-036

## D-053 Floors searched along the whole edge, during the climb too
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: climb, floors, edge, wall, search, plan, during climb
- Words: "No, there should be MUCH more floors. During the climb, it should search for floors around the edges, not jsut in the small box around itself."
- Summary: The climb planner treats every vertical edge as a whole wall and looks for floors along its full height, on both sides of it. While climbing, it searches again around the edge (fresh screenshot, up to the monitor top) and hops to the nearest floor at or above the feet.
- Links: refines D-035, D-052

## D-054 Random floor within jump range of an edge; jump on early
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: climb, planner, floors, random, jump range, red edges, foot box
- Words: "The climb planner should just run the red floordetection for anything within jump range of an edge and then pick from those randomly. And it should jump to the edge to climb as soon as its within jump range of it"; "Also, there should be a 1/5 chance it picks a red edge that is at the very top"
- Summary: Floor candidates are every spot within the fox's jump range of a climbable edge where the original ground test (red edges in the foot box) finds a floor; the plan picks one of them at random. With a 1 in 5 chance the pick is limited to the floor at the very top of each edge. While walking to the edge, the fox jumps onto it as soon as the edge is within jump range.
- Links: refines D-053, D-035

## D-055 Fox may stand on lines near the screen top
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: monitor top, off screen, clamp, falls through, top edge
- Words: "And the fox falls through some edges at the op, tis probably an off screen checkm, tahts a bit too strict"; "reduce the check appropriately, to be able to sit on lines this high witha bit of margin, but make it a setting"
- Summary: Outside of climbing, the fox's feet need only stay a margin below the monitor top (default 50 px, the user's line), so it can stand on lines near the top. Settings has a button for the original rule (whole fox on screen), one for the default, and a custom value. Climbing still stops at the top like the original.
- Links: refines D-005

## D-056 Sleep-forever after a pause stays as in the original
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: pause, sleep, bug, original, 1:1, wake
- Words: "Keep it 1:1" (answer to: "The original fox sleeps forever after a pause, and I copied that exactly (D-042). Fix it or keep it?")
- Summary: Do not fix the original's behaviour where the fox keeps sleeping after a pause; keep it exactly as the original does.
- Links: refines D-042

## D-058 Speech bubbles switched on and off in a grid
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: speech bubble, emote, popup, enable, disable, grid, selected, background
- Words: "there should be a simple ui for enabling and disabling individual speech bubbles, like selecting them in a grid where the selected ones have a lightly colored background"
- Summary: A simple panel shows all speech bubbles in a grid; clicking one switches it on or off, and switched-on ones have a lightly coloured background. Switched-off bubbles are never shown.

## D-059 Drop and sleep bubbles off by default
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: speech bubble, drop, sleep, default, disabled
- Words: "drop one and sleeping should be disabled by default"; "nvm, then enable frown back"
- Summary: The drop and sleep speech bubbles start switched off (the frown stays on); the user can switch them on in the bubble grid.
- Links: refines D-058

## D-060 Animation categories with their own bubbles
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: animation, category, state, idle, walk, petted, bubbles, always, required, editor
- Words: "Maybe a a better architecture is to have the animation categories be separate, have a few be required, and then just set which animation for what category"; "yh categories, and also each category can get assigned a list of bubbles, where theyre either always show, which shows one at random for the entire time, or not, in which case it works as it does now with those being allowed."; "Ensure the behavior we have now doesnt get affected by exapnding the options by setting appropriate defaults"
- Summary: A fixed list of animation categories (idle, walk, held, air, landing, climb required; sleep, idle long, jump, fly, petted optional); for each the user picks which animation plays. Each category has a list of bubbles: "always" shows one of them at random for the whole time in that category, otherwise they are the bubbles allowed for the usual random popups. Defaults keep today's behaviour. Replaces the per-animation state attribute.

## D-061 Missing pet animations checked side by side
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, assets
- Keywords: cat, mapping, stand-in, preview, compare, validate, missing animations
- Words: "As for the missing animations, I need to see them side by side to compare and validate"
- Summary: Before a new pet's stand-in animations are used, show them animated side by side with the fox's original ones so the owner can compare and approve each.
- Links: refines D-046

## D-062 Love meter slow and a bit random
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: love, need, petting, meter, decay, random, minutes, angry, frown
- Words: "make the love meter be way slower by default, requiring a pet maybe every 10 minutes. And a bit random, not constant down."
- Summary: By default the fox needs petting about every 10 minutes (the original: after 80 s); the meter drops at a randomly varying rate, not a constant one. The interval is a setting.
- Links: refines D-042

## D-063 A click pets the fox instead of dragging
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: click, pet, heart, drag, grab, landing, love
- Words: "Also clicking it puts it in drag and shows the landing animation, instead of the heart"
- Summary: A short click without moving the mouse pets the fox: it shows the heart and fills the love meter, without grabbing it or playing the landing animation. Holding or moving the mouse still drags it.
- Links: refines D-042

## D-064 Profiling with an external profiler only
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, workflow
- Keywords: profiler, samply, performance, cpu, timing, instrumentation, wpr
- Words: "just pick a best defaulot profiler to rust, and removfe everything fro the profiler from teh code, a profiler should just run on any code"
- Summary: Measure performance with a standard sampling profiler (samply, recording through Windows' built-in WPR) run on the unchanged program. No timing code, counters or profiling modes in the app. Scenarios are run through the normal app or the existing tests.

## D-065 Petting plays its own animation when awake
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: petting, click, landing, falling, heart, petted, category
- Words: "petting while not sleeping should probably show the falling animationa gain, id addition to teh heart, it was pretty good. THo it should be its own category."
- Summary: Clicking the fox while it is awake plays the Petted category's animation (default: the landing animation) with the heart; while asleep it only shows the heart.
- Links: refines D-063, requires D-060

## D-066 Love meter pauses while the PC is unused
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: love, need, idle, away, afk, pause, sadder, setting, toggle
- Words: "Also a default on toggle that getting sadder is paused when not using the pc"
- Summary: A setting, on by default: while nobody uses the PC (no keyboard or mouse input for a while), the love meter does not go down.
- Links: refines D-062

## D-067 Jiggling the mouse over the fox pets it
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: pet, jiggle, mouse, hover, wiggle, stroke, petting
- Words: "maybe adda  thing that detects likejiggling mouse over the fox also triggering a pet"
- Summary: Moving the mouse back and forth over the fox (without clicking) counts as petting it, like a click.
- Links: refines D-063, D-065

## D-068 Only free art for new pets
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, assets
- Keywords: cat, asset pack, free, paid, buy, licence, sprites
- Words: "Only free art"
- Summary: New pet art must be free (no paid packs); its licence must still allow shipping it in the app (D-046).
- Links: refines D-046

## D-069 Follow only when the line itself moves
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: follow, content, scroll, ledge, line, above, below, moving text
- Words: "The follow shouldnt unly follow if pixels change both above and below the line its standing on. In the pciture above it follows, when the text moves down, even tho its on a ledge above the text"
- Summary: Follow-content moves the fox only when the pixels change both above the line it stands on (the line included) and below it; text moving under a still ledge must not carry the fox along.

## D-070 The Zeenaz cat stays in
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, assets
- Keywords: cat, Zeenaz, size, bigger, keep, pet look, pixel size, scale
- Words: "The cat is bigger, but keep it in" / "The size of one pixel shoul dbe the same tho"
- Summary: Keep the Zeenaz cat as a pet look. One art pixel of the cat is drawn the same size as one pixel of the fox (no upscaling of its 16 px art), so the cat is smaller than the fox.
- Links: refines D-061, D-068

## D-071 Follow content off by default, option near the top
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, behaviour
- Keywords: follow, content, lag, lagging, scroll, default, off, settings, order
- Words: "Also try to fix the follow lagging behind, if u cant then we should probably turn it off by default. The option should be fairly high in the settings menu"
- Summary: Following screen content trails fast scrolling by a look; that could not be fixed (prediction and 60 looks a second did not help), so it is off by default (saved setting FollowContent), and its checkbox is the first option on the Settings page.
- Links: refines D-004, D-030

## D-072 Settings tabs grouped by animal
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: redesign, tabs, animals, bubbles, behaviour, sprites, animation, categories, settings window
- Words: "everything should probably be grouped by animal, with the speech bubbles being an extra category" / "The categories page might be dine staying tho" / "Looks okay"
- Summary: Build the tabs from ui-redesign.md: Animals (per animal and colour variant, one card per animation with preview, frames, speed, Edit pixels, PNG import/export, bubble spot) replaces Sprites and the picture parts of Animation; bubbles and categories in one tab called Bubbles (see D-074); Behaviour (states and transitions only) shared by all animals, marked advanced.
- Links: refines D-044, D-045, D-058, D-060

## D-073 Orange fox reference beside edited pictures
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: reference, orange fox, default, sprite editor, pixel art, example, compare
- Words: "any files viewed in the editor should have the corresponding default orange fox animation and pixel art so u can see what kinda stuff it should be"
- Summary: Wherever an animation or picture is viewed or edited, also show the matching default orange fox animation and its pixel art (the original, unedited) as a reference.
- Links: refines D-072

## D-074 One Bubbles tab instead of Categories
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui
- Keywords: bubbles, categories, tab, merge, rename, speech bubbles
- Words: "what is now the categories tab should just be called bubble sand the bubbles tab removed (if that makes sense and im right abt how it works)"
- Summary: The Categories tab becomes the Bubbles tab and the separate Bubbles tab goes. The merged tab keeps what only the old Bubbles tab had: each bubble's picture (click to edit) and its on/off switch, as a strip above the category table.
- Links: refines D-060, D-072

## D-075 Colour variants per animal
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui, assets
- Keywords: colour, color, tint, variant, blue fox, palette, recolour, looks
- Words: "Add more colour options" / "the tinting should be added to settings. I think it should work by taking all the colours from all sprites, choosing which to tint, and then selecting tint colours. Differnet tints should be stored per animal"
- Summary: Colour variants are made in the Settings window: show every colour used in all of an animal's sprites, let the user pick which ones to change and the colour each becomes. Each animal keeps its own list of variants (the blue fox is one of the fox's), and every variant is a look a pet can have.
- Links: refines D-072

## D-076 Create new animals
- Date: 2026-12-11
- Author: owner
- Scope: PetForDesktop Rust rewrite
- Status: active
- Topics: petfordesktop, ui, assets
- Keywords: new animal, create, new sheet, custom animal
- Words: "ther eshould be new animal create instaed of new sheet probably"
- Summary: The Animals tab offers creating a new animal (replacing "New sheet"): it starts as a copy of an existing animal's pictures, which are then edited; it uses the shared behaviour.
- Links: refines D-072

## D-077 Public repo: GIFs on top, decisions included
- Date: 2026-12-11
- Author: owner
- Scope: petfordesktop-rs public fork (github.com/Windows200000/PetForDesktop, branch rust)
- Status: active
- Topics: publishing
- Keywords: github, fork, readme, gifs, screenshots, decisions, personal data
- Words: "add some more gifs with animal behavior, and then those should be at top of readme and publoish directly. Also add all teh decisions to the repo, except the ones specific to my setup"
- Summary: The README opens with GIFs of the pets' behaviour. The repo carries the design decisions (DECISIONS.md minus entries about the owner's own machines and workflow). Screenshots and GIFs are drawn by the app (mock scenes), never real screen captures, and are checked for personal data.
