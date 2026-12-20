# Contributing

[English](CONTRIBUTING.md) | [Русский](CONTRIBUTING.ru.md)

HecLoop uses `hecloop` as its only long-lived repository branch. Prepare changes on a fork and submit a pull request to `hecloop`.

## Before submitting

1. Keep source code, comments, and commit messages in English. Do not put private user requests, personal details, local paths, or credentials in a commit message.
2. If documentation changes, update both English and Russian versions in the same pull request. If an interface string changes, update both application localizations.
3. Enable the pre-push checks after cloning:

   ```sh
   git config core.hooksPath .githooks
   ```

4. Run the checks from the repository root:

   ```sh
   cargo fmt --all --check
   python tools/author_preflight.py
   python tools/public_preflight.py
   python tools/handbook.py check
   python tools/test_release.py
   python tools/release_preflight.py
   cargo test --locked --test regression
   ```

The documentation and release checks use Python 3.11 or newer.

5. Do not add executables, profile exports, registry files, credentials, local logs, or backup archives to the source tree. `tools/public-files.txt` is the reviewed public file list; update it only when the new files are appropriate for public distribution.

6. Screenshots are optional repository illustrations and are not required for builds, tests, or Stable releases. If you add or update one, use a genuine, unedited capture and remove README links when an image is removed. PNG privacy metadata is checked automatically.

Install Gitleaks 8.30.1 on PATH for the hook. Review the staged files and attribution before committing. The release maintainer uses the public Hector Geek identity and the verified GitHub noreply address. New identities or signatures need a privacy review before inclusion. A tag runs verification only. See the [release guide](RELEASES.md).
