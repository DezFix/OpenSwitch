// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings window (`openswitch.exe --settings`), built with egui.
//!
//! One scrolling page with all sections; the menu on the left follows the scroll position and
//! the search box above it filters the rows. Every change is written to
//! %APPDATA%\OpenSwitch\settings.ini / exceptions.txt right away and the running tray app is
//! told to reload: there is no "Save" button.

use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, Rect, RichText, Sense};
use openswitch::config::{
    is_hotkey_key, AppRule, Hotkey, LayoutPair, Settings, SENSITIVITY_PRESETS, THEMES, VK_CANCEL, VK_PAUSE,
};
use openswitch::i18n::{self, t, Lang};

use crate::admin::{self, Failure};
use crate::icons::{self, Icon};
use crate::sys::KO_FI;
use crate::{logging, sys};

/// Argument after `--settings`: open the layouts and ask which two to use.
pub const CHOOSE_LAYOUTS: &str = "--layouts";
const SIDEBAR_WIDTH: f32 = 190.0;
/// Menu item highlighted after a click while the page scrolls there.
const JUMP_MS: u64 = 700;
pub(crate) const RED: Color32 = Color32::from_rgb(0xD0, 0x50, 0x30);
const GREEN: Color32 = Color32::from_rgb(0x2E, 0x9E, 0x4F);

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum Section {
    General,
    Layout,
    Text,
    Spelling,
    Hotkeys,
    Programs,
    Words,
    About,
}

impl Section {
    const ALL: [Section; 8] = [
        Section::General,
        Section::Layout,
        Section::Text,
        Section::Spelling,
        Section::Hotkeys,
        Section::Programs,
        Section::Words,
        Section::About,
    ];

    fn title(self) -> &'static str {
        match self {
            Section::General => t("General"),
            Section::Layout => t("Layout"),
            Section::Text => t("Text"),
            Section::Spelling => t("Spelling"),
            Section::Hotkeys => t("Hotkeys"),
            Section::Programs => t("Programs"),
            Section::Words => t("Words"),
            Section::About => t("About"),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Section::General => Icon::Settings,
            Section::Layout => Icon::Keyboard,
            Section::Text => Icon::Type,
            Section::Spelling => Icon::SpellCheck,
            Section::Hotkeys => Icon::Command,
            Section::Programs => Icon::AppWindow,
            Section::Words => Icon::Book,
            Section::About => Icon::Info,
        }
    }
}

/// The hotkeys edited in the window, in display order.
const HOTKEYS: [&str; 3] = ["Fix the last word", "Fix selected text", "Turn automatic fixes on/off"];
const HOTKEY_ICONS: [Icon; 3] = [Icon::Wand, Icon::TextSelect, Icon::Toggle];

fn hotkey_mut(s: &mut Settings, i: usize) -> &mut Hotkey {
    match i {
        0 => &mut s.hotkey_convert_word,
        1 => &mut s.hotkey_convert_selection,
        _ => &mut s.hotkey_toggle_auto,
    }
}

/// Per-frame state of the page being drawn: search filter, section headers, scroll targets.
struct Page {
    /// Lowercase search query.
    query: String,
    section: Section,
    /// The section title matches the query: show all its rows.
    all: bool,
    header_drawn: bool,
    /// Screen y of each drawn section header.
    tops: Vec<(Section, f32)>,
    jump: Option<Section>,
}

impl Page {
    fn filtering(&self) -> bool {
        !self.query.is_empty()
    }

    fn hit(&self, text: &str) -> bool {
        self.query.is_empty() || text.to_lowercase().contains(&self.query)
    }

    fn begin(&mut self, section: Section) {
        self.section = section;
        self.header_drawn = false;
        self.all = self.filtering() && self.hit(section.title());
    }

    /// Should a row with these texts be shown? Draws the section header before the first one,
    /// so a section with no matching rows disappears entirely.
    fn row(&mut self, ui: &mut egui::Ui, texts: &[&str]) -> bool {
        if !(self.all || texts.iter().any(|x| self.hit(x))) {
            return false;
        }
        if !self.header_drawn {
            self.header_drawn = true;
            if !self.tops.is_empty() {
                ui.add_space(22.0);
            }
            let r = ui
                .horizontal(|ui| {
                    icons::show(ui, self.section.icon(), 22.0, accent(ui));
                    ui.label(RichText::new(self.section.title()).strong().size(19.0));
                })
                .response;
            if self.jump == Some(self.section) {
                ui.scroll_to_rect(r.rect.expand(10.0), Some(Align::TOP));
            }
            self.tops.push((self.section, r.rect.top()));
            ui.add_space(4.0);
        }
        true
    }
}

struct SettingsApp {
    /// What the window shows and edits.
    s: Settings,
    /// What is on disk.
    saved: Settings,
    words: Vec<String>,
    saved_words: Vec<String>,
    /// Words learned from manual fixes (always.txt).
    always: Vec<String>,
    saved_always: Vec<String>,
    /// Modification times of the files when they were last read or written.
    files_stamp: [Option<std::time::SystemTime>; 3],
    new_always: String,
    autostart: bool,
    search: String,
    /// Highlighted menu item.
    active: Section,
    /// Sections drawn in the last frame (others are hidden by the search).
    visible: Vec<Section>,
    jump: Option<(Section, Instant)>,
    new_exe: String,
    new_word: String,
    running: Vec<String>,
    /// Codes of the installed layouts OpenSwitch can switch between (EN, RU, UA, BY).
    layout_codes: Vec<&'static str>,
    /// The two layouts picked in the lists (saved once both are chosen).
    pair_pick: PairPick,
    /// Opened to ask for the pair: frames left until the page scrolls to it, and "all" is
    /// saved when the window closes without a choice.
    ask_layouts: bool,
    scroll_to_layouts: u8,
    test_text: String,
    status: Option<(String, bool, Instant)>,
    /// Index into HOTKEYS of the hotkey being recorded.
    recording: Option<usize>,
    /// Keys that were already down when recording started (ignored until released).
    rec_ignore: Vec<u8>,
    rec_ping: Instant,
    rec_error: bool,
    confirm_reset: Option<Instant>,
    window_focused: bool,
    tray_running: bool,
    tray_checked: Instant,
    /// The theme the window shows now.
    theme_shown: String,
    /// "Check now" running on a worker thread, and the answer of the last one.
    update_job: Option<std::thread::JoinHandle<crate::updates::Check>>,
    update_result: Option<crate::updates::Check>,
    /// The tray app's recent fixes and when they were read.
    recent: Vec<openswitch::engine::Fix>,
    recent_read: Instant,
    /// "Run as administrator" being turned on/off on a worker thread (the wanted state).
    admin_job: Option<(bool, std::thread::JoinHandle<Result<(), Failure>>)>,
}

impl SettingsApp {
    fn new() -> Self {
        let files_stamp = sys::files_stamp();
        let (s, _) = sys::load_settings();
        let words = load_words();
        let always = sys::always_lines();
        SettingsApp {
            saved: s.clone(),
            s,
            saved_words: words.clone(),
            words,
            saved_always: always.clone(),
            files_stamp,
            always,
            new_always: String::new(),
            autostart: sys::startup_enabled(),
            search: String::new(),
            active: Section::General,
            visible: Section::ALL.to_vec(),
            jump: None,
            new_exe: String::new(),
            new_word: String::new(),
            running: sys::window_exes(),
            layout_codes: sys::layout_codes(),
            pair_pick: PairPick::default(),
            ask_layouts: std::env::args().any(|a| a == CHOOSE_LAYOUTS),
            scroll_to_layouts: if std::env::args().any(|a| a == CHOOSE_LAYOUTS) { 3 } else { 0 },
            test_text: String::new(),
            status: None,
            recording: None,
            rec_ignore: Vec::new(),
            rec_ping: Instant::now(),
            rec_error: false,
            confirm_reset: None,
            window_focused: true,
            tray_running: !sys::tray_window().is_null(),
            tray_checked: Instant::now(),
            theme_shown: String::new(),
            update_job: None,
            update_result: None,
            recent: crate::history::read(),
            recent_read: Instant::now(),
            admin_job: None,
        }
    }

