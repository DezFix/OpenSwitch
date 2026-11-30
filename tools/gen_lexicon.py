#!/usr/bin/env python3
"""Builds the full word lists for the spelling module (every form of every word).

Sources (all compatible with GPL-3.0-or-later; their notices are in data/LEXICON-LICENSES.txt):
  ru  Hunspell ru_RU by Alexander I. Lebedev, modified BSD licence (LibreOffice dictionaries)
  en  Hunspell en_US + en_AU + en_CA from SCOWL by Kevin Atkinson, permissive (MIT-like) licence
      (American and British spelling: color and colour, realize and realise)
  uk  Morfologik speller dictionary of the dict_uk project (BrUK team), LGPL 2.1 or later
      (morfologik-ukrainian-lt from Maven Central)

The sources are downloaded at fixed versions and checked by SHA-256. Hunspell dictionaries are
expanded with their affix rules, the Morfologik one is read from its automaton. Output: one
lower-case word per line (target/lexicon/<lang>.txt), which
`cargo run --release --example build_lexicon` turns into data/<lang>.fst.

Run:  python tools/gen_lexicon.py [ru en uk]
"""
import hashlib, io, os, re, sys, urllib.request, zipfile

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
OUT = os.path.join(ROOT, 'target', 'lexicon')
LO = 'https://raw.githubusercontent.com/LibreOffice/dictionaries/{rev}/{path}'
LO_REV = '79195b017e6d70151337856c59e7d13d311d6630'
SOURCES = {
    'ru': [('ru_RU.aff', LO, 'ru_RU/ru_RU.aff'), ('ru_RU.dic', LO, 'ru_RU/ru_RU.dic')],
    'en': [(f'{d}.{x}', LO, f'en/{d}.{x}') for d in ('en_US', 'en_AU', 'en_CA') for x in ('aff', 'dic')],
    'uk': [('uk.jar', 'https://repo1.maven.org/maven2/ua/net/nlp/morfologik-ukrainian-lt/6.8.6/'
            'morfologik-ukrainian-lt-6.8.6.jar', None)],
}
# A source that changed stops the build: update the pin only after checking the new version.
SHA256 = {
    'ru_RU.aff': '38ce7d4af78e211e9bafe4bf7e3d6a2c420591136cb738ec6648f8fdf6524cd7',
    'ru_RU.dic': 'f6047416a0204adbecf3a451b874ec8a97ee37e2cbc714466ef04d8dbcc0d6fc',
    'en_US.aff': 'e746c882dd6f303c2c46e7452804b9201115a6942cfeb15f18f8edf774d2e24e',
    'en_US.dic': 'f0b1a234bd178bdd01875b2a392a9647f888b8fe879f79c52aae62c2759b3647',
    'en_AU.aff': 'e746c882dd6f303c2c46e7452804b9201115a6942cfeb15f18f8edf774d2e24e',
    'en_AU.dic': 'aa07c46571f306b79fc1bc534357ed357af15687381b26f891ba66e8a2caed89',
    'en_CA.aff': 'e746c882dd6f303c2c46e7452804b9201115a6942cfeb15f18f8edf774d2e24e',
    'en_CA.dic': '53096689870246a78fa408b1e7a8c49bc140bd466a84a384cfb509445fff7173',
    'uk.jar': '4b8a06a731d12047dd91bfb3a63638f258b4477f1591e167fe0b286a4c22c645',
}
ALPHA = {
    'en': set("abcdefghijklmnopqrstuvwxyz'"),
    'ru': set('абвгдежзийклмнопрстуфхцчшщъыьэюя'),
    'uk': set("абвгґдеєжзиіїйклмнопрстуфхцчшщьюя'"),
}


def fetch(lang):
    os.makedirs(os.path.join(OUT, 'src'), exist_ok=True)
    files = {}
    for name, url, path in SOURCES[lang]:
        local = os.path.join(OUT, 'src', name)
        if not os.path.exists(local):
            u = url.format(rev=LO_REV, path=path) if path else url
            print('download', u)
            with urllib.request.urlopen(u) as r, open(local, 'wb') as f:
                f.write(r.read())
        data = open(local, 'rb').read()
        digest = hashlib.sha256(data).hexdigest()
        if name in SHA256 and SHA256[name] != digest:
            sys.exit(f'{name}: SHA-256 {digest} differs from the pinned one')
        print(f'  {name} {len(data)} bytes sha256 {digest}')
        files[name] = data
    return files


def norm(lang, w):
    w = w.lower().replace('’', "'").replace('ʼ', "'")
    if lang == 'ru':
        w = w.replace('ё', 'е')
    return w


# ---------------------------------------------------------------- Hunspell (.aff + .dic)

