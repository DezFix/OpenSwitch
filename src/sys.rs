// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows helpers shared by the tray app and the settings window:
//! files in %APPDATA%, autostart, process names, layout switching.

use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use openswitch::config::{parse_always, parse_exceptions, Settings, DEFAULT_FILE};
use openswitch::i18n;
use openswitch::layout::{ukrainian_map, KeyMap, Lang, Language, Layout, Layouts};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const APP_NAME: &str = "OpenSwitch";
pub const OLD_APP_NAME: &str = "OpenPunto";
pub const WINDOW_CLASS: &str = "OpenSwitchWindow";
/// Message the settings window posts to the tray app after saving.
pub const WM_RELOAD: u32 = WM_APP + 3;
/// Message the settings window posts while it records a hotkey: wparam 1 = let all keys
/// through for a few seconds (the window keeps re-sending it), 0 = back to normal.
pub const WM_SUSPEND: u32 = WM_APP + 7;
/// Message asking the tray app to quit (to restart it with other rights).
pub const WM_QUIT_APP: u32 = WM_APP + 9;
/// Message asking the tray app to forget the recent fixes.
pub const WM_HISTORY_CLEAR: u32 = WM_APP + 11;
/// Message asking the tray app to forget the learned own words ("learn my words").
pub const WM_WORDS_CLEAR: u32 = WM_APP + 14;
/// Marker in dwExtraInfo of every event we inject.
pub const OUR_MARK: usize = 0x0F_E7_C0_DE;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---------------------------------------------------------------- files

fn appdata() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}
pub fn data_dir() -> PathBuf {
    appdata().join(APP_NAME)
}
pub fn settings_path() -> PathBuf {
    data_dir().join("settings.ini")
}
pub fn exceptions_path() -> PathBuf {
    data_dir().join("exceptions.txt")
}
pub fn always_path() -> PathBuf {
    data_dir().join("always.txt")
}
/// The user's own words (spelling module), encrypted for the Windows account.
pub fn words_path() -> PathBuf {
    data_dir().join("words.dat")
}

// ---------------------------------------------------------------- own words (DPAPI)

/// Extra secret mixed into the encryption, so other programs that use DPAPI for the same
/// account do not open the file by accident.
const WORDS_ENTROPY: &[u8] = b"OpenSwitch own words v1";

fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::*;
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let entropy = CRYPT_INTEGER_BLOB { cbData: WORDS_ENTROPY.len() as u32, pbData: WORDS_ENTROPY.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    let ok = unsafe {
        if protect {
            CryptProtectData(&input, null(), &entropy, null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, null_mut(), &entropy, null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        }
    };
    if ok == 0 || out.pbData.is_null() {
        return None;
    }
    let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(out.pbData as _) };
    Some(v)
}

/// The own words saved before (empty, with a new key, if there are none or the file cannot
/// be read — e.g. copied from another account).
pub fn load_personal() -> openswitch::personal::Personal {
    let read = std::fs::read(words_path()).ok().and_then(|b| dpapi(&b, false));
    read.and_then(|b| openswitch::personal::Personal::from_bytes(&b)).unwrap_or_default()
}

/// Save the own words (bytes of `Personal::to_bytes`), encrypted for this Windows account.
pub fn save_personal(bytes: &[u8]) {
    ensure_data_dir();
    let Some(enc) = dpapi(bytes, true) else {
        log::error!("could not encrypt words.dat");
        return;
    };
    let tmp = words_path().with_extension("tmp");
    if let Err(e) = std::fs::write(&tmp, enc).and_then(|_| std::fs::rename(&tmp, words_path())) {
        log::error!("could not write words.dat: {e}");
    }
}

pub fn delete_personal() {
    let _ = std::fs::remove_file(words_path());
}

/// Ask the tray app to forget the own words.
pub fn clear_words() {
    let h = tray_window();
    if !h.is_null() {
        unsafe { PostMessageW(h, WM_WORDS_CLEAR, 0, 0) };
    } else {
        delete_personal();
    }
}

const ALWAYS_HEADER: &str = "# Слова, которые OpenSwitch всегда исправляет (выучены из ваших ручных исправлений).\r\n\
# По одному на строку, в той раскладке, в которой вы их набираете.\r\n";