    fn dirty(&self) -> bool {
        self.s.to_text() != self.saved.to_text() || self.words != self.saved_words || self.always != self.saved_always
    }

    /// Re-read the files (the tray menu or a text editor may have changed them).
    fn reload_from_disk(&mut self) {
        self.files_stamp = sys::files_stamp();
        let (s, _) = sys::load_settings();
        self.saved = s.clone();
        self.s = s;
        self.words = load_words();
        self.saved_words = self.words.clone();
        self.always = sys::always_lines();
        self.saved_always = self.always.clone();
        self.autostart = sys::startup_enabled();
    }

    fn conflict(&self) -> bool {
        let h = [&self.s.hotkey_convert_word, &self.s.hotkey_convert_selection, &self.s.hotkey_toggle_auto];
        (0..h.len()).any(|i| (i + 1..h.len()).any(|j| h[i].vk != 0 && h[i] == h[j]))
    }

    /// Finish turning "run as administrator" on/off once the worker thread is done.
    fn poll_admin(&mut self, ctx: &egui::Context) {
        if self.admin_job.as_ref().is_some_and(|(_, j)| !j.is_finished()) {
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        }
        let Some((on, job)) = self.admin_job.take() else { return };
        let result = job.join().unwrap_or_else(|_| Err(Failure::Error("panic".into())));
        self.status = Some(match result {
            Ok(()) => {
                // The worker already wrote it to settings.ini.
                self.s.run_as_admin = on;
                self.saved.run_as_admin = on;
                (t("Changes applied").into(), true, Instant::now())
            }
            Err(Failure::Cancelled) => (t("Windows did not give the permission").into(), false, Instant::now()),
            Err(Failure::Error(e)) => {
                log::error!("run as administrator ({on}): {e}");
                (i18n::f("Could not change it: {}", &[&e]), false, Instant::now())
            }
        });
        self.autostart = sys::startup_enabled();
        self.tray_running = !sys::tray_window().is_null();
    }

    /// Write changed files and tell the tray app.
    fn save(&mut self) {
        let mut result = Ok(());
        if self.s.to_text() != self.saved.to_text() {
            result = sys::save_settings(&self.s);
        }
        if result.is_ok() && self.words != self.saved_words {
            result = sys::save_exceptions(&self.words);
        }
        if result.is_ok() && self.always != self.saved_always {
            result = sys::save_always(&self.always);
        }
        match result {
            Ok(()) => {
                self.saved = self.s.clone();
                self.saved_words = self.words.clone();
                self.saved_always = self.always.clone();
                self.tray_running = sys::notify_reload();
                self.status = Some((t("Changes applied").into(), true, Instant::now()));
            }
            Err(e) => {
                log::error!("saving settings failed: {e}");
                // Keep the edits; retry on the next change.
                self.saved = self.s.clone();
                self.saved_words = self.words.clone();
                self.saved_always = self.always.clone();
                self.status = Some((i18n::f("Could not save: {}", &[&e]), false, Instant::now()));
            }
        }
    }

    // ---------------------------------------------------------------- hotkey recording

    fn start_recording(&mut self, i: usize) {
        self.recording = Some(i);
        self.rec_ignore = (1..=254u8).filter(|&vk| key_down(vk)).collect();
        self.rec_error = false;
        self.rec_ping = Instant::now();
        sys::suspend_hotkeys(true);
    }

    fn stop_recording(&mut self) {
        if self.recording.take().is_some() {
            sys::suspend_hotkeys(false);
        }
    }

    /// Poll the keyboard while recording. The tray app lets keys through meanwhile, so Pause
    /// and other hotkeys reach this window; the state is read straight from Windows because
    /// egui does not know keys like Pause or ScrollLock.
    fn poll_recording(&mut self, ctx: &egui::Context) {
        let Some(i) = self.recording else { return };
        ctx.request_repaint_after(Duration::from_millis(15));
        // A focused button would react to Space/Enter: keep focus away while recording.
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        if self.rec_ping.elapsed() > Duration::from_secs(1) {
            self.rec_ping = Instant::now();
            sys::suspend_hotkeys(true);
        }
        self.rec_ignore.retain(|&vk| key_down(vk));
        if key_down(0x1B) {
            self.stop_recording(); // Esc
            return;
        }
        let pressed =
            (1..=254u8).find(|&vk| !is_mouse_or_modifier(vk) && !self.rec_ignore.contains(&vk) && key_down(vk));
        let Some(mut vk) = pressed else { return };
        if vk == VK_CANCEL {
            vk = VK_PAUSE; // Ctrl+Pause arrives as Ctrl+Break
        }
        if vk == 0x08 || vk == 0x2E {
            *hotkey_mut(&mut self.s, i) = Hotkey::NONE; // Backspace / Delete: no hotkey
            self.stop_recording();
            return;
        }
        if !is_hotkey_key(vk) {
            self.rec_error = true;
            self.rec_ignore.push(vk);
            return;
        }
        *hotkey_mut(&mut self.s, i) = Hotkey {
            ctrl: key_down(0x11),
            alt: key_down(0x12),
            shift: key_down(0x10),
            win: key_down(0x5B) || key_down(0x5C),
            vk,
        };
        self.stop_recording();
    }

    // ---------------------------------------------------------------- sections

