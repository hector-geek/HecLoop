# Stable releases

## Download and verify

Download `HecLoop.exe` and `SHA256.txt` from the [latest stable release](https://github.com/hector-geek/HecLoop/releases/latest). In PowerShell, open the download folder and run the following commands before starting the app.

```powershell
Get-FileHash .\HecLoop.exe -Algorithm SHA256
Get-Content .\SHA256.txt
```

Compare all 64 hexadecimal digits. If the values differ, do not run the EXE. A matching checksum detects damage but cannot establish who published the file.

## Verify the signature

For independent verification, use trusted source code for the same version, Python 3.11+ and OpenSSL 3. Confirm the public key in `assets/update-public.txt` through a trusted channel. Put the EXE, checksum, `update.json`, and `update.json.sig` in `dist/` and run this command from the project root, replacing `SHA256` with the independently recorded digest.

```powershell
python tools/update_sign.py --verify --approved SHA256
```

The Ed25519 signature in `update.json.sig` covers the exact bytes of `update.json`, including its final newline. The manifest identifies the product, version, platform, file name, size and SHA-256. Keep both files unchanged.

## Release process

Publish finished, tested changes as stable releases. Group small fixes when practical. Critical fixes can ship as soon as they pass verification. Documentation changes alone don't require an application release.

Use release candidates for testing before owner approval. The owner must run and test the exact Windows build before publication. The unsigned test archive contains only `HecLoop.exe` and `SHA256.txt`. Retest whenever the EXE hash changes.

Stable tags use `vMAJOR.MINOR.PATCH`. A push or tag alone can't publish a release. After testing, the owner runs **Windows x64** manually on `hecloop` with the version, full commit SHA, and EXE SHA-256. The tag and branch must point to the approved commit. A mismatch stops publication. Signing requires a separate production review.

## Intermediate builds

The [changelog](../CHANGELOG.md) lists published releases in descending version order. Each version links to its GitHub release. Keep detailed notes in `docs/releases/`. Aim for three to five short bullets per changelog entry. Lead with changes users will notice and leave implementation details in the release notes.

List intermediate builds under **Development history**. Use `INTERMEDIATE_BUILDS` in [release preflight](../tools/release_preflight.py) to map each build to its stable release. Link to that release and any separate build notes.

If the build has [separate notes](releases/3.3.1.md), follow the title with this notice, then the same release link.

> **Intermediate build.** This version was not published as a standalone GitHub release.

## Release notes

Write the title and body in US English in `docs/releases/X.Y.Z.md`. Use a short title such as `# HecLoop 3.4.1`. Add a descriptive suffix for a major feature, as in `# HecLoop 3.5.0 — Action Editing`. Only Git tags take the `v` prefix. Version 3.0.1 keeps the TenKeyClicker name.

The workflow removes the leading `# `, skips one blank line, and publishes the remaining Markdown verbatim. Start with the first relevant category. Use the headings, emoji, and order in [CATEGORIES](../tools/release_preflight.py). Prefer New Features, Improvements, Bug Fixes, Security, Compatibility, and Important Notes. Group timing changes under Improvements, reserving Profile Management for changes to how profiles are managed. Omit empty sections, language headings, flags, dividers, and repeated titles. Describe one change per bullet. Keep emoji in headings. Write measurements as 1,000 ms, 0.5 s, 850–1,150 ms, and ±15%.

Compare the [notes](releases/3.6.0.md) with the changelog and the changes since the previous stable tag, including intermediate builds. Run `python tools/test_release.py` and `python tools/release_preflight.py`. For corrections to published notes, update only the title and body on GitHub and keep the Markdown in sync.

## Draft and immutable release checks

Keep release immutability enabled in the repository. The workflow does not change this setting.

1. The workflow verifies the signed package and the notes digest from the approved commit. It uploads the four files to a new draft and identifies it by its tag, draft URL and release ID.
2. Before publication, it rechecks the branch and tag against the approved commit. It reads the draft from GitHub and checks the title, body, tag, and status. Exactly four uploads must be complete. Their names, sizes and server SHA-256 digests must match the verified local files.
3. Only that draft ID can be published. The workflow then fetches the public release by tag, checks the same ID, text and files again, and verifies the public URL, stable status and GitHub's Immutable flag.

If a check stops before publication, inspect the draft on GitHub. To resume, start a fresh manual run with the same version, commit and SHA-256, supply the numeric `resume_draft_id` and approve production again. Leave the field empty for a new release. Only a single draft created by GitHub Actions for that tag and approved commit qualifies. Its text and all four assets must pass verification again. A conflict stops the run without replacing or deleting files. A failed final check cannot undo publication. Investigate any discrepancy and use a new version for corrected files.

## After publication

Once publication succeeds, Windows x64 calls [External Links](CONTRIBUTING.md#external-links) with the approved version. The read-only check waits briefly for GitHub to list that version as Latest. It checks published tags, titles, descriptions, links, and required files against the release notes and asset rules. TenKeyClicker 3.0.1 requires only TenKeyClicker.exe and SHA256.txt.

If GitHub cannot confirm the release or the check finds a mismatch, review the job summary. To retry without signing or publishing, run **Actions → External Links → Run workflow** on `hecloop` and enter the current stable version without the `v` prefix. Leave the version blank for a routine link check. A failed check never changes the release.
