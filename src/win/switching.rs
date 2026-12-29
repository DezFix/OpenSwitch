// SPDX-License-Identifier: GPL-3.0-or-later
//! Verified layout switching: ask the window, check, fall back to the system shortcut.

use super::*;

/// Switch the foreground window to `lang` and make sure it really happened:
/// first ask the window politely (WM_INPUTLANGCHANGEREQUEST), check after a moment and,
/// if the program ignored the request, press the system layout shortcut (Alt+Shift /
/// Ctrl+Shift / Win+Space). Programs that needed the shortcut get it right away next time.
pub(super) fn switch_layout(lang: Lang) {
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_null() || current_lang(fg) == Some(lang) {
        return;
    }
    let Some(target) = target_hkl(lang) else {
        log::info!("layout {lang:?} is gone, cannot switch");
        with_app(|a| a.engine.cancel_forced());
        return;
    };
    let mode = with_app(|a| match &a.fg_exe {
        Some(e) if a.unreliable_apps.contains(e) => 2,
        Some(e) if a.slow_apps.contains(e) => 1,
        _ => 0,
    })
    .unwrap_or(0);
    let before = current_lang(fg);
    match mode {
        2 => {
            // We cannot read this program's layout reliably: just ask and hope.
            sys::request_layout(target);
            return;
        }
        1 => sys::press_system_toggle(),
        _ => sys::request_layout(target),
    }
    let hwnd = with_app(|a| {
        a.pending = Some(Pending { lang, fg, presses: mode, before });
        a.hwnd
    });
    if let Some(h) = hwnd {
        unsafe { SetTimer(h, TIMER_VERIFY, VERIFY_MS, None) };
    }
}

/// Which of our layouts `hkl` is.
pub(super) fn lang_of(hkls: &[HKL], hkl: HKL) -> Option<Lang> {
    hkls.iter().position(|&h| h == hkl).map(|i| Lang(i as u8))
}

/// The layout of the focused window of `fg` (None: a layout we do not switch, e.g. German).
pub(super) fn current_lang(fg: HWND) -> Option<Lang> {
    let hkl = sys::current_hkl(fg);
    with_app(|a| lang_of(&a.hkl, hkl)).flatten()
}

/// The Windows layout to switch to for `lang`, if it is still installed.
pub(super) fn target_hkl(lang: Lang) -> Option<HKL> {
    let hkl = with_app(|a| a.hkl.get(lang.index()).copied()).flatten()?;
    sys::installed_layouts().contains(&hkl).then_some(hkl)
}