    fn general(&mut self, ui: &mut egui::Ui, p: &mut Page) {
        p.begin(Section::General);
        let (label, hint) = (
            t("Automatic fixes"),
            t("Off: nothing is fixed by itself, hotkeys still work. Also: click the tray icon or press the hotkey."),
        );
        if p.row(ui, &[label, hint, "pause", "off"]) {
            module_row(ui, Icon::Zap, label, hint, None, &mut self.s.enabled);
        }
        let label = t("Window theme");
        if p.row(ui, &[label, t("Light"), t("Dark"), "theme"]) {
            setting_row(ui, Icon::Palette, label, None, |ui| {
                egui::ComboBox::from_id_salt("theme").selected_text(theme_label(&self.s.theme)).width(200.0).show_ui(
                    ui,
                    |ui| {
                        for th in THEMES {
                            ui.selectable_value(&mut self.s.theme, th.to_string(), theme_label(th));
                        }
                    },
                );
            });
        }
        let label = t("Interface language");
        if p.row(ui, &[label, "language"]) {
            setting_row(ui, Icon::Languages, label, None, |ui| {
                egui::ComboBox::from_id_salt("language")
                    .selected_text(language_label(&self.s.language))
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        let system = format!("{} ({})", t("System"), i18n::system().native());
                        ui.selectable_value(&mut self.s.language, "system".to_string(), system);
                        for lang in Lang::ALL {
                            ui.selectable_value(&mut self.s.language, lang.code().to_string(), lang.native());
                        }
                    });
            });
        }

        let label = t("Start OpenSwitch with Windows");
        if p.row(ui, &[label, "autostart"]) {
            if self.s.run_as_admin {
                // The administrator task starts it at logon.
                let hint = t("With administrator rights, through the Task Scheduler");
                setting_row(ui, Icon::Power, label, Some(hint), |ui| {
                    ui.add_enabled_ui(false, |ui| toggle(ui, &mut true))
                });
            } else {
                setting_row(ui, Icon::Power, label, None, |ui| {
                    if toggle(ui, &mut self.autostart).changed() {
                        sys::set_startup(self.autostart);
                    }
                });
            }
        }

        let (label, hint) = (
            t("Run as administrator"),
            t("Needed to fix typing in programs started as administrator. Windows asks for permission once, then OpenSwitch starts with Windows without asking."),
        );
        if p.row(ui, &[label, hint, "admin", "UAC"]) {
            setting_row(ui, Icon::Shield, label, Some(hint), |ui| {
                if self.admin_job.is_some() {
                    ui.spinner();
                } else {
                    let mut on = self.s.run_as_admin;
                    if toggle(ui, &mut on).changed() {
                        self.admin_job = Some((on, std::thread::spawn(move || admin::switch(on))));
                    }
                }
            });
        }

        let (label, hint) = (t("Undo a fix with Backspace"), t("Backspace right after a fix brings the word back"));
        if p.row(ui, &[label, hint]) {
            setting_row(ui, Icon::Undo, label, Some(hint), |ui| toggle(ui, &mut self.s.undo_backspace));
        }

        let (label, hint) = (t("Sound when a word is fixed"), t("A short quiet click after an automatic fix"));
        if p.row(ui, &[label, hint, "sound"]) {
            setting_row(ui, Icon::Volume, label, Some(hint), |ui| toggle(ui, &mut self.s.sound));
        }

        let (label, hint) = (t("Try it here"), t("Type «ghbdtn» and a space, it should become «привет»"));
        if p.row(ui, &[label, hint]) {
            block(ui, Icon::Pencil, label, &[hint], |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.test_text).desired_rows(2).desired_width(f32::INFINITY));
            });
        }
    }

    fn layout_module(&mut self, ui: &mut egui::Ui, p: &mut Page) {
        p.begin(Section::Layout);
        let (label, hint) = (
            t("Module «Layout»"),
            t("Fixes words typed in the wrong layout and switches the layout. Hotkeys and double Shift belong to it too."),
        );
        if p.row(ui, &[label, hint]) {
            module_row(ui, Icon::Keyboard, label, hint, Some(("ghbdtn", "привет")), &mut self.s.module_layout);
        }
        if !self.s.module_layout {
            return;
        }

        let (label, hint) =
            (t("Fix the layout automatically"), t("A word typed in the wrong layout is fixed after Space"));
        if p.row(ui, &[label, hint]) {
            setting_row(ui, Icon::Wand, label, Some(hint), |ui| toggle(ui, &mut self.s.auto_switch));
        }

        let (label, hint) = (t("How boldly to fix"), t("Cautious: fewer mistakes, bold: fixes more words"));
        if p.row(ui, &[label, hint, t("Sensitivity")]) {
            setting_row(ui, Icon::Gauge, label, Some(hint), |ui| {
                ui.add_enabled_ui(self.s.auto_switch, |ui| {
                    // right-to-left layout: last preset first
                    for (value, key) in SENSITIVITY_PRESETS.iter().rev() {
                        let on = (self.s.sensitivity - value).abs() < 0.01;
                        if ui.selectable_label(on, t(key)).clicked() {
                            self.s.sensitivity = *value;
                        }
                    }
                });
            });
        }

        self.layout_choice(ui, p);

        // Fine tuning: folded away normally, shown flat while searching.
        let fine = |this: &mut Self, ui: &mut egui::Ui, p: &mut Page| {
            let label = t("Check the word on Enter too (not only on Space)");
            if p.row(ui, &[label]) {
                setting_row(ui, Icon::Enter, label, None, |ui| toggle(ui, &mut this.s.switch_on_enter));
            }
            let label = t("Fix one-letter words (d — в, z — я, ш — i)");
            if p.row(ui, &[label]) {
                setting_row(ui, Icon::Letter, label, None, |ui| toggle(ui, &mut this.s.single_letters));
            }
            let (label, hint) = (t("Don't touch links, e-mail and code"), t("github.com, readme.md, getValue"));
            if p.row(ui, &[label, hint, "url"]) {
                setting_row(ui, Icon::Link, label, Some(hint), |ui| toggle(ui, &mut this.s.skip_code));
            }
            let (label, hint) = (
                t("Be careful after you switch the layout yourself"),
                t("The first word after a manual switch is fixed only when it is clearly wrong"),
            );
            if p.row(ui, &[label, hint]) {
                setting_row(ui, Icon::Hand, label, Some(hint), |ui| toggle(ui, &mut this.s.careful_after_switch));
            }
            let label = t("Exact sensitivity");
            if p.row(ui, &[label, t("Sensitivity")]) {
                setting_row(ui, Icon::Sliders, label, None, |ui| {
                    if (this.s.sensitivity - 1.0).abs() > 0.01 && ui.small_button(t("default")).clicked() {
                        this.s.sensitivity = 1.0;
                    }
                    ui.add(egui::Slider::new(&mut this.s.sensitivity, 0.5..=2.0).step_by(0.05).fixed_decimals(2));
                });
            }
        };
        if p.filtering() {
            fine(self, ui, p);
        } else {
            ui.add_space(4.0);
            egui::CollapsingHeader::new(RichText::new(t("Fine tuning")).weak()).id_salt("fine").show(ui, |ui| {
                fine(self, ui, p);
            });
        }
    }

    /// Which layouts take part: a pair from two lists, or all of them with a switch for each.
    fn layout_choice(&mut self, ui: &mut egui::Ui, p: &mut Page) {
        let label = t("Switch between");
        let hint = pair_hint();
        let names: Vec<String> = self.layout_codes.iter().map(|c| layout_name(c)).collect();
        let mut texts: Vec<&str> = vec![label, hint, t("Layouts"), "EN", "RU", "UA", "BY"];
        texts.extend(names.iter().map(|s| s.as_str()));
        if !p.row(ui, &texts) {
            return;
        }
        pair_block(ui, &mut self.s, &self.layout_codes, &mut self.pair_pick);
        let more = self.layout_codes.len() > 2;
        let pair = self.s.layout_pair.in_force(&self.layout_codes).is_some();
        if (more && self.s.layout_pair == LayoutPair::Unset) || (more && pair) {
            return;
        }
        for (code, name) in self.layout_codes.clone().into_iter().zip(names) {
            setting_row(ui, Icon::Keyboard, &name, None, |ui| {
                let mut on = !self.s.disabled_layouts.contains(code);
                if toggle(ui, &mut on).changed() {
                    if on {
                        self.s.disabled_layouts.remove(code);
                    } else {
                        self.s.disabled_layouts.insert(code.to_string());
                    }
                }
            });
        }
    }

    fn text_module(&mut self, ui: &mut egui::Ui, p: &mut Page) {
        p.begin(Section::Text);
        let (label, hint) = (
            t("Module «Text»"),
            t("Small fixes by simple rules: capital letters, an accidental CapsLock, a space before a mark."),
        );
        if p.row(ui, &[label, hint]) {
            module_row(ui, Icon::Type, label, hint, Some(("привет , как", "привет, как")), &mut self.s.module_text);
        }
        if !self.s.module_text {
            return;
        }
        let (label, hint) =
            (t("Capital letter at the start of a sentence"), t("After . ! ? and Enter; English i becomes I"));
        if p.row(ui, &[label, hint]) {
            setting_row(ui, Icon::CaseSensitive, label, Some(hint), |ui| toggle(ui, &mut self.s.capitalize));
        }
        let (label, hint) = (t("Remove the space before , . ! ?"), t("«привет , как» becomes «привет, как»"));
        if p.row(ui, &[label, hint]) {
            setting_row(ui, Icon::Space, label, Some(hint), |ui| toggle(ui, &mut self.s.fix_space));
        }
        let (label, hint) = (t("Fix accidental CapsLock"), t("пРИВЕТ becomes Привет and CapsLock turns off"));
        if p.row(ui, &[label, hint, "caps"]) {
            setting_row(ui, Icon::CapsLock, label, Some(hint), |ui| toggle(ui, &mut self.s.fix_caps));
        }
    }

    fn spelling_module(&mut self, ui: &mut egui::Ui, p: &mut Page) {
        p.begin(Section::Spelling);
        let (label, hint) = (
            t("Module «Spelling»"),
            t("Fixes typos and common mistakes with built-in dictionaries of every word form: «првиет» becomes «привет», «вообщем» becomes «в общем». Words of the dictionary, names and slang are left alone; only when it is at least 85 % sure."),
        );
        if p.row(ui, &[label, hint, "typo"]) {
            module_row(ui, Icon::SpellCheck, label, hint, Some(("првиет", "привет")), &mut self.s.module_spelling);
        }
        if !self.s.module_spelling {
            return;
        }
        let (label, hint) = (t("Learn my words"), t("Words you type often (names, terms, slang) are never fixed and win among several fixes. Only encrypted fingerprints of words are kept on this computer, never the text; nothing is learned in password fields."));
        if p.row(ui, &[label, hint, "dictionary", "privacy"]) {
            setting_row(ui, Icon::Learn, label, Some(hint), |ui| {
                ui.horizontal(|ui| {
                    if ui.small_button(t("Forget my words")).clicked() {
                        sys::clear_words();
                    }
                    toggle(ui, &mut self.s.learn_words);
                });
            });
        }
        let note = t("Backspace right after a fix brings the word back; undo the same word twice and it is never fixed again (see «Words»).");
        if p.row(ui, &[note]) {
            ui.add_space(4.0);
            ui.label(RichText::new(note).small().weak());
        }
    }

    fn hotkeys(&mut self, ui: &mut egui::Ui, p: &mut Page) {
        p.begin(Section::Hotkeys);
        for (i, key) in HOTKEYS.iter().enumerate() {
            let label = t(key);
            let current = hotkey_mut(&mut self.s, i).to_string();
            if !p.row(ui, &[label, &current]) {
                continue;
            }
            let hint = (i == 0).then(|| t("Press again to undo"));
            let mut start = false;
            let mut clear = false;
            setting_row(ui, HOTKEY_ICONS[i], label, hint, |ui| {
                if self.recording == Some(i) {
                    let text =
                        if self.rec_error { t("This key can't be used, try another") } else { t("Press keys…") };
                    let b = egui::Button::new(RichText::new(text).color(ui.visuals().selection.stroke.color))
                        .selected(true)
                        .min_size(egui::vec2(170.0, 0.0));
                    ui.add(b).on_hover_text(t("Esc: cancel, Backspace: no hotkey"));
                } else {
                    let hk = *hotkey_mut(&mut self.s, i);
                    if hk.vk != 0 && ui.small_button("×").on_hover_text(t("No hotkey")).clicked() {
                        clear = true;
                    }
                    let text = if hk.vk == 0 { t("None").to_string() } else { hk.to_string() };
                    let b = egui::Button::new(RichText::new(text).monospace()).min_size(egui::vec2(170.0, 0.0));
                    start = ui.add(b).on_hover_text(t("Click and press the key combination")).clicked();
                }
            });
            if clear {
                *hotkey_mut(&mut self.s, i) = Hotkey::NONE;
            }
            if start {
                self.stop_recording();
                self.start_recording(i);
            }
        }
        if self.conflict() && p.header_drawn {
            ui.colored_label(RED, t("Two commands are assigned to the same key combination."));
        }

        let (label, hint) = (t("Double Shift fixes the last word"), t("Handy on laptops without the Pause key"));
        if p.row(ui, &[label, hint]) {
            setting_row(ui, Icon::DoubleShift, label, Some(hint), |ui| toggle(ui, &mut self.s.double_shift));
        }

        let (label, hint) = (t("Restore default keys"), t("Ctrl+Pause works too (Windows calls it Break)."));
        if p.row(ui, &[label, hint]) {
            setting_row(ui, Icon::Reset, label, Some(hint), |ui| {
                if ui.button(t("Reset")).clicked() {
                    let d = Settings::default();
                    self.s.hotkey_convert_word = d.hotkey_convert_word;
                    self.s.hotkey_convert_selection = d.hotkey_convert_selection;
                    self.s.hotkey_toggle_auto = d.hotkey_toggle_auto;
                    self.s.double_shift = d.double_shift;
                }
            });
        }
    }

    fn programs(&mut self, ui: &mut egui::Ui, p: &mut Page) {
        p.begin(Section::Programs);
        let (label, hint) = (
            t("Do nothing in password fields"),
            t("Nothing is fixed or remembered while you type a password (also in browsers)"),
        );
        if p.row(ui, &[label, hint]) {
            setting_row(ui, Icon::Lock, label, Some(hint), |ui| toggle(ui, &mut self.s.skip_passwords));
            ui.add_space(6.0);
        }
        let rules = self.s.app_rules();
        let label = t("Program rules");
        let hint = t("How OpenSwitch works in these programs. Everywhere else — as usual.");
        let mut texts: Vec<&str> = vec![label, hint];
        texts.extend(AppRule::LISTED.iter().flat_map(|&r| [rule_label(r), rule_hint(r)]));
        texts.extend(rules.iter().map(|(n, _)| n.as_str()));
        if !p.row(ui, &texts) {
            return;
        }
        let mut changes: Vec<(String, AppRule)> = Vec::new();
        block(ui, Icon::Rules, label, &[hint], |ui| {
            for r in AppRule::LISTED {
                ui.horizontal_wrapped(|ui| {
                    icons::show(ui, rule_icon(r), 15.0, accent(ui));
                    ui.label(RichText::new(rule_label(r)).small());
                    ui.label(RichText::new(rule_hint(r)).small().weak());
                });
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let mut picked: Option<String> = None;
                egui::ComboBox::from_id_salt("running")
                    .selected_text(t("Choose from open windows…"))
                    .width(230.0)
                    .show_ui(ui, |ui| {
                        for e in &self.running {
                            if self.s.app_rule(e) == AppRule::Normal && ui.selectable_label(false, e).clicked() {
                                picked = Some(e.clone());
                            }
                        }
                    });
                if ui.small_button("⟳").on_hover_text(t("Update window list")).clicked() {
                    self.running = sys::window_exes();
                }
                if let Some(name) = picked {
                    add_exe(&mut self.s, &name);
                }
                ui.label(RichText::new(t("or")).weak());
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.new_exe).hint_text(t("e.g. code.exe")).desired_width(130.0),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button(t("Add")).clicked() || enter {
                    add_exe(&mut self.s, &self.new_exe);
                    self.new_exe.clear();
                }
            });
            ui.add_space(4.0);
            let shown: Vec<&(String, AppRule)> = rules
                .iter()
                .filter(|(n, _)| p.all || !p.filtering() || p.hit(n) || p.hit(label) || p.hit(hint))
                .collect();
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if shown.is_empty() {
                    ui.label(RichText::new(t("List is empty")).weak());
                }
                egui::Grid::new("app_rules").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
                    for (name, rule) in shown {
                        ui.label(name);
                        let mut r = *rule;
                        egui::ComboBox::from_id_salt(name.as_str()).selected_text(rule_label(r)).width(200.0).show_ui(
                            ui,
                            |ui| {
                                for x in AppRule::LISTED {
                                    ui.selectable_value(&mut r, x, rule_label(x)).on_hover_text(rule_hint(x));
                                }
                            },
                        );
                        if r != *rule {
                            changes.push((name.clone(), r));
                        }
                        if ui.small_button("×").on_hover_text(t("Remove")).clicked() {
                            changes.push((name.clone(), AppRule::Normal));
                        }
                        ui.end_row();
                    }
                });
            });
        });
        for (name, rule) in changes {
            self.s.set_app_rule(&name, rule);
        }
    }

    fn words(&mut self, ui: &mut egui::Ui, p: &mut Page) {
        p.begin(Section::Words);
        let (label, hint) =
            (t("Learn from my fixes"), t("A word you fixed by hand with a hotkey is fixed automatically next time"));
        if p.row(ui, &[label, hint]) {
            setting_row(ui, Icon::Learn, label, Some(hint), |ui| toggle(ui, &mut self.s.learn_manual));
        }
        self.recent_fixes(ui, p);
        word_list(
            ui,
            p,
            Icon::Ban,
            t("Never fix"),
            &[
                t("These words are never fixed automatically. Write them the way you type them (e.g. «ctx» or «git»)."),
                t("A word is added here by itself when you undo its automatic fix."),
            ],
            &mut self.words,
            &mut self.new_word,
        );
        word_list(
            ui,
            p,
            Icon::Checks,
            t("Always fix"),
            &[
                t("These words are always fixed. Write them the way you type them by mistake (e.g. «ghbdtn»)."),
                t("Words you fixed by hand get here by themselves."),
            ],
            &mut self.always,
            &mut self.new_always,
        );
    }

    fn recent_fixes(&mut self, ui: &mut egui::Ui, p: &mut Page) {
        let label = t("Recent fixes");
        let hint = t("Kept only in memory while OpenSwitch runs, never written to disk.");
        let mut texts = vec![label, hint, "history"];
        texts.extend(self.recent.iter().flat_map(|f| [f.before.as_str(), f.after.as_str()]));
        if !p.row(ui, &texts) {
            return;
        }
        let mut never: Option<String> = None;
        block(ui, Icon::History, label, &[hint], |ui| {
            if !self.recent.is_empty() && ui.small_button(t("Clear")).clicked() {
                sys::clear_history();
                self.recent.clear();
            }
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.recent.is_empty() {
                    ui.label(RichText::new(t("No fixes yet")).weak());
                }
                egui::Grid::new("recent").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                    for f in &self.recent {
                        ui.label(format!("{}  →  {}", f.before, f.after));
                        if self.words.contains(&f.typed) {
                            ui.label(RichText::new(t("✓ never fixed")).small().weak());
                        } else if ui.small_button(t("Never fix")).clicked() {
                            never = Some(f.typed.clone());
                        }
                        ui.end_row();
                    }
                });
            });
        });
        if let Some(word) = never {
            // An exception, and no longer a learned word.
            self.always.retain(|l| l.split_whitespace().next() != Some(word.as_str()));
            self.words.push(word);
            self.words.sort();
            self.words.dedup();
        }
        ui.add_space(6.0);
    }

    fn about(&mut self, ui: &mut egui::Ui, p: &mut Page) {
        p.begin(Section::About);
        let version = format!("OpenSwitch {}", env!("CARGO_PKG_VERSION"));
        let what = t("Free automatic keyboard layout switcher for Windows.");
        if p.row(ui, &[&version, what, t("License: GNU GPL v3.0 or later."), "github"]) {
            block(ui, Icon::Info, &version, &[what], |ui| {
                ui.label(RichText::new(t("• Works offline; what you type never leaves the computer. Only the update check, if you turn it on, asks GitHub for the latest version number.")).weak());
                ui.label(RichText::new(t("• Dictionaries: the wordfreq project (CC BY-SA 4.0).")).weak());
                ui.label(RichText::new(t("• Icons: Lucide (ISC license).")).weak());
                ui.label(RichText::new(t("License: GNU GPL v3.0 or later.")).weak());
                ui.hyperlink_to(t("Source code on GitHub"), "https://github.com/DezFix/OpenSwitch");
            });
        }

        let (label, hint) =
            (t("Thank the author"), t("OpenSwitch is free and has no ads. You can support it on Ko-fi"));
        if p.row(ui, &[label, hint, "ko-fi", "donate", "support"]) {
            setting_row(ui, Icon::Heart, label, Some(hint), |ui| {
                if ui.button("Ko-fi").on_hover_text(KO_FI).clicked() {
                    sys::open_url(KO_FI);
                }
            });
        }

        let (label, hint) = (t("First-run guide"), t("How to use OpenSwitch and which modules to turn on"));
        if p.row(ui, &[label, hint, "guide", "help"]) {
            setting_row(ui, Icon::Help, label, Some(hint), |ui| {
                if ui.button(t("Show")).clicked() {
                    sys::spawn_self(&["--setup"]);
                }
            });
        }

        let (label, hint) = (t("Program files"), t("Settings, exception words and the log for bug reports"));
        if p.row(ui, &[label, hint, "log", "settings.ini"]) {
            setting_row(ui, Icon::Folder, label, Some(hint), |ui| {
                if ui.button(t("Log")).clicked() {
                    sys::open_path(&logging::log_dir());
                }
                if ui.button(t("Settings")).clicked() {
                    sys::open_path(&sys::data_dir());
                }
            });
        }

        let (label, hint) = (
            t("Check for new versions"),
            t("Once a day OpenSwitch asks GitHub for the number of the latest version. Nothing else is sent, and nothing is downloaded by itself."),
        );
        if p.row(ui, &[label, hint, "update", "github"]) {
            setting_row(ui, Icon::Refresh, label, Some(hint), |ui| {
                toggle(ui, &mut self.s.check_updates);
                if self.update_job.is_some() {
                    ui.spinner();
                } else if ui.button(t("Check now")).clicked() {
                    self.update_job = Some(std::thread::spawn(crate::updates::check_now));
                }
            });
            if let Some(job) = self.update_job.take_if(|j| j.is_finished()) {
                self.update_result = job.join().ok();
            } else if self.update_job.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            }
            match &self.update_result {
                Some(crate::updates::Check::Newer(tag)) => {
                    let text = i18n::f("Version {} is available", &[&tag.trim_start_matches('v')]);
                    ui.horizontal(|ui| {
                        ui.colored_label(GREEN, text);
                        if ui.button(t("Open the download page")).clicked() {
                            sys::open_url(&openswitch::update::release_page(tag));
                        }
                    });
                }
                Some(crate::updates::Check::Latest) => {
                    ui.label(RichText::new(t("You have the latest version")).small().weak());
                }
                Some(crate::updates::Check::Failed(e)) => {
                    ui.colored_label(RED, i18n::f("Could not check: {}", &[e]));
                }
                None => {}
            }
        }

        let (label, hint) =
            (t("Move to another computer"), t("Settings, exception words and learned words in one file"));
        if p.row(ui, &[label, hint, "export", "import", "backup"]) {
            setting_row(ui, Icon::Package, label, Some(hint), |ui| {
                if ui.button(t("Import…")).clicked() {
                    if let Some(path) = sys::file_dialog(false) {
                        self.status = Some(match sys::import_settings(&path) {
                            Ok(w) if w.is_empty() => (t("Settings imported").into(), true, Instant::now()),
                            Ok(w) => (i18n::f("Errors in settings.ini:\n{}", &[&w.join("\n")]), false, Instant::now()),
                            Err(e) => (e, false, Instant::now()),
                        });
                        self.reload_from_disk();
                        self.tray_running = sys::notify_reload();
                    }
                }
                if ui.button(t("Export…")).clicked() {
                    if let Some(path) = sys::file_dialog(true) {
                        self.status = Some(match sys::export_settings(&path) {
                            Ok(()) => (t("Settings exported").into(), true, Instant::now()),
                            Err(e) => (i18n::f("Could not save: {}", &[&e]), false, Instant::now()),
                        });
                    }
                }
            });
        }

        let (label, hint) = (t("Reset settings"), t("Exception words are kept"));
        if p.row(ui, &[label, hint]) {
            setting_row(ui, Icon::Reset, label, Some(hint), |ui| {
                let armed = self.confirm_reset.is_some_and(|at| at.elapsed() < Duration::from_secs(4));
                let text = if armed { t("Click again to reset") } else { t("Reset") };
                let b = egui::Button::new(if armed { RichText::new(text).color(RED) } else { RichText::new(text) });
                if ui.add(b).clicked() {
                    if armed {
                        // Tied to this computer, not preferences (the administrator task exists).
                        self.s = Settings {
                            run_as_admin: self.s.run_as_admin,
                            setup_done: self.s.setup_done,
                            ..Settings::default()
                        };
                        self.confirm_reset = None;
                    } else {
                        self.confirm_reset = Some(Instant::now());
                        ui.ctx().request_repaint_after(Duration::from_secs(4));
                    }
                }
            });
        }
    }

    // ---------------------------------------------------------------- frame

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        let search = egui::TextEdit::singleline(&mut self.search)
            .hint_text(format!("🔍 {}", t("Search")))
            .desired_width(f32::INFINITY);
        let r = ui.add(search);
        if r.changed() {
            self.jump = None;
        }
        if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.search.clear();
        }
        ui.add_space(10.0);
        for sec in Section::ALL {
            let shown = self.visible.contains(&sec);
            let r = ui.add_enabled_ui(shown, |ui| nav_item(ui, sec, self.active == sec && shown)).inner;
            if r.clicked() {
                self.active = sec;
                self.jump = Some((sec, Instant::now()));
            }
        }
        if self.visible.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(t("Nothing found")).weak());
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                icons::show(ui, Icon::Heart, 16.0, RED);
                if ui.link(RichText::new(t("Thank the author")).small()).on_hover_text(KO_FI).clicked() {
                    sys::open_url(KO_FI);
                }
            });
            if let Some((msg, ok, at)) = &self.status {
                let ttl = if *ok { 3 } else { 10 };
                if at.elapsed() < Duration::from_secs(ttl) {
                    ui.add(egui::Label::new(RichText::new(msg).small().color(if *ok { GREEN } else { RED })).wrap());
                    ui.ctx().request_repaint_after(Duration::from_millis(500));
                }
            }
        });
    }

    fn page(&mut self, ui: &mut egui::Ui) {
        if !self.tray_running {
            egui::Frame::new()
                .fill(ui.visuals().warn_fg_color.gamma_multiply(0.12))
                .inner_margin(10.0)
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(t("OpenSwitch is not running, so these settings don't work yet."));
                        if ui.button(t("Run OpenSwitch")).clicked() {
                            sys::spawn_self(&[]);
                            self.tray_checked = Instant::now() - Duration::from_secs(5);
                        }
                    });
                });
            ui.add_space(6.0);
        }

        let jump = self.jump.filter(|(_, at)| at.elapsed() < Duration::from_millis(JUMP_MS));
        let mut p = Page {
            query: self.search.trim().to_lowercase(),
            section: Section::General,
            all: false,
            header_drawn: false,
            tops: Vec::new(),
            // Scroll only in the frame after the click.
            jump: jump.filter(|(_, at)| at.elapsed() < Duration::from_millis(50)).map(|(s, _)| s),
        };
        let out = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            self.general(ui, &mut p);
            self.layout_module(ui, &mut p);
            self.text_module(ui, &mut p);
            self.spelling_module(ui, &mut p);
            self.hotkeys(ui, &mut p);
            self.programs(ui, &mut p);
            self.words(ui, &mut p);
            self.about(ui, &mut p);
            // Room at the end so the last section can scroll up to the top too.
            if let Some((_, top)) = p.tops.last() {
                let last = ui.min_rect().bottom() - top;
                ui.add_space((ui.clip_rect().height() - last - 20.0).max(0.0));
            }
        });
        if jump.is_some() {
            ui.ctx().request_repaint();
        }

        self.visible = p.tops.iter().map(|(s, _)| *s).collect();
        // The menu follows the scroll position: the last section whose header is in the upper
        // third of the view (or above it) is the current one.
        let top = out.inner_rect.top() + out.inner_rect.height() / 3.0;
        let current = p.tops.iter().take_while(|(_, y)| *y <= top).last().or(p.tops.first()).map(|(s, _)| *s);
        match (jump, current) {
            (Some((s, _)), _) => self.active = s,
            (None, Some(s)) => self.active = s,
            _ => {}
        }
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let lang = i18n::resolve(&self.s.language);
        if lang != i18n::current() {
            i18n::set(lang);
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t("OpenSwitch — Settings").into()));
        }

        // Back in the window: pick up changes made meanwhile (tray menu, hand edits).
        let focused = ctx.input(|i| i.focused);
        if focused && !self.window_focused {
            if !self.dirty() {
                self.reload_from_disk();
            }
            self.running = sys::window_exes();
            self.layout_codes = sys::layout_codes();
        }
        if !focused && self.window_focused {
            self.stop_recording();
        }
        self.window_focused = focused;
        if self.tray_checked.elapsed() > Duration::from_secs(2) {
            self.tray_checked = Instant::now();
            self.tray_running = !sys::tray_window().is_null();
            // The tray app changed a file while this window is in front (a hotkey, a learned
            // word from "Try it here"): saving the old state would undo that.
            let busy = self.recording.is_some() || self.admin_job.is_some();
            if !busy && !self.dirty() && self.files_stamp != sys::files_stamp() {
                self.reload_from_disk();
            }
        }
        ctx.request_repaint_after(Duration::from_secs(2));

        if self.theme_shown != self.s.theme {
            apply_theme(&ctx, &self.s.theme);
            self.theme_shown = self.s.theme.clone();
        }
        if self.recent_read.elapsed() > Duration::from_secs(1) {
            self.recent_read = Instant::now();
            self.recent = crate::history::read();
        }
        if self.scroll_to_layouts > 0 {
            // The first frames only measure the page.
            self.scroll_to_layouts -= 1;
            if self.scroll_to_layouts == 0 {
                self.jump = Some((Section::Layout, Instant::now()));
            }
            ctx.request_repaint();
        }
        self.poll_recording(&ctx);
        self.poll_admin(&ctx);

        egui::Panel::left("nav").exact_size(SIDEBAR_WIDTH).resizable(false).show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().show(ui, |ui| self.page(ui));

        // Apply changes right away, but not in the middle of dragging a slider.
        let busy = ctx.input(|i| i.pointer.any_down()) || self.recording.is_some() || self.admin_job.is_some();
        if !busy && self.dirty() {
            if self.conflict() {
                if self.status.as_ref().is_none_or(|(_, ok, _)| *ok) {
                    self.status =
                        Some((t("Not saved: two commands have the same keys.").into(), false, Instant::now()));
                }
            } else {
                self.save();
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_recording();
        if self.ask_layouts && self.s.layout_pair == LayoutPair::Unset {
            // Closed without choosing: do not ask again.
            sys::save_setting("layout_pair", "all");
        }
    }
}

