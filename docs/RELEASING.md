# Releasing a new version

**English** · [Русский](RELEASING.ru.md)

## 1. Prepare (on the development branch)

1. Go through the checklist [`docs/CHECKLIST.md`](CHECKLIST.md) (in Russian) on a fresh build (`cargo build --release`).
2. Raise the version in `Cargo.toml` (`version = "X.Y.Z"`), then run `cargo build` to update `Cargo.lock`.
3. In `CHANGELOG.md` and `CHANGELOG.ru.md`, rename `[Unreleased]` to `[X.Y.Z] - YYYY-MM-DD` and add a new empty `[Unreleased]`.
4. Run the checks: `cargo fmt`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`, `python tools/check_i18n.py`.
5. Commit and merge into `main` through a pull request. CI checks it and also builds the installer.

## 2. Tag: CI does the rest

```powershell
git tag vX.Y.Z
git push origin vX.Y.Z
```

The `release` job in `.github/workflows/ci.yml` builds from this tag and puts these files into the GitHub Release:

| File | What it is |
|---|---|
| `openswitch.exe` | The program itself |
| `OpenSwitch-vX.Y.Z-windows-x64.zip` | Portable archive (exe, LICENSE, README in both languages, LEXICON-LICENSES, LUCIDE-LICENSE) |
| `OpenSwitch-X.Y.Z-setup.exe` | Installer (Inno Setup, `installer/openswitch.iss`) |
| `SHA256SUMS.txt` | Checksums of the three files above |
| `winget-manifests.zip` | Manifests for winget, see below |
| `openswitch.json` | Manifest for Scoop, see below |

CI attests the build provenance of the exe, the archive and the installer. To check it: `gh attestation verify <file> --repo DezFix/OpenSwitch`.

## 3. winget (by hand, once per version)

The manifests are ready in `winget-manifests.zip` (package identifier `DezFix.OpenSwitch`).

The easiest way is [wingetcreate](https://github.com/microsoft/winget-create):

```powershell
winget install wingetcreate
wingetcreate submit --token <GitHub token> <unpacked folder>\winget\manifests\d\DezFix\OpenSwitch\X.Y.Z
```

Or by hand: fork `microsoft/winget-pkgs`, add the folder `manifests/d/DezFix/OpenSwitch/X.Y.Z` from the archive and open a pull request. To check it first: `winget validate <folder>`. The first version is reviewed by moderators by hand, usually for a few days.

## 4. Scoop

- Right away, without a bucket: `scoop install https://github.com/DezFix/OpenSwitch/releases/download/vX.Y.Z/openswitch.json`.
- Into a bucket: a pull request with `openswitch.json` to [ScoopInstaller/Extras](https://github.com/ScoopInstaller/Extras), folder `bucket/`. The manifest has `checkver` and `autoupdate`, so the bucket updates itself afterwards.

## 5. Code signing

While the program is not signed, SmartScreen shows "Windows protected your PC" on the first start (press **More info** → **Run anyway**). Antivirus programs are also more suspicious of a program with a global keyboard hook.

The plan is free signing for open source from the [SignPath Foundation](https://signpath.org/). The repository owner applies; once approved, a step that signs the exe and the installer is added to CI. See stage 0.8 in `ROADMAP.md`.