const EXCEPTIONS_HEADER: &str = "# Слова, которые OpenSwitch никогда не будет исправлять автоматически.\r\n\
# По одному на строку, в той раскладке, в которой вы их набираете.\r\n\
# Слово добавляется сюда само, если вы отменили автоисправление клавишей Pause.\r\n";

/// Create the data folder; on first run take over settings of the old OpenPunto build.
pub fn ensure_data_dir() {
    let dir = data_dir();
    if !dir.exists() {
        let old = appdata().join(OLD_APP_NAME);
        let _ = std::fs::create_dir_all(&dir);
        for f in ["settings.ini", "exceptions.txt"] {
            let src = old.join(f);
            if src.exists() {
                if let Ok(t) = std::fs::read_to_string(&src) {
                    let _ = std::fs::write(dir.join(f), t.replace(OLD_APP_NAME, APP_NAME));
                }
            }
        }
    }
    if !settings_path().exists() {
        let _ = std::fs::write(settings_path(), DEFAULT_FILE.replace('\n', "\r\n"));
    }
    if !exceptions_path().exists() {
        let _ = std::fs::write(exceptions_path(), EXCEPTIONS_HEADER);
    }
}

pub fn load_settings() -> (Settings, Vec<String>) {
    ensure_data_dir();
    let p = settings_path();
    match std::fs::read_to_string(&p) {
        Ok(t) => Settings::parse(&t),
        Err(e) => (Settings::default(), vec![i18n::f("could not read {}: {}", &[&p.display(), &e])]),
    }
}

pub fn save_settings(s: &Settings) -> std::io::Result<()> {
    ensure_data_dir();
    std::fs::write(settings_path(), s.to_text().replace('\n', "\r\n"))
}

pub fn load_exceptions() -> std::collections::HashSet<String> {
    ensure_data_dir();
    std::fs::read_to_string(exceptions_path()).map(|t| parse_exceptions(&t)).unwrap_or_default()
}

pub fn save_exceptions(words: &[String]) -> std::io::Result<()> {
    ensure_data_dir();
    let mut t = String::from(EXCEPTIONS_HEADER);
    for word in words {
        t.push_str(word);
        t.push_str("\r\n");
    }
    std::fs::write(exceptions_path(), t)
}

/// Words learned from manual fixes (always.txt; missing file = empty list), with the code of
/// the layout to convert to when known.
pub fn load_always() -> std::collections::HashMap<String, Option<String>> {
    std::fs::read_to_string(always_path()).map(|t| parse_always(&t)).unwrap_or_default()
}

/// always.txt as sorted lines `word` / `word CODE` (for the settings window).
pub fn always_lines() -> Vec<String> {
    let mut v: Vec<String> = load_always()
        .into_iter()
        .map(|(w, code)| match code {
            Some(c) => format!("{w} {c}"),
            None => w,
        })
        .collect();
    v.sort();
    v
}

pub fn save_always(words: &[String]) -> std::io::Result<()> {
    ensure_data_dir();
    let mut t = String::from(ALWAYS_HEADER);
    for word in words {
        t.push_str(word);
        t.push_str("\r\n");
    }
    std::fs::write(always_path(), t)
}

/// Add (with the layout code) or remove (`code` None) one learned word.
pub fn update_always(word: &str, code: Option<&str>) {
    let mut words: Vec<String> =
        always_lines().into_iter().filter(|l| l.split_whitespace().next() != Some(word)).collect();
    if let Some(code) = code {
        words.push(format!("{word} {code}"));
    }
    words.sort();
    if let Err(e) = save_always(&words) {
        log::error!("could not write always.txt: {e}");
    }
}

pub fn append_exception(word: &str) {
    if let Err(e) = append_line(&exceptions_path(), word) {
        log::error!("could not write exceptions.txt: {e}");
    }
}

/// Add a line to a text file, also when its last line has no line break (edited by hand).
fn append_line(path: &Path, line: &str) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let mut f = std::fs::OpenOptions::new().create(true).read(true).append(true).open(path)?;
    let mut last = *b"\n";
    if f.metadata()?.len() > 0 {
        f.seek(SeekFrom::End(-1))?;
        f.read_exact(&mut last)?;
    }
    let sep = if last == *b"\n" { "" } else { "\r\n" };
    f.write_all(format!("{sep}{line}\r\n").as_bytes())
}