// ---------------------------------------------------------------- widgets

/// Colour of the icons.
fn accent(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(0x6C, 0xB2, 0xF7)
    } else {
        Color32::from_rgb(0x1F, 0x6F, 0xC4)
    }
}

/// The frame every setting sits in.
fn card(ui: &egui::Ui) -> egui::Frame {
    let v = ui.visuals();
    let fill = if v.dark_mode { Color32::from_gray(0x25) } else { Color32::WHITE };
    egui::Frame::new()
        .fill(fill)
        .stroke(v.widgets.noninteractive.bg_stroke)
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(12, 9))
}

/// An icon on a tinted square.
fn tile(ui: &mut egui::Ui, icon: Icon) {
    let color = if ui.is_enabled() { accent(ui) } else { ui.visuals().weak_text_color() };
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(34.0), Sense::hover());
    ui.painter().rect_filled(rect, 8.0, color.gamma_multiply(0.14));
    icons::paint(ui.painter(), icon, rect.shrink(7.5), color);
}

/// The first sentence of a hint: the rest is shown when the mouse is over the setting.
fn first_sentence(hint: &str) -> &str {
    let end = hint
        .match_indices(". ")
        .map(|(i, _)| i)
        .find(|&i| hint[..i].ends_with(|c: char| c.is_alphanumeric() || c == '»'));
    end.map_or(hint, |i| &hint[..i])
}

