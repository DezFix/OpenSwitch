<div align="center">

<img src="assets/openswitch.svg" width="120" alt="OpenSwitch logo">

# OpenSwitch

**Automatic keyboard layout switcher for Windows**

[![Release](https://img.shields.io/github/v/release/DezFix/OpenSwitch?label=release&color=blue)](https://github.com/DezFix/OpenSwitch/releases/latest)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows-blue)

**English** · [Русский](README.ru.md)

[Download](https://github.com/DezFix/OpenSwitch/releases/latest) · [Website](https://dezfix.github.io/openswitch/) · [What's new](CHANGELOG.md) · [Report a bug](https://github.com/DezFix/OpenSwitch/issues)

</div>

You meant to type `привет`, but the English layout was on and you got `ghbdtn`. Press Space: OpenSwitch fixes the word and switches the layout, so the next word is already right. It is an open-source alternative to Punto Switcher that works offline and sends nothing.

## Features

- **Fixes the word and switches the layout.** Works with English, Russian, Ukrainian and Belarusian, including between Russian and Ukrainian.
- **Easy to undo.** Backspace right after a fix brings the word back. After the second undo of the same word, the program leaves it alone.
- **Tidies up text.** A capital letter at the start of a sentence, an extra space before a comma, an accidental CapsLock.
- **Fixes typos.** `коментарий` → `комментарий`, `recieve` → `receive`. Off by default.
- **Learns from your fixes.** Words you fixed by hand are fixed automatically from then on.
- **Stays out of the way.** Skips links, e-mail addresses, file names and code. Each program can have its own rule.
- **Collects no data.** No telemetry and no ads. The program goes online only to look for a new version, and only if you turn that on.

## Install

Download one of the files from [Releases](https://github.com/DezFix/OpenSwitch/releases/latest):

| File | Who it is for |
|---|---|
| `OpenSwitch-<version>-setup.exe` | Most people. Installs without administrator rights |
| `OpenSwitch-v<version>-windows-x64.zip` | Those who want no installation: `openswitch.exe` inside, about 13 MB |

Releases are built by GitHub Actions straight from this repository. Checksums are next to the files, in `SHA256SUMS.txt`. The program is not signed yet, so Windows may show a warning: press **More info** → **Run anyway**.

## Quick start

1. Start OpenSwitch. In the first window, choose the modules you need and try them right there.
2. Type `ghbdtn` in any program and press Space. You get `привет`.
3. To change the settings, right-click the tray icon and choose **Settings…**

| Keys | Action |
|---|---|
| **Pause** or **Shift** twice | Fix the last word, again: put it back |
| **Shift+Pause** | Fix the selected text |
| **Alt+Pause** | Turn automatic fixes on or off |

## Limitations

- **Programs run as administrator.** Windows does not allow fixing text in them. Turn on **General** → **Run as administrator**.
- **Terminals and KeePass.** Automatic fixes are off there by default, hotkeys work.
- **Password fields.** OpenSwitch leaves them alone if the program tells Windows that the field is protected. For other cases there is **Alt+Pause**.
- **Similar words.** If both spellings are real words, like `компания` and `кампания`, the mistake is not fixed.

## Documentation

| Document | What it covers |
|---|---|
| [Settings](docs/SETTINGS.md) | Every section, rules for programs, where the files are |
| [How it works](docs/ARCHITECTURE.md) | Layout detection, accuracy, code structure |
| [Development](docs/DEVELOPMENT.md) | Tests, dictionaries, quality checks |
| [Releasing](docs/RELEASING.md) | How a new version is published |

## Build

You need [Rust](https://rustup.rs).

```powershell
git clone https://github.com/DezFix/OpenSwitch.git
cd OpenSwitch
cargo build --release
```

The result is `target\release\openswitch.exe`.

## Support

OpenSwitch is free and has no ads. If you find it useful, you can support it on [Ko-fi](https://ko-fi.com/dezfix).

## License

[GPL-3.0 or later](LICENSE). Frequency dictionaries: [wordfreq](https://github.com/rspeer/wordfreq) (CC BY-SA 4.0). Licenses of the spelling dictionaries: [LEXICON-LICENSES.txt](data/LEXICON-LICENSES.txt). Icons: [Lucide](https://lucide.dev) ([ISC](assets/icons/LUCIDE-LICENSE.txt)).
