# executer-kde

A "Run" box for KDE Plasma, like Meta+R on Windows. [Version française](README.fr.md)

<p align="center"><img src="docs/chemin.png" width="500" alt="The bar with a file path"><br><img src="docs/suite.png" width="500" alt="The bar completing a command in grey"><br><img src="docs/introuvable.png" width="500" alt="Red frame when the path does not exist"></p>

Press Meta+R, paste, press Enter.

- A folder opens in Dolphin, a file in its application, a link in the browser.
- A command runs in the background. Ctrl+Enter runs it in Konsole, Shift+Enter with sudo.
- A path or link already in the clipboard is filled in and selected.
- → accepts the grey completion, ↑ and ↓ go through the history.
- Not found: the frame turns red and shakes.
- It cleans what you paste: quotes, a bullet, a final dot, `! ` in front of a command.

It is written in Rust and draws itself on a Wayland layer-shell surface. Nothing stays in the background: opening it costs 15 to 25 ms of CPU and 6 MB on my laptop.

## Install

**Download:** [latest release](https://github.com/glime32/executer-kde/releases/latest), built for Linux x86-64.

```sh
git clone https://github.com/glime32/executer-kde
cd executer-kde
sh tools/installer.sh
```

You need Rust, Plasma 6 on Wayland and Konsole. Spectacle uses Meta+R to record a region: the script takes that key and leaves it Meta+Shift+R. `sh tools/installer.sh --retirer` puts everything back.

## Sums

`executer --calculs oui` turns them on; they are off at first. Type `2^16`, `150 + 20%`, `3h25 en min` or `12 km/h en m/s`: the result appears after it and Enter copies it. A file or a program with the same name comes first.

## Your own words

`~/.config/executer/mots` holds shortcuts, one per line: `notes = kate ~/Documents/notes.txt`. A command that starts with `!` opens in Konsole.

`executer --quoi LINE` prints what it would do with a line, without running anything. `cargo test` runs the 31 tests. The frame takes the selection colour of your KDE theme. The interface is in French.
