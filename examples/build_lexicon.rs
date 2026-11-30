// SPDX-License-Identifier: GPL-3.0-or-later
//! Builds data/<lang>.fst from the word lists of tools/gen_lexicon.py:
//! python tools/gen_lexicon.py && cargo run --release --example build_lexicon [ru en uk]
use openswitch::layout::Language;
use openswitch::lexicon::encode;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let langs = if args.is_empty() { vec!["ru".into(), "en".into(), "uk".into()] } else { args };
    for lang in langs {
        let language = match lang.as_str() {
            "ru" => Language::Ru,
            "uk" => Language::Uk,
            _ => Language::En,
        };
        let text =
            std::fs::read_to_string(format!("target/lexicon/{lang}.txt")).expect("run tools/gen_lexicon.py first");
        let mut keys: Vec<Vec<u8>> = text.lines().map(|w| encode(language, w).expect(w)).collect();
        keys.sort();
        keys.dedup();
        let mut b = fst::SetBuilder::memory();
        for k in &keys {
            b.insert(k).unwrap();
        }
        let bytes = b.into_inner().unwrap();
        std::fs::write(format!("data/{lang}.fst"), &bytes).unwrap();
        println!("{lang}: {} forms, {} bytes", keys.len(), bytes.len());
    }
}
