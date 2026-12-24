# Contributing

[English](CONTRIBUTING.md) | [Русский](CONTRIBUTING.ru.md)

HecLoop uses `hecloop` as its only long-lived repository branch. Prepare changes on a fork and submit a pull request to `hecloop`.

## Before submitting

1. Keep source code, comments, and commit messages in English. Do not put private user requests, personal details, local paths, or credentials in a commit message.
2. If documentation changes, update both English and Russian versions in the same pull request. If an interface string changes, update both application localizations.
3. Do not add executables, profile exports, registry files, credentials, local logs, or backup archives to the source tree. `tools/public-files.txt` is the reviewed public file list; update it only when the new files are appropriate for public distribution.
4. Screenshots are optional. Both galleries must link only to images present in the repository. If you add or update one, use a genuine, unedited capture and remove README links when an image is removed. PNG privacy metadata is checked automatically.

## External contributors

Use your own public identity and GitHub noreply address. Keep the default hook configuration in your fork. The official pre-push hook accepts only the upstream destination. Run these checks from the root with Python 3.11+.

```sh
cargo fmt --all --check
python tools/handbook.py check
python tools/test_release.py
cargo test --locked --test regression
```

Push to your fork and open a PR against hecloop. The official attribution check may block a PR. Arrange an identity and privacy review with the maintainer before integration.

## External links

**External Links** checks public links and compares published release notes with the Markdown sources every Monday at 12:17 UTC and on relevant changes to `hecloop`. Use **Actions → External Links → Run workflow** or run `python tools/handbook.py check --external` locally. The default check works offline.

Temporary network errors and differences in release text produce warnings. Confirmed broken links fail only this workflow. Windows builds and Stable publication run independently.

## Repository owner

In a full clone, put Gitleaks 8.30.1 on PATH and run `git config core.hooksPath .githooks`. Review staged files and attribution. Use Hector Geek and the verified GitHub noreply address for official commits. Run `python tools/release_preflight.py` to check history, public files, documentation and release metadata. For an optional local check, point `HECLOOP_PRIVATE_LIST` to an absolute UTF-8 file outside the repository with one value per line.

Windows x64 runs on pushes to hecloop, PRs targeting it and manual dispatch. A tag push alone does not trigger this workflow. See the [release guide](RELEASES.md).
