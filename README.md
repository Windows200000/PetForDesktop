# PetForDesktop (Rust rewrite)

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