pub fn save_setting(key: &str, value: &str) {
    if let Err(e) = set_in_file(&settings_path(), key, value) {
        log::error!("could not save '{key}' to settings.ini: {e}");
    }
}

/// Change one value in a settings file. A file that is there but cannot be read (busy, not
/// UTF-8) is left as it is: writing the defaults over it would lose all settings.
fn set_in_file(path: &Path, key: &str, value: &str) -> std::io::Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DEFAULT_FILE.to_string(),
        Err(e) => return Err(e),
    };
    let new = Settings::set_in_text(&text.replace("\r\n", "\n"), key, value);
    std::fs::write(path, new.replace('\n', "\r\n"))
}

/// Write all settings files into one file (`path`).
pub fn export_settings(path: &Path) -> std::io::Result<()> {
    ensure_data_dir();
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    let texts = [read(settings_path()), read(exceptions_path()), read(always_path())];
    let files: Vec<(&str, &str)> =
        openswitch::config::BUNDLE_FILES.iter().zip(texts.iter()).map(|(n, t)| (*n, t.as_str())).collect();
    std::fs::write(path, openswitch::config::export_bundle(&files))
}

/// Take the settings files from an export. Settings tied to this computer (administrator
/// rights, first-run window) stay as they are. Returns the problems found in settings.ini;
/// Err if the file is no OpenSwitch export.
pub fn import_settings(path: &Path) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let files = openswitch::config::import_bundle(&text)
        .ok_or_else(|| i18n::t("Not an OpenSwitch settings file").to_string())?;
    ensure_data_dir();
    let (current, _) = load_settings();
    let mut warnings = Vec::new();
    for (name, body) in files {
        let crlf = body.replace('\n', "\r\n");
        let result = match name.as_str() {
            "settings.ini" => {
                let (mut s, w) = Settings::parse(&body);
                warnings = w;
                s.run_as_admin = current.run_as_admin;
                s.setup_done = current.setup_done;
                save_settings(&s)
            }
            "exceptions.txt" => std::fs::write(exceptions_path(), crlf),
            _ => std::fs::write(always_path(), crlf),
        };
        result.map_err(|e| e.to_string())?;
    }
    Ok(warnings)
}

/// The Windows "Save as" (`save`) or "Open" dialog for a settings export.
pub fn file_dialog(save: bool) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buf = [0u16; 1024];
    if save {
        let name = w("openswitch-settings.txt");
        buf[..name.len()].copy_from_slice(&name);
    }
    let filter: Vec<u16> = format!("{} (*.txt)\0*.txt\0{} (*.*)\0*.*\0\0", i18n::t("Text files"), i18n::t("All files"))
        .encode_utf16()
        .collect();
    let ext = w("txt");
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = GetForegroundWindow();
        o.lpstrFilter = filter.as_ptr();
        o.lpstrFile = buf.as_mut_ptr();
        o.nMaxFile = buf.len() as u32;
        o.lpstrDefExt = ext.as_ptr();
        o.Flags = OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST };
        let ok = if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) };
        if ok == 0 {
            return None;
        }
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

/// Where to thank the author.
pub const KO_FI: &str = "https://ko-fi.com/dezfix";

/// Open a web page in the default browser: only our own GitHub pages and Ko-fi.
pub fn open_url(url: &str) {
    if url == KO_FI || url.starts_with("https://github.com/DezFix/OpenSwitch/") {
        open_path(Path::new(url));
    }
}

pub fn open_path(p: &Path) {
    unsafe {
        ShellExecuteW(
            null_mut(),
            w("open").as_ptr(),
            w(&p.display().to_string()).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Start another copy of our own exe with the given arguments.
pub fn spawn_self(args: &[&str]) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).args(args).spawn();
    }
}

/// The hidden window of the running tray app, if any.
pub fn tray_window() -> HWND {
    unsafe { FindWindowW(w(WINDOW_CLASS).as_ptr(), null()) }
}

pub fn notify_reload() -> bool {
    let h = tray_window();
    !h.is_null() && unsafe { PostMessageW(h, WM_RELOAD, 0, 0) } != 0
}

