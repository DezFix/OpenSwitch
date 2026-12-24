# Разработка

[English](DEVELOPMENT.md) · **Русский**

Нужен [Rust](https://rustup.rs). Инструментам для словарей и переводов нужен ещё Python 3.

## Проверки перед коммитом

```powershell
cargo fmt
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
python tools/check_i18n.py
```

Тесты работают и на Linux: движок и детектор не зависят от Windows. `tools/check_i18n.py` находит строки интерфейса без русского перевода.

## Проверка качества

| Команда | Что измеряет |
|---|---|
| `cargo run --release --example regress` | Быстрая проверка с порогами, её запускает CI |
| `cargo run --release --example eval -- <en.txt> <ru.txt>` | Определение раскладки на ваших списках слов |
| `cargo run --release --example eval_uk -- <en.txt> <ru.txt> <uk.txt>` | Определение раскладки с украинским словарём |
| `cargo run --release --example eval_cyr` | Русский против украинского |
| `cargo run --release --example eval_typo_layout` | Опечатка в слове, набранном не в той раскладке |
| `cargo run --release --example eval_spell` | Орфография: искусственные опечатки |
| `cargo run --release --example eval_real` | Орфография: настоящие ошибки, имена и сленг |
| `cargo run --release --example eval_rare` | Орфография: редкие слова не из словаря |

## Пересборка словарей

Частотные словари и триграммные таблицы:

```powershell
pip install wordfreq
python tools/gen_data.py
```

Полные словари форм слов (`data/*.fst`):

```powershell
python tools/gen_lexicon.py
cargo run --release --example build_lexicon
```

Частые ошибки лежат в `data/misspellings.txt`.

## Другие инструменты

| Файл | Для чего |
|---|---|
| `tools/gen_icons.py` | Собирает `.ico` из SVG |
| `tools/cross-build.sh` | Собирает exe для Windows на Linux |
| `tools/gen_manifests.py` | Манифесты для winget и Scoop, запускает CI |
| `installer/openswitch.iss` | Установщик, Inno Setup 6 |

Как выпустить новую версию, описано в [отдельном документе](RELEASING.ru.md).
