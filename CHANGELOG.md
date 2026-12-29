# Changelog

**English** · [Русский](CHANGELOG.ru.md)

The format is [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versions follow [SemVer](https://semver.org/). Versions before 1.0.0 are described only [in Russian](CHANGELOG.ru.md).

## [Unreleased]

## [1.1.0] - 2026-12-29

### Added
- **A pair of layouts.** With three or more layouts in Windows you choose the two to switch between. The third one takes no part in automatic fixes, Pause or double Shift, and if Windows turns it on, OpenSwitch goes back to the pair. After the update the settings window asks for the pair once; "All layouts" keeps the old behaviour.
- **Thank the author:** a link to [Ko-fi](https://ko-fi.com/dezfix) in the settings window.

### Changed
- The settings window has icons ([Lucide](https://lucide.dev)), a card for every option, examples of fixes and short hints. The full hint is shown when the mouse is over it.

### Fixed
- The text of the settings window is no longer too small in the light theme.
- A word learned for a layout that is not used now is not moved to another layout where it makes no sense.

## [1.0.2] - 2026-12-22

### Fixed
- The installer closes the settings window too, not only the tray program. Before, an update with the settings open stopped with the error "DeleteFile: code 5, Access is denied".
- Pause after a typo fix brings the word back exactly as typed, and that word becomes the exception. Before, a typo in the same layout could not be undone, and undoing `ghdbtn` → `привет` added the correct `ghbdtn` to the exceptions.
- Pause after an automatic capital letter changes the layout of the word again (before, it did nothing).
- A single letter right after a digit is not fixed (`3d` → `3в`, `7z` → `7я`), and neither are letters added to the previous word after going back to it with Backspace.
- No capital letter after a paste (Ctrl+V) or in the middle of a word after AltGr (`ґ`).
- Words from "Never fix" get no capital letter and do not change because of CapsLock.
- The Text module, when turned off, no longer removes the space before marks.
- CapsLock: its state stays right if the key is held or pressed in a program with the "Off completely" rule; CapsLock can be used as a hotkey.
- After a change in the "Always fix" list, the settings window no longer saves the settings nonstop or overwrites what the tray program changed in the meantime.
- Resetting the settings does not turn off "Run as administrator" behind the back of the Task Scheduler task and does not show the first-run window again.
- A learned word or a new exception no longer breaks the word you are typing at that moment.
- A `settings.ini` that could not be read is not replaced with the defaults; a new exception does not stick to the last line of `exceptions.txt` when it has no line break.
- A password field in a new window is recognized even when the key press arrives before the window change event.

## [1.0.1] - 2026-12-19

### Fixed
- **Russian words no longer turn into Ukrainian ones** (`мы` → `мі`). The language of a layout is now found by its letters, not by the language it was added to in Windows: a Russian keyboard inside the Ukrainian language used to count as Ukrainian.
- No real word is fixed between the Russian and Ukrainian layouts, not even a rare one (`сыр`, `крым`): it is checked against the full word form dictionary.
- Rare but real words (`лук`, `шеф`, `ищи`) no longer turn into English abbreviations (`ker`, `ita`, `bob`).
- A word typed in the English layout that exists in both Russian and Ukrainian (`ns`: "ты" and "ті") goes to the layout you used last. Pause offers it first too.
- Pause on a real word no longer teaches the program to change it between RU and UA; rules already learned, such as `мы UA`, have no effect.
- Spelling does not take a Russian word typed in the Ukrainian layout for a typo, or the other way round.

## [1.0.0] - 2026-11-30

The first stable version. Settings from 0.9.x work without changes; the `settings.ini` format is frozen from this version on.

### Changed
- **Spelling knows every form of a word.** Full dictionaries are built in: 1.4 million Russian forms (Hunspell ru_RU), 3.5 million Ukrainian (dict_uk) and 125 thousand English (SCOWL, American and British spelling). They are stored as compressed automata (`fst`, 3.9 MB for three languages) and read straight from the program file, without unpacking into memory. A correct word from the dictionary is never fixed any more (`настрою`, `подключениями`), and a fix is always a correct word (before, mistakes common on the internet, such as `recieve` and `вообщем`, counted as words).
- Common words that are not in the dictionary (names, brands, slang: `Обама`, `spotify`) are left alone.
- The first letter is fixed only by swapping or in a pair such as з/с (`зделать` → `сделать`): names often differ from an ordinary word in the first letter (`arvin` is not `marvin`).
- The `settings.ini` format is frozen: the file has a new key, `format = 1`. Every later version will read a 1.0 file (new options are added, old ones are not renamed without migration). A file written by a newer version is read with a warning.
- The program is bigger: about 13 MB instead of about 9 MB, because of the word form dictionaries.

### Added
- **Learn my words** in Spelling (off by default): words you often type and leave as they are (names, terms, slang) are no longer fixed, and among several fixes your frequent word wins. Only fingerprints of words (a hash with a key of the installation) and counters are stored, in `words.dat` encrypted with DPAPI. They are not included in the settings export, nothing is learned in password fields, and there is a "Forget my words" button.
- A table of common mistakes, `data/misspellings.txt` (about 440 entries, EN/RU/UK): short words (`teh`), two-letter mistakes (`будующий`), words written together (`вообщем` → `в общем`, `alot` → `a lot`).
- Spelling mistakes, not only typos: pairs з/с, д/т, б/п, ъ/ь, э/е, ю/у, vowels in English, c/s, s/z; a doubled letter (`коментарий`, `sucess`); an extra `e`/`ь`; a missing apostrophe in Ukrainian (`компютер` → `комп'ютер`).
- Measurements: `examples/eval_real.rs` (real mistakes, names and slang, a separate sample that is not in the table) and `examples/eval_rare.rs` (rare words not in the dictionary); CI checks their limits. On the held-out sample of real mistakes, EN 12/25 are fixed (6 before), RU 16/23 (8 before), UK 4/6 (1 before), with no wrong fixes.
- Dictionary licenses: `LEXICON-LICENSES.txt` in the archive and next to the program after installation.
- README: how OpenSwitch differs from Punto Switcher and Caramba Switcher.