/// Close the running tray app and wait (up to 5 s) until its process has ended.
pub fn quit_tray() {
    let h = tray_window();
    if h.is_null() {
        return;
    }
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        PostMessageW(h, WM_QUIT_APP, 0, 0);
        if !process.is_null() {
            WaitForSingleObject(process, 5000);
            CloseHandle(process);
        } else {
            for _ in 0..50 {
                if tray_window().is_null() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
}

/// Ask the tray app to forget the recent fixes.
pub fn clear_history() {
    let h = tray_window();
    if !h.is_null() {
        unsafe { PostMessageW(h, WM_HISTORY_CLEAR, 0, 0) };
    }
}

/// Ask the tray app to ignore keys (hotkeys included) while a hotkey is being recorded.
pub fn suspend_hotkeys(on: bool) {
    let h = tray_window();
    if !h.is_null() {
        unsafe { PostMessageW(h, WM_SUSPEND, on as usize, 0) };
    }
}

/// Modification times of the settings and exception files, to notice edits made by hand.
pub fn files_stamp() -> [Option<std::time::SystemTime>; 3] {
    let m = |p: PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    [m(settings_path()), m(exceptions_path()), m(always_path())]
}

// ---------------------------------------------------------------- autostart

fn reg_value_exists(name: &str) -> bool {
    unsafe {
        let mut key: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w(RUN_KEY).as_ptr(), 0, KEY_QUERY_VALUE, &mut key) != 0 {
            return false;
        }
        let r = RegQueryValueExW(key, w(name).as_ptr(), null(), null_mut(), null_mut(), null_mut());
        RegCloseKey(key);
        r == 0
    }
}

pub fn startup_enabled() -> bool {
    reg_value_exists(APP_NAME)
}

pub fn set_startup(on: bool) {
    unsafe {
        let mut key: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w(RUN_KEY).as_ptr(), 0, KEY_SET_VALUE, &mut key) != 0 {
            return;
        }
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let val = w(&format!("\"{}\"", exe.display()));
                RegSetValueExW(key, w(APP_NAME).as_ptr(), 0, REG_SZ, val.as_ptr() as *const u8, (val.len() * 2) as u32);
            }
        } else {
            RegDeleteValueW(key, w(APP_NAME).as_ptr());
        }
        RegCloseKey(key);
    }
}

/// If the old OpenPunto build was set to start with Windows, move that to OpenSwitch.
pub fn migrate_startup() {
    if reg_value_exists(OLD_APP_NAME) {
        unsafe {
            let mut key: HKEY = null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, w(RUN_KEY).as_ptr(), 0, KEY_SET_VALUE, &mut key) == 0 {
                RegDeleteValueW(key, w(OLD_APP_NAME).as_ptr());
                RegCloseKey(key);
            }
        }
        set_startup(true);
    }
}

// ---------------------------------------------------------------- processes

pub fn exe_name(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().map(|s| s.to_lowercase())
    }
}

/// Executable names of programs that currently have visible windows.
pub fn window_exes() -> Vec<String> {
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let out = &mut *(lparam as *mut Vec<String>);
        if IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 && GetWindow(hwnd, GW_OWNER).is_null() {
            if let Some(n) = exe_name(hwnd) {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
        1
    }
    let mut v: Vec<String> = Vec::new();
    unsafe {
        EnumWindows(Some(cb), &mut v as *mut Vec<String> as LPARAM);
    }
    v.retain(|n| n != "explorer.exe" && n != "openswitch.exe" && n != "applicationframehost.exe");
    v.sort();
    v
}

// ---------------------------------------------------------------- keyboard layouts

/// Primary language id of a keyboard layout handle (low 10 bits of the language word).
fn primary_lang(hkl: HKL) -> usize {
    (hkl as usize) & 0x3FF
}

/// The dictionary language Windows lists a layout under. Belarusian uses the Russian
/// dictionary for now; layouts of other languages do not take part in switching.
fn declared_language(hkl: HKL) -> Option<Language> {
    match primary_lang(hkl) {
        0x09 => Some(Language::En),
        0x19 | 0x23 => Some(Language::Ru),
        0x22 => Some(Language::Uk),
        _ => None,
    }
}

/// The dictionary language of a layout, by its letters: a Russian keyboard added under
/// Ukrainian is Russian (see `KeyMap::language`). Remembered for each layout, because the
/// tray icon asks for it all the time.
pub fn language_of_hkl(hkl: HKL) -> Option<Language> {
    static KNOWN: std::sync::Mutex<Vec<(usize, Language)>> = std::sync::Mutex::new(Vec::new());
    let declared = declared_language(hkl)?;
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, l)) = known.iter().find(|(h, _)| *h == hkl as usize) {
        return Some(*l);
    }
    let lang = read_keymap(hkl, declared).language(declared);
    known.push((hkl as usize, lang));
    Some(lang)
}

