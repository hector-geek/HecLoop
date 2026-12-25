# Stable releases

## Download and verify

Download the files from the [latest Stable release](https://github.com/hector-geek/HecLoop/releases/latest). In PowerShell, open the download folder and run the following commands before starting the app.

```powershell
Get-FileHash .\HecLoop.exe -Algorithm SHA256
Get-Content .\SHA256.txt
```

Compare all 64 hexadecimal digits. If the values differ, do not run the EXE. A matching checksum detects damage but cannot establish who published the file.

## Verify the signature

For independent verification, use trusted source code for the same version, Python 3.11+ and OpenSSL 3. Confirm the public key in `assets/update-public.txt` through a trusted channel. Put all four files in `dist/` and run this command from the project root, replacing `SHA256` with the independently recorded digest.

```powershell
python tools/update_sign.py --verify --approved SHA256
```

The Ed25519 signature in `update.json.sig` covers the exact bytes of `update.json`, including its final newline. The manifest identifies the product, version, platform, file name, size and SHA-256. Keep both files unchanged.

## How releases are published

Stable releases use tags of the form `vMAJOR.MINOR.PATCH`. A push or tag alone cannot publish a release. The owner reviews the Windows build, commit and checksum. A mismatch stops publication. Signing and publishing run separately.

[Build and test](BUILD.md) · [Updates](UPDATES.md) · [Security](../SECURITY.md)

## Intermediate builds

List each intermediate version in `INTERMEDIATE_BUILDS` in [release preflight](../tools/release_preflight.py). In the [changelog](../CHANGELOG.md), append `— Intermediate Build` to the version heading and link to the release that included the changes. If the build has its own notes, put this notice immediately after the title, as in [3.3.1](releases/3.3.1.md).

> **Intermediate build.** This version was not published as a standalone GitHub release.

## One release source

Write the title and body in US English in `docs/releases/X.Y.Z.md`. The workflow takes the title from the first line without the `# ` prefix, skips the blank line, and publishes the remaining Markdown verbatim. Use `v` only on the Git tag. Version 3.0.1 keeps the TenKeyClicker name.

```markdown
# HecLoop X.Y.Z — Short Descriptive Title

### ✨ New Features

- Search for a key by name.

### 🐛 Bug Fixes

- Fixed a delay when opening the window list.
```

Start with the first nonempty category. Use the exact headings, emoji, and order in [CATEGORIES](../tools/release_preflight.py). Omit unused categories, language headings, flags, dividers, and repeated titles. Use one distinct change per bullet and keep emoji in headings only. Write measurements as 1,000 ms, 0.5 s, 850–1,150 ms, and ±15%.

Compare the notes with the changelog and all changes since the previous Stable release, including intermediate versions. See [an example](releases/3.4.1.md). Run `python tools/test_release.py` and `python tools/release_preflight.py`. After publication, [External Links](CONTRIBUTING.md#external-links) compares the public title and body with this file.

The unsigned test archive contains only HecLoop.exe and SHA256.txt. After testing, the owner dispatches Windows x64 from hecloop with the version, full commit SHA and executable SHA-256. Signing requires a separate production review.

## Draft and immutable release checks

Keep release immutability enabled in the repository. The workflow does not change this setting.

1. The workflow verifies the signed package and the notes digest from the approved commit. It uploads the four files to a new draft and identifies it by its tag, draft URL and release ID.
2. Before publication, it rechecks the branch and tag against the approved commit. It reads the draft from GitHub and checks the title, body, tag, and status. Exactly four uploads must be complete. Their names, sizes and server SHA-256 digests must match the verified local files.
3. Only that draft ID can be published. The workflow then fetches the public release by tag, checks the same ID, text and files again, and verifies the public URL, Stable status and GitHub's Immutable flag.

If a check stops before publication, inspect the draft on GitHub. To resume, start a fresh manual run with the same version, commit and SHA-256, supply the numeric `resume_draft_id` and approve production again. Leave the field empty for a new release. Only a single draft created by GitHub Actions for that tag and approved commit qualifies. Its text and all four assets must pass verification again. A conflict stops the run without replacing or deleting files. A failed final check cannot undo publication. Investigate any discrepancy and use a new version for corrected files.

## After publication

Once publication succeeds, Windows x64 calls **External Links** with the approved version. The read-only check waits briefly for GitHub to list that version as Latest. It checks published tags, titles, descriptions, links, and required files against the release notes and asset rules. TenKeyClicker 3.0.1 requires only TenKeyClicker.exe and SHA256.txt.

If GitHub cannot confirm the release or the check finds a mismatch, review the job summary. To retry without signing or publishing, run **Actions → External Links → Run workflow** on `hecloop` and enter the current Stable version without the `v` prefix. Leave the version blank for a routine link check. A failed check never changes the release.