/// Icon, label and hint of a setting (the left side of a card).
fn caption(ui: &mut egui::Ui, icon: Icon, label: RichText, hint: Option<&str>) {
    ui.horizontal_top(|ui| {
        tile(ui, icon);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let Some(hint) = hint else {
                ui.add_space(7.0);
                ui.label(label);
                return;
            };
            let short = first_sentence(hint);
            let a = ui.label(label);
            let b = ui.label(RichText::new(short).small().weak());
            if short.len() < hint.len() {
                b.on_hover_text(hint);
                let mark =
                    Rect::from_center_size(a.rect.right_center() + egui::vec2(12.0, 1.0), egui::Vec2::splat(13.0));
                icons::paint(ui.painter(), Icon::Info, mark, ui.visuals().weak_text_color());
                ui.interact(mark.expand(3.0), a.id.with("more"), Sense::hover()).on_hover_text(hint);
                a.on_hover_text(hint);
            }
        });
    });
}

/// A setting: icon, label (and a small hint under it) on the left, the control on the right.
pub(crate) fn setting_row<R>(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    hint: Option<&str>,
    control: impl FnOnce(&mut egui::Ui) -> R,
) {
    card(ui).show(ui, |ui| {
        egui::Sides::new().height(34.0).shrink_left().wrap().show(
            ui,
            |ui| caption(ui, icon, RichText::new(label), hint),
            control,
        );
    });
}

