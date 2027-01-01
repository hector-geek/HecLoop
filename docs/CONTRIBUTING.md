# Contributing

Work on a fork and submit changes to `hecloop`, the only long-lived branch.

## Language policy

Use US English for documentation, release notes, code comments, commits, issue and pull request templates, workflow messages, and artifact descriptions. Keep commit subjects short and specific.

The application supports English and Russian. Changes to user-facing application strings must preserve both localizations. Keep the language selector, saved preferences, search aliases, and keyboard layout tests working in both languages.

## Before submitting

1. Keep private requests, personal details, local paths, and credentials out of commits.
2. Do not add executables, profile exports, registry files, credentials, local logs, or backup archives to the source tree. `tools/public-files.txt` is the reviewed public file list. Update it only when the new files are appropriate for public distribution.
3. Use genuine, unedited screenshots of the English interface with a sample profile. Check for personal data and notifications. Link only to files in the gallery and remove obsolete links. The public file check rejects PNG text and EXIF metadata.
4. Edit the navigation in [handbook.py](../tools/handbook.py) and run `python tools/handbook.py build` to regenerate [the index](INDEX.md). Follow the [release notes format](RELEASES.md#release-notes) for version history.

## External contributors

Use your own public identity and GitHub noreply address. Keep the default hook configuration in your fork. The official pre-push hook accepts only the upstream destination. Run these checks from the root with Python 3.11+.

```sh
cargo fmt --all --check
python tools/handbook.py check
python tools/test_release.py
cargo test --locked --test regression
```

The official attribution check may block a PR. Arrange an identity and privacy review with the maintainer before integration.

## External links

**External Links** checks public links and compares published release notes with the Markdown sources every Monday at 12:17 UTC and on relevant changes to `hecloop`. Use **Actions → External Links → Run workflow** or run `python tools/handbook.py check --external` locally. The default check works offline.

Routine checks warn about temporary network errors and differences in release text. Confirmed broken links fail the check. On a push to `hecloop`, a 404 for the upcoming version’s changelog heading is reported as pending only when the release notes exist and GitHub confirms the previous version as Latest. Scheduled, manual, and post-publication checks always treat that 404 as a failure. After a [stable release](RELEASES.md#after-publication), the same check also requires the expected version and matching release notes.

## Repository owner

In a full clone, put Gitleaks 8.30.1 on PATH and run `git config core.hooksPath .githooks`. Review staged files and attribution. Use Hector Geek and the verified GitHub noreply address for official commits. Run `python tools/release_preflight.py` to check history, public files, documentation and release metadata. For an optional local check, point `HECLOOP_PRIVATE_LIST` to an absolute UTF-8 file outside the repository with one value per line.

Windows x64 runs on pushes to hecloop, PRs targeting it and manual dispatch. A tag push alone does not trigger this workflow. See the [release guide](RELEASES.md).