def parse_aff(text):
    rules = {}  # flag -> (kind, cross, [(strip, add, cond_regex)])
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        p = lines[i].split()
        i += 1
        if not p:
            continue
        if p[0] in ('SFX', 'PFX') and len(p) == 4 and p[3].isdigit():
            kind, flag, cross, n = p[0], p[1], p[2] == 'Y', int(p[3])
            entries = []
            for _ in range(n):
                q = lines[i].split()
                i += 1
                strip = '' if q[2] == '0' else q[2]
                add = q[3].split('/')[0]
                add = '' if add == '0' else add
                cond = q[4] if len(q) > 4 else '.'
                rx = re.compile(('^' + cond) if kind == 'PFX' else (cond + '$'))
                entries.append((strip, add, rx))
            rules[flag] = (kind, cross, entries)
    return rules


def expand_hunspell(aff, dic):
    rules = parse_aff(aff)
    out = set()
    for line in dic.splitlines()[1:]:
        line = line.split('\t')[0].strip()
        if not line:
            continue
        word, _, flags = line.partition('/')
        flags = set(flags)
        forms = [(word, True)]
        sfx = []
        for f in flags:
            r = rules.get(f)
            if not r or r[0] != 'SFX':
                continue
            for strip, add, rx in r[2]:
                if rx.search(word) and word.endswith(strip):
                    w = word[: len(word) - len(strip)] + add
                    forms.append((w, r[1]))
                    sfx.append((w, r[1]))
        for f in flags:
            r = rules.get(f)
            if not r or r[0] != 'PFX':
                continue
            for strip, add, rx in r[2]:
                for base, cross in [(word, True)] + sfx:
                    if base is not word and not (cross and r[1]):
                        continue
                    if rx.search(base) and base.startswith(strip):
                        forms.append((add + base[len(strip):], False))
        out.update(w for w, _ in forms)
    return out


# ---------------------------------------------------------------- Morfologik CFSA2 automaton

def cfsa2_words(data):
    """Every sequence of the automaton (format CFSA2 of morfologik-fsa)."""
    assert data[:4] == b'\\fsa' and data[4] == 0xC6, 'not a CFSA2 automaton'
    flags = int.from_bytes(data[5:7], 'big')
    n = data[7]
    labels = data[8 : 8 + n]
    arcs = data[8 + n :]
    numbers = bool(flags & (1 << 8))  # FSAFlags.NUMBERS
    NEXT, LAST, FINAL, MASK = 0x80, 0x40, 0x20, 0x1F

    def vint(pos):
        v, shift = 0, 0
        while True:
            b = arcs[pos]
            pos += 1
            v |= (b & 0x7F) << shift
            shift += 7
            if b < 0x80:
                return v, pos

    def first_arc(node):
        return vint(node)[1] if numbers else node

    def skip_arc(arc):
        flag = arcs[arc]
        arc += 1
        if flag & MASK == 0:
            arc += 1
        if flag & NEXT == 0:
            arc = vint(arc)[1]
        return arc

    def label(arc):
        i = arcs[arc] & MASK
        return labels[i] if i else arcs[arc + 1]

    def target(arc):
        if arcs[arc] & NEXT:
            while not arcs[arc] & LAST:
                arc = skip_arc(arc)
            return skip_arc(arc)
        return vint(arc + (2 if arcs[arc] & MASK == 0 else 1))[0]

    root = target(first_arc(0))
    stack = [(first_arc(root), b'')]
    while stack:
        arc, prefix = stack.pop()
        while True:
            word = prefix + bytes([label(arc)])
            if arcs[arc] & FINAL:
                yield word
            t = target(arc)
            if t:
                stack.append((first_arc(t), word))
            if arcs[arc] & LAST:
                break
            arc = skip_arc(arc)


def uk_words(jar):
    z = zipfile.ZipFile(io.BytesIO(jar))
    data = z.read('org/languagetool/resource/uk/hunspell/uk_UA.dict')
    # entries are word+frequency letter
    return {raw.decode('utf-8').rsplit('+', 1)[0] for raw in cfsa2_words(data)}


# ---------------------------------------------------------------- main

def main():
    langs = sys.argv[1:] or ['ru', 'en', 'uk']
    os.makedirs(OUT, exist_ok=True)
    for lang in langs:
        print(lang)
        f = fetch(lang)
        if lang == 'uk':
            raw = uk_words(f['uk.jar'])
        else:
            raw = set()
            for base in {'ru': ['ru_RU'], 'en': ['en_US', 'en_AU', 'en_CA']}[lang]:
                raw |= expand_hunspell(f[base + '.aff'].decode('utf-8'), f[base + '.dic'].decode('utf-8'))
        words = set()
        for w in raw:
            w = norm(lang, w)
            if len(w) >= 2 and set(w) <= ALPHA[lang] and not w.startswith("'") and not w.endswith("'"):
                words.add(w)
        path = os.path.join(OUT, f'{lang}.txt')
        with open(path, 'w', encoding='utf-8', newline='\n') as out:
            out.write('\n'.join(sorted(words)) + '\n')
        print(f'  {len(raw)} entries -> {len(words)} forms -> {path}')


if __name__ == '__main__':
    main()
