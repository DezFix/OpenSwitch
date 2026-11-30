// SPDX-License-Identifier: GPL-3.0-or-later
//! Rare words missing from every dictionary (examples/rare_words.txt: rare names, slang, new
//! words - and some misspellings): how many each variant changes, with examples.
//! cargo run --release --example eval_rare
use openswitch::detect::LangModel;
use openswitch::layout::{ukrainian_map, KeyMap, Lang, Language};
use openswitch::spelling::{correct_with, Tuning};

fn main() {
    let new = Tuning::default();
    let variants = [
        ("old", Tuning { lexicon: false, ..new }),
        ("new", new),
        ("gain", Tuning { min_gain: -100.0, ..new }),
        ("dbl", Tuning { double_no_gain: true, ..new }),
        ("end0", Tuning { ending: 0, ..new }),
        ("all", Tuning { min_gain: -100.0, ending: 0, max_rank: 60_000, ..new }),
    ];
    for (lang, l, map) in [
        ("en", Language::En, KeyMap::builtin(Lang::En)),
        ("ru", Language::Ru, KeyMap::builtin(Lang::Ru)),
        ("uk", Language::Uk, ukrainian_map()),
    ] {
        let m = LangModel::new(l);
        let words: Vec<&str> =
            include_str!("rare_words.txt").lines().filter_map(|l| l.strip_prefix(lang)?.strip_prefix(' ')).collect();
        for (name, t) in &variants {
            let changed: Vec<String> =
                words.iter().filter_map(|w| correct_with(&m, Some(&map), w, t).map(|f| format!("{w}->{f}"))).collect();
            println!(
                "{lang} {name:5} n={} changed={:.2}%  {}",
                words.len(),
                changed.len() as f64 * 100.0 / words.len() as f64,
                changed.iter().step_by((changed.len() / 15).max(1)).take(15).cloned().collect::<Vec<_>>().join(" ")
            );
        }
    }
}
