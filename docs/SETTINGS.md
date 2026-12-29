# Settings

**English** · [Русский](SETTINGS.ru.md)

Right-click the tray icon and choose **Settings…**, or run `openswitch.exe --settings`. There is no Save button: changes apply right away. The search box above the menu keeps only the matching options.

## Modules

The modules are independent: turn on only what you need.

| Module | What it does | By default |
|---|---|---|
| **Layout** | Fixes words typed in the wrong layout and switches it. Hotkeys, double Shift and learning from your fixes belong here too | on |
| **Text** | Capital letter at the start of a sentence, `i` → `I`, the space before `,` `.` `!` `?`, accidental CapsLock | on |
| **Spelling** | Fixes typos and common mistakes with built-in dictionaries, only when at least 85% sure | off |

### Layout

- **How boldly to fix:** cautious makes fewer mistakes, bold fixes more words. The exact number is in **Fine tuning**.
- **Switch between:** shown when Windows has three or more layouts.
  - **Two layouts:** automatic fixes, **Pause** and double Shift use only the pair you choose. If a window ends up in another layout, OpenSwitch goes back to the pair: from Ukrainian to Russian with the pair English and Russian.
  - **All layouts:** all of them take part. Words are never moved automatically to a layout you turned off, but **Pause** still can.
- After you switch the layout yourself, the first word is fixed only when it is clearly wrong. This way an English word in the middle of Russian text stays as it is.

### Text

- A capital letter is added after `.` `!` `?` and Enter: `привет. как` → `привет. Как`. Abbreviations such as "т. е.", "ул." and "e.g." do not end a sentence. `iPhone`, links and code are left alone.
- The space before a mark is removed: `привет , как` → `привет, как`. Smileys such as ` :)` stay.
- Accidental CapsLock: `пРИВЕТ` → `Привет`, and CapsLock turns off.

### Spelling

- Examples: `првиет` → `привет`, `компютер` → `комп'ютер`, `вообщем` → `в общем`.
- Words from the full dictionaries and common names, brands and slang (`Обама`, `spotify`) are left alone.
- Only clear cases with a single edit are fixed. The first letter changes only by swapping letters or in a pair such as з/с.
- If **Layout** is on too, a typo in a word typed in the wrong layout is fixed as well: `ghdbtn` → `привет`. This works only between Latin and Cyrillic layouts and not for the first word after you switch by hand.

**Learn my words** is off by default. When it is on, a word you typed and left as it is 3 times is no longer fixed. The words themselves are not stored: `words.dat` holds only their fingerprints and counters, encrypted by Windows for your account. Nothing is learned in password fields or in programs with the **Only by hotkey** rule. **Forget my words** erases everything.

## Undoing a fix

| Action | What happens |
|---|---|
| **Backspace** right after a fix | The word comes back. The second time for the same word, until OpenSwitch is restarted, it becomes an exception |
| **Pause** after a fix | The word comes back and becomes an exception at once |

Exceptions are listed in **Words** → **Never fix**. Words you fixed by hand get into **Always fix**.

## General

Window theme, interface language (English, Russian, Ukrainian or as in Windows), start with Windows, run as administrator, undo with Backspace, sound when a word is fixed, and a field to try it out.

**Run as administrator** creates an "OpenSwitch" task in the Task Scheduler. Windows asks for permission once. If you moved `openswitch.exe`, turn the option off and on again.

## Hotkeys

Click a button and press the combination you want. Double Shift is turned on and off here too.

## Programs

Each program can have a rule. You can pick a program from the open windows.

| Rule | What it means |
|---|---|
| **Only by hotkey** | No automatic fixes, hotkeys work |
| **Start with English** | The English layout each time you switch to the program |
| **Remember the layout** | The layout you had when you left the program |
| **Off completely** | OpenSwitch does nothing, handy for games |

By default **Only by hotkey** is set for cmd, PowerShell, Windows Terminal, PuTTY, mintty, KeePass and KeePassXC. If you write code, add your editor, for example `code.exe`.

**Do nothing in password fields** is here as well. It works in ordinary Windows fields, browsers, WPF and UWP. Chrome and Edge turn on their accessibility support when asked about a field; if that gets in the way, turn the option off.

## Words

Recent fixes with a **Never fix** button, the words that are never fixed and the words that are always fixed. Recent fixes are kept only in memory.

## About

The first-run guide, the check for new versions, the log, moving the settings to another computer in one file, and resetting the settings.

**Check for new versions** is off by default. When it is on, OpenSwitch asks GitHub for the latest version number once a day. It downloads nothing by itself.

## Files

| File | What is inside |
|---|---|
| `%APPDATA%\OpenSwitch\settings.ini` | Settings |
| `%APPDATA%\OpenSwitch\exceptions.txt` | Words that are never fixed |
| `%APPDATA%\OpenSwitch\always.txt` | Words that are always fixed |
| `%APPDATA%\OpenSwitch\words.dat` | Fingerprints of your words, not included in the export |
| `%LOCALAPPDATA%\OpenSwitch\logs\openswitch.log` | Log. Attach it to a bug report; the text you type is not written there |

You can edit the text files by hand: the program notices the changes. The `settings.ini` format has been frozen since version 1.0, and every later version reads a 1.0 file.

Uninstalling closes OpenSwitch and removes it from startup, including the administrator task. The files in `%APPDATA%\OpenSwitch` stay.

## Layouts

- English, Russian, Ukrainian and Belarusian work, all at once or a pair you choose. Other layouts do not take part in switching.
- The language of a layout is found by its letters. A Russian keyboard added to the Ukrainian language in Windows counts as Russian. Modified layouts work too.
- Between Russian and Ukrainian, `привыт` → `привіт` and `місль` → `мысль` are fixed. Real words of either language are left alone.
- A word typed in the English layout that exists in both languages goes to the layout you used last.
- Without a Russian layout, Russian words typed in the Ukrainian one are left alone.
- To type in a layout outside the pair for a while, turn automatic fixes off with a click on the tray icon. In password fields and in programs with the **Off completely** rule the layout is left alone.
- Belarusian uses the Russian dictionary for now.
