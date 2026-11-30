// SPDX-License-Identifier: GPL-3.0-or-later
//! Spelling on real-life mistakes (examples/real_spelling.txt):
//! cargo run --release --example eval_real        (VERBOSE=1 lists every word)
//!
//! For each language: how many real mistakes are fixed right, fixed to another word, left
//! alone; and how many correct words missing from the dictionaries (names, brands, slang)
//! are spoiled. nolex = without the full dictionary.
use openswitch::detect::LangModel;
use openswitch::layout::{ukrainian_map, KeyMap, Lang, Language};
use openswitch::spelling::{correct_with, explain, Tuning};

pub fn cases() -> Vec<(Language, String, Option<String>)> {
    let text = include_str!("real_spelling.txt");
    // HELD_OUT=1: only the mistakes that are not in the table
    let text = match std::env::var("HELD_OUT") {
        Ok(_) => text.split_once("# Held out").map_or("", |x| x.1),
        Err(_) => text,
    };
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut p = line.splitn(3, ' ');
        let lang = match p.next().unwrap() {
            "en" => Language::En,
            "ru" => Language::Ru,
            _ => Language::Uk,
        };
        let typo = p.next().unwrap().to_string();
        let fix = p.next().unwrap();
        out.push((lang, typo.clone(), if fix == "-" { None } else { Some(fix.to_string()) }));
    }
    out
}

fn main() {
    let verbose = std::env::var("VERBOSE").is_ok();
    let models = [LangModel::new(Language::En), LangModel::new(Language::Ru), LangModel::new(Language::Uk)];
    let maps = [KeyMap::builtin(Lang::En), KeyMap::builtin(Lang::Ru), ukrainian_map()];
    let new = Tuning::default();
    let old = Tuning { lexicon: false, ..new };
    println!("{:4} {:8} {:>6} {:>6} {:>6} {:>6}  {:>8}", "", "", "typos", "fixed", "wrong", "left", "spoiled");
    let mut variants = vec![("nolex", old), ("new", new)];
    if std::env::var("SWEEP").is_ok() {
        variants.push(("gain", Tuning { min_gain: -100.0, ..new }));
        variants.push(("dbl", Tuning { double_no_gain: true, ..new }));
        variants.push(("end0", Tuning { ending: 0, ..new }));
        variants.push(("60k", Tuning { max_rank: 60_000, ..new }));
        variants.push(("all", Tuning { min_gain: -100.0, ending: 0, max_rank: 60_000, ..new }));
    }
    for (name, tu) in variants {
        for (li, lname) in ["EN", "RU", "UK"].iter().enumerate() {
            let (mut n, mut ok, mut wrong, mut keep_n, mut spoiled) = (0, 0, 0, 0, 0);
            let mut lines = Vec::new();
            for (lang, typo, fix) in cases() {
                if lang as usize != li {
                    continue;
                }
                let got = correct_with(&models[li], Some(&maps[li]), &typo, &tu);
                let want = fix.clone().filter(|f| *f != typo);
                match &want {
                    Some(w) => {
                        n += 1;
                        match &got {
                            Some(g) if g == w => ok += 1,
                            Some(_) => wrong += 1,
                            None => {}
                        }
                    }
                    None => {
                        keep_n += 1;
                        if got.is_some() {
                            spoiled += 1;
                        }
                    }
                }
                if verbose && got != want {
                    let why = explain(&models[li], Some(&maps[li]), &typo, &tu).err().unwrap_or("");
                    lines.push(format!(
                        "{typo}->{}({}) [{why}]",
                        got.as_deref().unwrap_or("·"),
                        want.as_deref().unwrap_or("keep")
                    ));
                }
            }
            println!("{name:4} {lname:8} {n:6} {ok:6} {wrong:6} {:6}  {spoiled:4}/{keep_n}", n - ok - wrong);
            if verbose {
                println!("     {}", lines.join(" "));
            }
        }
    }
}