/// A setting that needs the whole width: the caption, then `body` under it.
pub(crate) fn block(ui: &mut egui::Ui, icon: Icon, label: &str, hints: &[&str], body: impl FnOnce(&mut egui::Ui)) {
    card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        caption(ui, icon, RichText::new(label), hints.first().copied());
        for h in hints.iter().skip(1) {
            ui.label(RichText::new(*h).small().weak());
        }
        ui.add_space(4.0);
        body(ui);
    });
}

/// The on/off row of a module: bigger, with an example of what it fixes.
pub(crate) fn module_row(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    hint: &str,
    example: Option<(&str, &str)>,
    on: &mut bool,
) {
    card(ui).show(ui, |ui| {
        egui::Sides::new().height(40.0).shrink_left().wrap().show(
            ui,
            |ui| caption(ui, icon, RichText::new(label).strong().size(15.5), Some(hint)),
            |ui| toggle(ui, on),
        );
        if let Some((before, after)) = example {
            ui.horizontal(|ui| {
                ui.add_space(46.0);
                ui.label(RichText::new(before).strikethrough().color(RED));
                icons::show(ui, Icon::ArrowRight, 14.0, ui.visuals().weak_text_color());
                ui.label(RichText::new(after).strong().color(GREEN));
            });
        }
    });
}