/// The layouts that take part in switching, in Windows' order, with their handles.
/// A Ukrainian layout also counts as Russian when there is no Russian layout, so Russian
/// typed in it is not "fixed". With a pair chosen in the settings only its two layouts are
/// here; layouts in `disabled_layouts` are never switched to automatically.
pub fn build_layouts(installed: &[HKL], s: &Settings) -> (Layouts, Vec<HKL>) {
    let codes: Vec<&str> = installed.iter().map(|h| layout_code(*h)).collect();
    let pair = s.layout_pair.in_force(&codes);
    let mut active = installed.to_vec();
    active.retain(|h| pair.is_none_or(|(a, b)| [a, b].contains(&layout_code(*h))));
    let has_ru = active.iter().any(|h| layout_code(*h) == "RU");
    let mut list = Vec::new();
    let mut hkls = Vec::new();
    for &hkl in &active {
        let Some(lang) = language_of_hkl(hkl) else { continue };
        let mut languages = vec![lang];
        if lang == Language::Uk && !has_ru {
            languages.push(Language::Ru);
        }
        let code = layout_code(hkl);
        let mut layout = Layout::new(read_keymap(hkl, lang), languages, code);
        layout.target = pair.is_some() || !s.disabled_layouts.contains(code);
        list.push(layout);
        hkls.push(hkl);
    }
    (Layouts::new(list), hkls)
}

/// Codes of the installed layouts that can take part in switching (for the settings window).
pub fn layout_codes() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for hkl in installed_layouts() {
        let code = layout_code(hkl);
        if language_of_hkl(hkl).is_some() && !v.contains(&code) {
            v.push(code);
        }
    }
    v
}

/// Short code for the tray icon.
pub fn layout_code(hkl: HKL) -> &'static str {
    match language_of_hkl(hkl) {
        Some(Language::En) => "EN",
        Some(Language::Ru) if primary_lang(hkl) == 0x23 => "BY",
        Some(Language::Ru) => "RU",
        Some(Language::Uk) => "UA",
        None => "··",
    }
}

/// Virtual keys whose characters we read from a layout: letters and the punctuation keys that
/// carry letters in Cyrillic layouts (OEM 1-8 and the extra ISO key).
const MAPPED_KEYS: &[u8] = &[
    b'A', b'B', b'C', b'D', b'E', b'F', b'G', b'H', b'I', b'J', b'K', b'L', b'M', b'N', b'O', b'P', b'Q', b'R', b'S',
    b'T', b'U', b'V', b'W', b'X', b'Y', b'Z', 0xBA, 0xBB, 0xBC, 0xBD, 0xBE, 0xBF, 0xC0, 0xDB, 0xDC, 0xDD, 0xDE, 0xDF,
    0xE2,
];

/// Character that `vk` types in layout `hkl` with the given Shift / CapsLock state.
fn key_char(vk: u8, hkl: HKL, shift: bool, caps: bool) -> Option<char> {
    let mut state = [0u8; 256];
    if shift {
        state[VK_SHIFT as usize] = 0x80;
        state[VK_LSHIFT as usize] = 0x80;
    }
    if caps {
        state[VK_CAPITAL as usize] = 0x01;
    }
    let mut buf = [0u16; 8];
    unsafe {
        let sc = MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, hkl);
        // Flag 0x4: do not change the keyboard state (no dead-key side effects), Windows 10 1607+.
        let n = ToUnicodeEx(vk as u32, sc, state.as_ptr(), buf.as_mut_ptr(), buf.len() as i32, 0x4, hkl);
        if n < 0 {
            // Dead key. On older Windows the flag is ignored: flush the pending dead key.
            let space = MapVirtualKeyExW(VK_SPACE as u32, MAPVK_VK_TO_VSC, hkl);
            ToUnicodeEx(VK_SPACE as u32, space, [0u8; 256].as_ptr(), buf.as_mut_ptr(), buf.len() as i32, 0x4, hkl);
            return None;
        }
        if n != 1 {
            return None;
        }
    }
    char::from_u32(buf[0] as u32).filter(|c| !c.is_control())
}

