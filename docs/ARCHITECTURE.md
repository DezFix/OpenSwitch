# How it works

**English** · [Русский](ARCHITECTURE.ru.md)

## From key press to fix

1. A global keyboard hook (`WH_KEYBOARD_LL`) remembers the **physical keys** of the current word, not its characters. So the word can be drawn again in any layout.
2. On Space or Enter the word is drawn in every installed layout OpenSwitch knows, and each version is compared with the current one (`src/detect.rs`).
3. If the layout was wrong, the program erases the word with Backspace, types the right version as Unicode input (`SendInput`) and switches the layout of the window.
4. After 0.3 s the program checks that the layout really changed. If the window ignored the request, OpenSwitch presses the system shortcut (Alt+Shift, Ctrl+Shift or Win+Space, taken from the Windows settings) and remembers to do so right away in this program.

Input that comes from other programs, such as password managers and remote desktops, is ignored.

## How the layout is detected

- **Frequency dictionaries:** 60,000 words each for English, Russian and Ukrainian, from the `wordfreq` project.
- **Trigram model:** for words that are not in the dictionary.
- **Separate rules** for short and one-letter words, abbreviations (`USA`, `ФСБ`) and marks that never appear inside an English word (`j;bl'v` → `ожидэм`).

There is no AI: only dictionaries, rules and statistics.

## Accuracy

Measured on 30,000 words with real-life frequency:

| Measure | Result |
|---|---|
| Correct words fixed by mistake | about 0.06–0.19% |
| Words in the wrong layout that were found | about 96% |

Most misses are pairs that are real words in both languages, such as `here` and `руку`.

The full dictionaries of the **Spelling** module hold 1.4 million Russian, 3.5 million Ukrainian and 125 thousand English word forms, with both American and British spelling.

## Code structure

```text
src/layout.rs     key-to-character tables, built in and read from Windows
src/detect.rs     Layout module: wrong layout detector
src/text.rs       Text module: capitals, end of sentence, CapsLock
src/spelling.rs   Spelling module: typo fixes
src/lexicon.rs    full word form dictionaries (data/*.fst)
src/personal.rs   Learn my words
src/engine.rs     typing logic: word buffer, modules, hotkeys (no Windows code)
src/config.rs     settings.ini and hotkey parsing
src/icons.rs      settings window icons, drawn from the SVG files in assets/icons
src/i18n.rs       interface translations: English, Russian, Ukrainian
src/win/          tray application
  mod.rs          window, message loop, startup
  hooks.rs        keyboard and mouse hooks, focus, engine actions
  input.rs        input through SendInput
  switching.rs    layout switching with a check
  selection.rs    fixing selected text through the clipboard
  tray.rs         tray icon and menu
  sound.rs        sound when a word is fixed
  update.rs       daily check for a new version
src/sys.rs        settings files, startup, layouts, list of programs
src/history.rs    recent fixes in shared memory
src/password.rs   is a password field in focus
src/admin.rs      administrator rights through the Task Scheduler
src/ui.rs         settings window (egui)
src/setup.rs      first-run window (egui)
src/clipboard.rs  saving and restoring every clipboard format
src/logging.rs    log and panic handling
src/update.rs     comparing versions
src/updates.rs    version request to GitHub
assets/           icon and manifest
build.rs          puts the icon, version and manifest into the exe
data/             dictionaries and trigram tables
```