/// An item of the menu on the left.
fn nav_item(ui: &mut egui::Ui, sec: Section, active: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, active, sec.title()));
    let v = ui.visuals();
    if active || r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, 8.0, accent(ui).gamma_multiply(if active { 0.18 } else { 0.08 }));
    }
    let (icon, text) = match (enabled, active) {
        (false, _) => (v.weak_text_color(), v.weak_text_color()),
        (true, true) => (accent(ui), v.strong_text_color()),
        (true, false) => (v.text_color(), v.text_color()),
    };
    let square = Rect::from_center_size(rect.left_center() + egui::vec2(19.0, 0.0), egui::Vec2::splat(18.0));
    icons::paint(ui.painter(), sec.icon(), square, icon);
    let at = rect.left_center() + egui::vec2(37.0, 0.0);
    ui.painter().text(at, egui::Align2::LEFT_CENTER, sec.title(), egui::FontId::proportional(15.0), text);
    r
}

fn pair_hint() -> &'static str {
    t("Only the two chosen layouts are used. If Windows turns on another one, OpenSwitch goes back to the pair. To type in another layout for a while, turn automatic fixes off with a click on the tray icon.")
}

/// What is picked in the two lists while the pair is not chosen yet.
pub(crate) type PairPick = [Option<&'static str>; 2];

/// Choose two of the installed layouts, or all of them.
pub(crate) fn pair_block(ui: &mut egui::Ui, s: &mut Settings, codes: &[&'static str], pick: &mut PairPick) {
    let label = t("Switch between");
    if codes.len() < 2 {
        block(ui, Icon::Swap, label, &[], |ui| {
            ui.colored_label(
                RED,
                t("Windows has fewer than two layouts OpenSwitch knows (English, Russian, Ukrainian, Belarusian). Add one in Windows settings → Time and language → Language."),
            );
        });
        return;
    }
    if codes.len() == 2 {
        block(ui, Icon::Swap, label, &[], |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(layout_name(codes[0])).strong());
                icons::show(ui, Icon::Swap, 16.0, accent(ui));
                ui.label(RichText::new(layout_name(codes[1])).strong());
            });
        });
        return;
    }
    let installed = |c: &str| codes.iter().copied().find(|x| *x == c);
    if let LayoutPair::Only(a, b) = &s.layout_pair {
        *pick = [installed(a), installed(b)];
    } else {
        *pick = pick.map(|c| c.and_then(installed));
        if *pick == [None, None] {
            pick[0] = installed("EN");
        }
    }
    let before = *pick;
    let mut all = s.layout_pair == LayoutPair::All;
    let hint = if all {
        t("Turn a layout off and words are never switched to it automatically (Pause still can).")
    } else {
        pair_hint()
    };
    block(ui, Icon::Swap, label, &[hint], |ui| {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut all, false, t("Two layouts"));
            ui.selectable_value(&mut all, true, t("All layouts"));
        });
        if all {
            return;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (i, chosen) in pick.iter_mut().enumerate() {
                if i == 1 {
                    icons::show(ui, Icon::Swap, 18.0, accent(ui));
                }
                let text = chosen.map_or_else(|| t("Choose…").to_string(), layout_name);
                egui::ComboBox::from_id_salt(("pair", i)).selected_text(text).width(170.0).show_ui(ui, |ui| {
                    for &c in codes {
                        ui.selectable_value(chosen, Some(c), layout_name(c));
                    }
                });
            }
        });
        if pick[0].is_some() && pick[0] == pick[1] {
            // The same layout in both lists: the other one takes the old value.
            let changed = usize::from(before[1] != pick[1]);
            pick[1 - changed] = before[changed];
        }
        if let [Some(_), Some(_)] = pick {
            let rest: Vec<String> =
                codes.iter().filter(|c| !pick.contains(&Some(**c))).map(|c| layout_name(c)).collect();
            ui.label(RichText::new(i18n::f("Not used: {}", &[&rest.join(", ")])).small().weak());
        } else {
            ui.colored_label(accent(ui), t("Choose the two layouts you type in. Until then all of them are used."));
        }
    });
    s.layout_pair = match (all, *pick) {
        (true, _) => LayoutPair::All,
        (false, [Some(a), Some(b)]) => LayoutPair::Only(a.into(), b.into()),
        (false, _) => LayoutPair::Unset,
    };
}

fn theme_label(theme: &str) -> String {
    match theme {
        "light" => t("Light").into(),
        "dark" => t("Dark").into(),
        _ => t("System").into(),
    }
}

/// Light, dark or like Windows (`theme` from settings.ini).
pub(crate) fn apply_theme(ctx: &egui::Context, theme: &str) {
    ctx.set_theme(match theme {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    });
}