/// Read the key -> character map of an installed layout, so that customised layouts
/// (e.g. Ukrainian with Russian letters added) convert correctly.
/// Falls back to the built-in table if the layout looks broken.
pub fn read_keymap(hkl: HKL, lang: Language) -> KeyMap {
    let mut m = KeyMap::empty();
    for &vk in MAPPED_KEYS {
        let normal = key_char(vk, hkl, false, false);
        let shifted = key_char(vk, hkl, true, false);
        let with_caps = key_char(vk, hkl, false, true);
        let caps_like_shift = with_caps.is_some() && with_caps == shifted && shifted != normal;
        m.set(vk, normal, shifted, caps_like_shift);
    }
    if m.letter_count() < 20 {
        log::warn!("layout {:#x}: only {} letter keys, using the built-in table", hkl as usize, m.letter_count());
        return match lang {
            Language::En => KeyMap::builtin(Lang::En),
            Language::Ru => KeyMap::builtin(Lang::Ru),
            Language::Uk => ukrainian_map(),
        };
    }
    m
}

/// Keyboard layout of the focused thread of `fg`.
pub fn current_hkl(fg: HWND) -> HKL {
    if fg.is_null() {
        return null_mut();
    }
    let (_, tid) = focus_target(fg);
    unsafe { GetKeyboardLayout(tid) }
}

/// Focused window inside the foreground window and its thread id.
pub fn focus_target(fg: HWND) -> (HWND, u32) {
    unsafe {
        let tid = GetWindowThreadProcessId(fg, null_mut());
        let mut gti: GUITHREADINFO = std::mem::zeroed();
        gti.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(tid, &mut gti) != 0 && !gti.hwndFocus.is_null() {
            let ftid = GetWindowThreadProcessId(gti.hwndFocus, null_mut());
            return (gti.hwndFocus, if ftid != 0 { ftid } else { tid });
        }
        (fg, tid)
    }
}

pub fn installed_layouts() -> Vec<HKL> {
    unsafe {
        let n = GetKeyboardLayoutList(0, null_mut());
        if n <= 0 {
            return vec![];
        }
        let mut list: Vec<HKL> = vec![null_mut(); n as usize];
        let n = GetKeyboardLayoutList(n, list.as_mut_ptr());
        list.truncate(n.max(0) as usize);
        list
    }
}

/// Ask the foreground window to switch to layout `hkl` (fast path, works in most programs).
pub fn request_layout(hkl: HKL) {
    if hkl.is_null() {
        return;
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return;
        }
        let (focus, _) = focus_target(fg);
        PostMessageW(focus, WM_INPUTLANGCHANGEREQUEST, 0, hkl as isize);
        if focus != fg {
            PostMessageW(fg, WM_INPUTLANGCHANGEREQUEST, 0, hkl as isize);
        }
    }
}

fn key_input(vk: u16, up: bool) -> INPUT {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_KEYBOARD;
    i.Anonymous.ki =
        KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: OUR_MARK };
    i
}

/// Windows' own "next layout" shortcut from HKCU\Keyboard Layout\Toggle.
fn system_toggle_keys() -> Vec<u16> {
    let mut value = String::new();
    unsafe {
        let mut key: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w("Keyboard Layout\\Toggle").as_ptr(), 0, KEY_QUERY_VALUE, &mut key) == 0 {
            for name in ["Language Hotkey", "Hotkey"] {
                let mut buf = [0u16; 16];
                let mut size = (buf.len() * 2) as u32;
                let mut ty = 0;
                if RegQueryValueExW(key, w(name).as_ptr(), null(), &mut ty, buf.as_mut_ptr() as *mut u8, &mut size) == 0
                {
                    value = String::from_utf16_lossy(&buf[..(size as usize / 2)]).trim_end_matches('\0').to_string();
                    break;
                }
            }
            RegCloseKey(key);
        }
    }
    match value.as_str() {
        "2" => vec![VK_LCONTROL, VK_LSHIFT],
        "4" => vec![VK_OEM_3],
        "1" | "" => vec![VK_LMENU, VK_LSHIFT],
        _ => vec![VK_LWIN, VK_SPACE], // "3" = not assigned: Win+Space always works on Windows 8+
    }
}

