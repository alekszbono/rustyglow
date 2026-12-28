# Third-party parts

| Part | Where | Licence | Source |
|---|---|---|---|
| PawnIO 2.2.0 installer, unmodified, signed by its author | `vendor/pawnio/PawnIO_setup.exe`, inside `rustyglow-ram.exe` | GPL-2.0-or-later with its author's exception, `vendor/pawnio/GPL-2.0.txt` | [namazso/PawnIO](https://github.com/namazso/PawnIO), [namazso/PawnIO.Setup](https://github.com/namazso/PawnIO.Setup) |
| PawnIO SMBus modules 0.2.12 for AMD and Intel, unmodified | `vendor/pawnio/SmbusPIIX4.bin`, `vendor/pawnio/SmbusI801.bin`, inside `rustyglow-ram.exe` | LGPL-2.1-or-later, `vendor/pawnio/LGPL-2.1.txt` | [namazso/PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) |
| The glass behind the window | `rf-glass` crate | see the repository | [gelenmedya/rustyfiles](https://github.com/gelenmedya/rustyfiles) |
| Starting and following the glass | `crates/rustyglow/src/glass.rs` | MIT, `licenses/hypertask-MIT.txt` | [gelenmedya/hypertask](https://github.com/gelenmedya/hypertask) |

SHA-256 of the vendored files, checked in the release build:

```
1f519a22e47187f70a1379a48ca604981c4fcf694f4e65b734aaa74a9fba3032  PawnIO_setup.exe
91f9b4b1c39e3d399ce48477a89d8f6bd3e58a2241064a4daec3a1513dff56e5  SmbusPIIX4.bin
a0f7d066e7efda28c0e754c1f52dbd8dc280d388ba8575b514a80cb67490530c  SmbusI801.bin
```

The Rust crates are listed with their versions in `Cargo.lock`.

[OpenRGB](https://openrgb.org) (GPL-2.0-or-later) was read to learn how the controllers are addressed. The effect lists of
OpenRGB's effects plugin, [WLED](https://github.com/wled/WLED), [LedFx](https://github.com/LedFx/LedFx),
[ckb-next](https://github.com/ckb-next/ckb-next), [Artemis](https://github.com/Artemis-RGB/Artemis) and wave gave ideas for the
live effects. None of their code is used here.