/// On/off switch.
pub(crate) fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut r) = ui.allocate_exact_size(egui::vec2(38.0, 21.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, ""));
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(r.id, *on);
        let v = ui.style().interact_selectable(&r, *on);
        let radius = rect.height() / 2.0;
        let fill = if *on { Color32::from_rgb(0x2A, 0x7D, 0xD1) } else { ui.visuals().widgets.inactive.bg_fill };
        ui.painter().rect(rect, radius, fill, v.bg_stroke, egui::StrokeKind::Inside);
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let knob = if *on { Color32::WHITE } else { v.fg_stroke.color };
        ui.painter().circle_filled(egui::pos2(x, rect.center().y), radius - 3.5, knob);
    }
    r
}

/// A word list block: title, hints, an input to add words and the chips.
fn word_list(
    ui: &mut egui::Ui,
    p: &mut Page,
    icon: Icon,
    label: &str,
    hints: &[&str],
    words: &mut Vec<String>,
    new_word: &mut String,
) {
    let mut texts: Vec<&str> = vec![label];
    texts.extend(hints);
    texts.extend(words.iter().map(|s| s.as_str()));
    if !p.row(ui, &texts) {
        return;
    }
    let filter = |w: &String| p.all || !p.filtering() || p.hit(label) || hints.iter().any(|h| p.hit(h)) || p.hit(w);
    block(ui, icon, label, hints, |ui| {
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(new_word).hint_text(t("new word")).desired_width(180.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button(t("Add")).clicked() || enter {
                let wd = new_word.trim().to_lowercase();
                if !wd.is_empty() && !words.contains(&wd) {
                    words.push(wd);
                    words.sort();
                }
                new_word.clear();
            }
        });
        ui.add_space(4.0);
        let shown: Vec<&String> = words.iter().filter(|w| filter(w)).collect();
        if let Some(remove) = removable_list(ui, &shown, t("No words yet")) {
            words.retain(|w| *w != remove);
        }
    });
}

/// Items as compact chips with a remove cross, wrapped over lines (no inner scrolling: the
/// page itself scrolls). Returns the item to remove.
fn removable_list(ui: &mut egui::Ui, items: &[&String], empty: &str) -> Option<String> {
    let mut remove = None;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if items.is_empty() {
            ui.label(RichText::new(empty).weak());
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for item in items {
                // learned words carry the target layout: "ghbdsn UA" -> "ghbdsn → UA"
                let text = format!("{}  ×", item.replacen(' ', " → ", 1));
                let chip = egui::Button::new(text).corner_radius(10.0);
                if ui.add(chip).on_hover_text(t("Remove")).clicked() {
                    remove = Some((*item).clone());
                }
            }
        });
    });
    remove
}

fn load_words() -> Vec<String> {
    sorted(sys::load_exceptions())
}

fn sorted(set: std::collections::HashSet<String>) -> Vec<String> {
    let mut words: Vec<String> = set.into_iter().collect();
    words.sort();
    words
}

fn key_down(vk: u8) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

fn is_mouse_or_modifier(vk: u8) -> bool {
    matches!(vk, 0x01 | 0x02 | 0x04..=0x06 | 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

/// "Ukrainian (UA)" for a layout code.
pub(crate) fn layout_name(code: &str) -> String {
    let name = match code {
        "EN" => t("English"),
        "RU" => t("Russian"),
        "UA" => t("Ukrainian"),
        "BY" => t("Belarusian"),
        _ => code,
    };
    format!("{name} ({code})")
}

fn language_label(setting: &str) -> String {
    let name = i18n::resolve(setting).native();
    if setting.eq_ignore_ascii_case("system") {
        format!("{} ({name})", t("System"))
    } else {
        name.to_string()
    }
}

fn add_exe(s: &mut Settings, name: &str) {
    let mut n = name.trim().to_lowercase();
    if n.is_empty() {
        return;
    }
    if !n.ends_with(".exe") {
        n.push_str(".exe");
    }
    if s.app_rule(&n) == AppRule::Normal {
        s.set_app_rule(&n, AppRule::Manual);
    }
}

fn rule_label(r: AppRule) -> &'static str {
    match r {
        AppRule::Normal => t("As usual"),
        AppRule::Manual => t("Only by hotkey"),
        AppRule::English => t("Start with English"),
        AppRule::Remember => t("Remember the layout"),
        AppRule::Off => t("Off completely"),
    }
}

fn rule_icon(r: AppRule) -> Icon {
    match r {
        AppRule::Normal => Icon::Zap,
        AppRule::Manual => Icon::Command,
        AppRule::English => Icon::Languages,
        AppRule::Remember => Icon::History,
        AppRule::Off => Icon::Ban,
    }
}

fn rule_hint(r: AppRule) -> &'static str {
    match r {
        AppRule::Normal => "",
        AppRule::Manual => t("no automatic fixes, hotkeys work (terminals, code editors)"),
        AppRule::English => t("the English layout each time you switch to the program"),
        AppRule::Remember => t("the layout you had when you left the program"),
        AppRule::Off => t("OpenSwitch does nothing, hotkeys too (games)"),
    }
}

/// Window icon: the application icon (assets/openswitch.svg) rendered at 64x64, raw RGBA.
pub(crate) fn app_icon() -> egui::IconData {
    const RGBA: &[u8] = include_bytes!("../assets/icon-64.rgba");
    egui::IconData { rgba: RGBA.to_vec(), width: 64, height: 64 }
}

pub(crate) fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    if let Ok(bytes) = std::fs::read(format!("{windir}\\Fonts\\segoeui.ttf")) {
        fonts.font_data.insert("segoe".into(), Arc::new(egui::FontData::from_owned(bytes)));
        if let Some(f) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            f.insert(0, "segoe".into());
        }
    }
    // Symbols fallback (arrows, crosses, the search glass) after the main font.
    for file in ["seguisym.ttf", "seguiemj.ttf"] {
        if let Ok(bytes) = std::fs::read(format!("{windir}\\Fonts\\{file}")) {
            fonts.font_data.insert(file.into(), Arc::new(egui::FontData::from_owned(bytes)));
            if let Some(f) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                let pos = f.iter().position(|s| s == "segoe").map_or(0, |i| i + 1);
                f.insert(pos, file.into());
            }
        }
    }
    ctx.set_fonts(fonts);
    // Both themes: `global_style_mut` changes only the one in use.
    ctx.all_styles_mut(|s| {
        use egui::{FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.5));
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(22.0));
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
    });
}

pub fn run() {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE};

    let (settings, _) = sys::load_settings();
    i18n::set(i18n::resolve(&settings.language));
    let title = t("OpenSwitch — Settings");
    unsafe {
        let _m = CreateMutexW(std::ptr::null(), 1, sys::w("Local\\OpenSwitch.Settings").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(std::ptr::null(), sys::w(title).as_ptr());
            if !h.is_null() {
                ShowWindow(h, SW_RESTORE);
                SetForegroundWindow(h);
            }
            return;
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([780.0, 580.0])
            .with_min_inner_size([620.0, 420.0])
            .with_icon(app_icon()),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        title,
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(SettingsApp::new()))
        }),
    ) {
        // Typically: no OpenGL 2+ (virtual machines, some RDP sessions, very old drivers).
        log::error!("settings window failed to start: {e}");
        let text = i18n::f(
            "Could not open the settings window:\n{}\n\nMost likely the video driver does not support OpenGL 2 (happens in virtual machines and over RDP).\nYou can edit the settings manually in the file:\n{}",
            &[&e, &sys::settings_path().display()],
        );
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                sys::w(&text).as_ptr(),
                sys::w(title).as_ptr(),
                windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
            );
        }
        sys::open_path(&sys::data_dir());
    }
}