/// Slow path: press the system layout shortcut once.
pub fn press_system_toggle() {
    let keys = system_toggle_keys();
    let mut inputs: Vec<INPUT> = keys.iter().map(|&k| key_input(k, false)).collect();
    inputs.extend(keys.iter().rev().map(|&k| key_input(k, true)));
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_edited_by_hand_survive() {
        let dir = std::env::temp_dir().join(format!("openswitch-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // the last line has no line break: the new word gets a line of its own
        let words = dir.join("exceptions.txt");
        std::fs::write(&words, "git").unwrap();
        append_line(&words, "ctx").unwrap();
        append_line(&words, "foo").unwrap();
        assert_eq!(std::fs::read_to_string(&words).unwrap(), "git\r\nctx\r\nfoo\r\n");
        // not UTF-8 (saved as ANSI): not replaced with the defaults
        let ini = dir.join("settings.ini");
        let ansi = b"# \xcd\xe0\r\ntheme = dark\r\n";
        std::fs::write(&ini, ansi).unwrap();
        assert!(set_in_file(&ini, "enabled", "false").is_err());
        assert_eq!(std::fs::read(&ini).unwrap(), ansi);
        // a missing file is made from the defaults
        std::fs::remove_file(&ini).unwrap();
        set_in_file(&ini, "enabled", "false").unwrap();
        assert!(!Settings::parse(&std::fs::read_to_string(&ini).unwrap()).0.enabled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn own_words_encrypted() {
        let mut p = openswitch::personal::Personal::new();
        p.add("ксенофонт");
        let plain = p.to_bytes();
        let enc = dpapi(&plain, true).expect("encrypt");
        assert_ne!(enc, plain);
        assert_eq!(dpapi(&enc, false).as_deref(), Some(plain.as_slice()));
        let mut broken = enc.clone();
        let last = broken.len() - 1;
        broken[last] ^= 0xFF;
        assert!(dpapi(&broken, false).is_none());
    }

    /// Export, change, import in a scratch %APPDATA% (changes the environment of the test
    /// process, so it runs only on request: cargo test export_import -- --ignored).
    #[test]
    #[ignore]
    fn export_import() {
        let dir = std::env::temp_dir().join(format!("openswitch-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("APPDATA", &dir);
        ensure_data_dir();
        let s = Settings { theme: "dark".into(), run_as_admin: true, ..Settings::default() };
        save_settings(&s).unwrap();
        save_exceptions(&["ghbdtn".to_string()]).unwrap();
        save_always(&["ntrcn RU".to_string()]).unwrap();
        let file = dir.join("export.txt");
        export_settings(&file).unwrap();

        save_settings(&Settings { run_as_admin: false, ..Settings::default() }).unwrap();
        save_exceptions(&[]).unwrap();
        assert_eq!(import_settings(&file), Ok(vec![]));
        let (back, _) = load_settings();
        assert_eq!(back.theme, "dark");
        assert!(!back.run_as_admin); // tied to this computer: not taken from the file
        assert!(load_exceptions().contains("ghbdtn"));
        assert_eq!(always_lines(), vec!["ntrcn RU".to_string()]);
        assert!(import_settings(&settings_path()).is_err()); // a plain settings.ini is no export
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    /// Shows how the layouts of this computer are understood:
    /// `cargo test installed_languages -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn installed_languages() {
        let pair = Settings::parse("layout_pair = EN, RU").0;
        println!("pair EN, RU: {:x?}", build_layouts(&installed_layouts(), &pair).1);
        let (layouts, hkls) = build_layouts(&installed_layouts(), &Default::default());
        for (l, h) in layouts.list.iter().zip(hkls) {
            println!("{:#010x} {} {:?}", h as usize, l.code, l.languages);
        }
    }
}