/// Read every installed layout OpenSwitch has a dictionary for (their real key maps, so
/// customised layouts convert correctly). Runs at start-up, after the settings changed and
/// when a new layout shows up; never inside the keyboard hook.
pub(super) fn init_layouts() {
    let installed = sys::installed_layouts();
    log::info!(
        "installed layouts: {}",
        installed
            .iter()
            .map(|h| format!("{} {:#010x}", sys::layout_code(*h), *h as usize))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let settings = with_app(|a| a.engine.settings.clone()).unwrap_or_default();
    let (mut layouts, hkls) = sys::build_layouts(&installed, &settings);
    for (l, h) in layouts.list.iter().zip(&hkls) {
        log::info!(
            "layout {} ({:#010x}): {:?}, {} letter keys{}",
            l.code,
            *h as usize,
            l.languages,
            l.map.letter_count(),
            if l.target { "" } else { ", not switched to" }
        );
    }
    if layouts.len() < 2 {
        log::warn!("automatic switching needs at least two layouts of different languages (EN, RU, UA, BY)");
    }
    with_app(|a| {
        // Keep "last used" for layouts that are still there.
        for (i, h) in hkls.iter().enumerate() {
            if let Some(j) = a.hkl.iter().position(|x| x == h) {
                layouts.recency[i] = a.engine.detector.layouts.recency.get(j).copied().unwrap_or(0);
            }
        }
        if a.hkl != hkls {
            // These hold positions in the old list.
            a.remembered.clear();
            a.pending = None;
        }
        a.outside_seen = None;
        a.engine.detector.layouts = layouts;
        a.hkl = hkls;
        a.unknown_hkl = null_mut();
        a.engine.reset();
    });
}

/// With a pair chosen, bring a window that ended up in another known layout (Alt+Shift,
/// Win+Space or Windows itself) back to the pair. Layouts OpenSwitch does not know, like
/// German, are left alone. Runs on the message loop, never inside the keyboard hook.
pub(super) fn return_to_pair() {
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_null() {
        return;
    }
    let hkl = sys::current_hkl(fg);
    let home = with_app(|a| {
        if lang_of(&a.hkl, hkl).is_some() {
            a.outside_seen = None;
            return None;
        }
        let language = sys::language_of_hkl(hkl)?;
        let now = unsafe { GetTickCount64() };
        let s = &a.engine.settings;
        let busy = !s.enabled
            || !s.module_layout
            || fg == a.hwnd
            || fg != a.last_fg
            || !a.fg_known
            || a.fg_rule == AppRule::Off
            || (s.skip_passwords && (a.password == Password::Yes || matches!(a.password, Password::Checking(_, until) if now < until)))
            || now < a.suspended_until
            || a.pending.is_some()
            || a.fg_exe.as_ref().is_some_and(|e| a.unreliable_apps.contains(e))
            // The user is still going through the layouts with Win+Space or Alt+Shift.
            || [VK_LWIN, VK_RWIN, VK_MENU, VK_CONTROL, VK_SHIFT].into_iter().any(is_down);
        let tried = a.outside_seen.is_some_and(|(w, h, at)| (w, h) == (fg, hkl) && now < at + RETURN_RETRY_MS);
        if busy || tried || !outside_pair(a, hkl) {
            return None;
        }
        a.outside_seen = Some((fg, hkl, now));
        a.engine.detector.layouts.home_for(language.is_latin())
    })
    .flatten();
    if let Some(lang) = home {
        log::info!("{} is outside the chosen pair, back to {lang:?}", sys::layout_code(hkl));
        switch_layout(lang);
    }
}

/// Is `hkl` a layout we know that was left out by the chosen pair?
pub(super) fn outside_pair(a: &App, hkl: HKL) -> bool {
    let codes: Vec<&str> = a.engine.detector.layouts.list.iter().map(|l| l.code.as_str()).collect();
    let code = sys::layout_code(hkl);
    a.engine.settings.layout_pair.in_force(&codes).is_some()
        && sys::language_of_hkl(hkl).is_some()
        && !codes.contains(&code)
}

pub(super) fn verify_layout(hwnd: HWND) {
    let n_layouts = sys::installed_layouts().len().clamp(2, 8) as u32;
    // Number of system-shortcut presses to do now.
    let presses = with_app(|a| {
        let Some(p) = &mut a.pending else { return 0 };
        let fg = unsafe { GetForegroundWindow() };
        let now = lang_of(&a.hkl, sys::current_hkl(fg));
        if fg != p.fg {
            a.pending = None;
            return 0;
        }
        if now == Some(p.lang) {
            if p.presses > 0 {
                if let Some(e) = &a.fg_exe {
                    if a.slow_apps.insert(e.clone()) {
                        log::info!("{e}: ignores WM_INPUTLANGCHANGEREQUEST, will use the system shortcut");
                    }
                }
            }
            a.pending = None;
            return 0;
        }
        if p.presses == 0 {
            // The program ignored the request: try the system shortcut.
            p.before = now;
            p.presses = 1;
            return 1;
        }
        if now != p.before && p.presses < n_layouts {
            // Moved, but to some third layout: keep cycling.
            p.before = now;
            p.presses += 1;
            return 1;
        }
        // The shortcut changed nothing we can see: this program reports its layout wrongly.
        // Complete the cycle so the layout ends where the original request put it,
        // and never second-guess this program again.
        if let Some(e) = &a.fg_exe {
            log::info!("{e}: keyboard layout cannot be read back, will not verify switches");
            a.unreliable_apps.insert(e.clone());
            a.slow_apps.remove(e);
        }
        let undo = n_layouts.saturating_sub(p.presses);
        a.pending = None;
        a.engine.cancel_forced();
        undo
    })
    .unwrap_or(0);
    for _ in 0..presses {
        sys::press_system_toggle();
    }
    let done = with_app(|a| a.pending.is_none()).unwrap_or(true);
    if done {
        unsafe { KillTimer(hwnd, TIMER_VERIFY) };
    }
}
