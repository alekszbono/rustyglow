# rustyglow

A small RGB controller for Windows, written in Rust. It finds the lighting controller on your motherboard, sets the colours and
saves them in the hardware. Use it instead of Mystic Light, Armoury Crate, RGB Fusion or Polychrome if all you want from them is
the lights.

![The rustyglow window](assets/screenshot.png)

When you close the window, nothing keeps running unless you ask for it: there is no service, tray icon or updater. rustyglow
runs on its own or as a [rustyfiles](https://github.com/gelenmedya/rustyfiles) add-on, where it takes over the file manager's
glass, colours, font and language. You can change all of these in Settings. The window is in English, Hungarian and Turkish.

## Install

Download the zip from [Releases](https://github.com/alekszbono/rustyglow/releases), unpack it anywhere and start
`rustyglow.exe`. Keep `rustyglow-ram.exe` beside it.

**On the first start rustyglow offers to install the PawnIO kernel driver.** Lights on memory modules cannot be reached without
a kernel driver. [PawnIO](https://pawnio.eu) is open source, signed, and only runs modules signed by its author. Windows asks
for permission before anything is installed. You can skip it: the motherboard's lights need no driver and no administrator
rights.

## Custom Panel and live effects

Turn on **Show the Custom Panel** in Settings. It appears in the left column, above the lights or below them, as a list or as
tiles, under a name you choose.

- The library has 36 presets. Search for one and tick it, and it is on the panel. Nothing is ticked at first.
- **+** saves what is set now as a preset, including headers that look different from the rest. One click brings it back. Double-click
  its name to rename it, or change its effect, colours and speed on its page.
- **Lights in the case** sets the order of the headers, so an effect that runs from one to the next goes round the case the
  right way.

Presets marked as running in the hardware stay after you close rustyglow. The others are live effects that rustyglow draws
itself, about 30 times a second: 6 follow the music, 8 move along the lights and 8 are calm ones such as northern lights or a
candle. When you close the window, the saved colours come back. **Keep playing after the window is closed** in Settings leaves
a copy of rustyglow running without a window instead.

For the music effects rustyglow measures what your speakers play. It never uses the microphone, and it stores no sound.

| Controller | Live effects |
|---|---|
| MSI, recent boards | Every LED on its own. The lights built into the board keep their saved colours |
| ASUS Aura | Every LED on its own, experimental |
| MSI older boards, Gigabyte | One colour per header, about 10 times a second, experimental |
| Memory | It runs its own closest effect in the same colours, and does not follow the music |
| ASRock, Windows Dynamic Lighting | None. They keep their saved colours |

## Supported hardware

| Hardware | USB id | Status |
|---|---|---|
| MSI Mystic Light, recent boards (761-byte controller) | `0DB0:0076`, `1462:*` | Tested on a MAG B850 TOMAHAWK MAX WIFI |
| MSI Mystic Light, older boards (about B450/Z390 to B650/Z790) | `1462:<board>`, `0DB0:0076` | Experimental, listed boards only |
| ASUS Aura | `0B05:18F3`, `1939`, `19AF`, `1AA6`, `1BED` | Experimental |
| Gigabyte RGB Fusion 2 | `048D:8297`, `8950`, `5702`, `5711`, `0414:A100` | Experimental |
| ASRock Polychrome | `26CE:01A2`, `01A6` | Experimental |
| DDR4/DDR5 memory with an ENE controller, AMD or Intel chipset | through PawnIO | Experimental |
| Windows Dynamic Lighting devices | Windows' own settings | Experimental |

Experimental means that the code follows the known protocol and has unit tests, but nobody has tried it on that hardware yet.
If you have such a board, please [open an issue](https://github.com/alekszbono/rustyglow/issues) and say whether it works.
**Copy details** in the window copies the board's name and the USB ids of its controllers. It leaves out serial numbers.

rustyglow cannot light everything. These do not work:

- boards whose lights are only on the SMBus, which is common before about 2019
- boards from other makers, and laptops
- memory without an ENE controller, such as Corsair and Kingston modules
- graphics cards, coolers and other devices with their own controller, unless Windows Dynamic Lighting supports them

## How it finds your board

rustyglow asks every USB HID device for its ids. It uses a controller only if the ids, the HID usage and the first answer all
match a protocol it knows. If they don't, it writes nothing and tells you so. A computer can have more than one controller, and
they all appear in the list.

ASUS and Gigabyte controllers cannot report their current look. Until you change a light, rustyglow leaves it alone, and Undo
cannot bring back a look it never saw. ASRock boards and older Gigabyte firmware may forget their colours without power. Turn on
**Restore at sign-in** for those.

## Matching colours

LEDs of different makes show the same colour in different tones. On the Memory page, **Match memory to the other lights** puts
the same red, green, blue and white on everything. Move the sliders until your memory looks like the rest, and rustyglow mixes
every other colour from that. The controllers' own rainbow colours cannot be matched.

## Memory and safety

A wrong write on the memory bus can damage a module, so the program that does it is kept separate and small
(`rustyglow-ram.exe`):

- It writes only to addresses `0x70` to `0x77`, only to a fixed list of light registers, and only after the controller there
  has given a firmware name that rustyglow knows. An unknown name means no write.
- It holds the system-wide SMBus lock for the whole job and does nothing while Mystic Light, ASUS Aura, RGB Fusion or OpenRGB is running.
- It reads every colour back. Only when all modules match does it tell them to save.
- The window cannot send it addresses or registers, only an effect, colours, brightness and speed.

rustyglow installs PawnIO 2.2.0 from the unmodified installer inside `rustyglow-ram.exe`. FACEIT refused versions before 2.1.
[PawnIO's author says that is fixed](https://github.com/namazso/PawnIO.Setup/issues/1), and users report that 2.2.0 works. FACEIT
decides this and can change it. If an anti-cheat complains, use **Remove the driver** on the Memory page. The saved colours stay.

## What it changes on your computer

- `%APPDATA%\rustyglow`: its settings.
- Only if you install the driver: PawnIO, `C:\Program Files\rustyglow`, and a scheduled task `rustyglow-ram` with no
  trigger. It runs for a moment when the memory's look changes.
- Only if you turn on **Restore at sign-in**: an entry under `HKCU\...\CurrentVersion\Run`. It sets the lights once and exits.
  If you also chose to keep live effects playing, it goes on playing the last one.

`rustyglow.exe --uninstall` removes the task, the helper, the sign-in entry, its settings and, if rustyglow installed it,
PawnIO. rustyfiles runs this when you remove the add-on. The program never uses the network.

## Build

```
cargo build --release
```

You need Rust 1.90 or newer and the MSVC build tools. `package.ps1` makes the zip that rustyfiles installs.

## Licence

MIT. See [THIRD-PARTY.md](THIRD-PARTY.md) for PawnIO and the other parts.
