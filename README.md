# PetForDesktop (Rust rewrite)

<p align="center">
  <img src="screenshots/cat_climb.gif" width="640" alt="A ginger cat climbs a terminal window on a desktop with a sunset wallpaper">
</p>

| Climbing, then sitting on text | Picked up and thrown | Petting | Sleeping |
|---|---|---|---|
| <img src="screenshots/climb.gif" width="240" alt="The fox climbs the side of a browser window and sits down on a line of text in it"> | <img src="screenshots/throw.gif" width="240" alt="The blue fox is picked up with the mouse and thrown onto a window"> | <img src="screenshots/pet.gif" width="200" alt="A click pets the fox and a heart appears"> | <img src="screenshots/sleep.gif" width="200" alt="A black cat curls up and sleeps"> |

<p align="center">
  <img src="screenshots/looks.gif" alt="Six looks walking: fox in orange, blue and arctic; cat in grey, ginger and black">
</p>

The scenes above are drawn by the app's own simulation on a mock desktop with a drawn wallpaper (`cargo test --release record_ -- --ignored`, with `PFD_REC` set to an output folder).

A Rust rewrite of [PetForDesktop](https://github.com/Renardjojo/PetForDesktop) by Six Jonathan (Renardjojo): a small pet that lives on your desktop. It walks along windows and the taskbar, sleeps, can be picked up and thrown, and climbs the edges of windows and screens. It uses very little CPU while idle.

Windows only. It is a single exe with the original sprites built in.

## What is new compared to the original

- **Climbing:** the pet climbs any vertical edge, plans a route to a higher floor, and jumps onto it.
- **Up to three pets:** each with its own look (animal and colour). Looks are remembered across restarts.
- **Animals:** the fox and a cat. You can create new animals as a copy of an existing one and draw over them.
- **Colours:** each animal has colour variants. Pick which of its colours to change and what they become.
- **Pixel editor:** edit every picture, with the original orange fox shown beside it as a guide.
- **Speech bubbles:** choose which bubbles show, and in which situations (idle, walking, held...).
- **Behaviour editor:** edit the states and what leads from one to the next.
- **Petting:** click to pet the pet, and it slowly wants attention again.
- **Following content:** optionally, the pet moves with the window content it stands on, such as scrolling text (off by default).
- **Installer:** built into the exe, with a Start menu entry, an uninstaller and start-with-Windows.

## Build

Needs the Rust toolchain on Windows.

```
cargo build --release
```

The exe is `target/release/petfordesktop.exe`. On first start it offers to install itself for the current user. Run the tests with `cargo test --release`.

## Settings

Right-click a pet, or use the tray icon, for the menu. Your settings and edited pictures are kept in `%APPDATA%\PetForDesktopRs`.

## Credits and licence

See [CREDITS.md](CREDITS.md). The original project, its sprites and its design are by Six Jonathan, under the MIT licence ([LICENSE](LICENSE)). The cat is by Zeenaz (CC0).

## Screenshots

| | |
|---|---|
| ![Right-click menu](screenshots/menu.png) | ![Settings](screenshots/settings.png) |
| ![Pets: up to three, each with its own look](screenshots/pets.png) | ![Animals and their pictures](screenshots/animals.png) |
| ![Colour variants](screenshots/colours.png) | ![Pixel editor with the original fox as a guide](screenshots/pixel-editor.png) |
| ![Speech bubbles and where they show](screenshots/bubbles.png) | ![Behaviour editor](screenshots/behaviour.png) |

## Design decisions

[DECISIONS.md](DECISIONS.md) lists the decisions behind this rewrite: what was asked for, in the owner's own words, and what was decided along the way.
