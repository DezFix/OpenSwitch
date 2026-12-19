// SPDX-License-Identifier: GPL-3.0-or-later
//! Russian against Ukrainian with EN+RU+UA installed, on the built-in dictionaries:
//!   cargo run --release --example eval_cyr
//! - words of one Cyrillic layout moved to the other one (must stay);
//! - words typed in English that end up in the wrong Cyrillic language, when the layout of the
//!   right one was used last.
use openswitch::detect::Detector;
use openswitch::layout::{en_ru_ua, Lang, Language};

fn main() {
    let (en, ru, uk) = (Lang(0), Lang(1), Lang(2));
    for sensitivity in [1.0, 1.4, 2.0] {
        let mut d = Detector::new();
        d.layouts = en_ru_ua();
        d.sensitivity = sensitivity;
        println!("sensitivity {sensitivity}");
        for (code, lang, own, other) in [("ru", Language::Ru, ru, uk), ("uk", Language::Uk, uk, ru)] {
            let frequent: Vec<&str> = d.model(lang).words().into_iter().take(20_000).collect();
            let rare: Vec<&str> = include_str!("rare_words.txt")
                .lines()
                .filter_map(|l| l.split_once(' ').filter(|x| x.0 == code).map(|x| x.1))
                .collect();
            d.layouts.recency = vec![0; 3];
            d.layouts.touch(own, 1);
            for (name, list) in [("frequent", &frequent), ("rare", &rare)] {
                let (mut n, mut moved, mut wrong, mut missed) = (0, vec![], vec![], vec![]);
                let mut turned = vec![];
                for w in list {
                    let Some(keys) = d.layouts.keys_for_text(w, own) else { continue };
                    n += 1;
                    let v = d.check(&keys, own);
                    if v.switch {
                        moved.push(format!("{w}>{}", v.alternative));
                    }
                    let v = d.check(&keys, en);
                    if v.switch && v.to == other {
                        wrong.push(format!("{w}>{}", v.alternative));
                    }
                    // the same, but the other layout was used last: a change of language
                    d.layouts.recency.swap(ru.index(), uk.index());
                    let v = d.check(&keys, en);
                    if v.switch && v.alternative != **w {
                        turned.push(format!("{w}>{}", v.alternative));
                    }
                    d.layouts.recency.swap(ru.index(), uk.index());
                    // typed in the other Cyrillic layout by mistake
                    let shown = d.layouts.render(&keys, other);
                    if shown != **w && !d.check(&keys, other).switch {
                        missed.push(shown);
                    }
                }
                println!("  {code} {name:8} n={n:5}");
                for (what, l) in [("moved", moved), ("EN->wrong", wrong), ("EN turned", turned), ("not fixed", missed)]
                {
                    let p = l.len() as f64 * 100.0 / n as f64;
                    println!("    {what:9} {p:6.2}%  {}", l.iter().take(25).cloned().collect::<Vec<_>>().join(" "));
                }
            }
        }
    }
}
