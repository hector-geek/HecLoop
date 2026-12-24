# Stable releases

[English](RELEASES.md) · [Русский](RELEASES.ru.md)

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

Stable releases use tags of the form `vMAJOR.MINOR.PATCH`. A push or tag alone cannot publish a release. The owner reviews the Windows build, commit and checksum. A mismatch stops publication. Signing and publishing run separately. Release notes are available in English and Russian.

[Build and test](BUILD.md) · [Updates](UPDATES.md) · [Security](../SECURITY.md)

From 3.2.4, write release notes in `docs/releases/X.Y.Z.md`, English first, then Russian. Use the [3.2.4 sections](releases/3.2.4.md) by default. For [3.2.5](releases/3.2.5.md), use all five assignment and activation sections in order. Pair each bullet with its translation. The unsigned owner test artifact contains only HecLoop.exe and SHA256.txt. Signing requires an exact match with the approved build and a separate production review.

For [3.2.6](releases/3.2.6.md), keep all seven bilingual sections in the order enforced by the release check. The title is **HecLoop 3.2.6 — Smart Search & Interface Refinements**.

For [3.3.0](releases/3.3.0.md), use all five section pairs in the order defined by `LOW_LOAD_SECTIONS`. Keep the title **HecLoop 3.3.0 — Low Load Mode, Engine & Interface Improvements**.

[3.3.1](releases/3.3.1.md) uses the standard paired sections. Compare its fixes to 3.3.0 and consult the [previous notes](releases/3.3.0.md) for the transition from 3.2.6.

Use the paired DYNAMIC_SECTIONS for [3.4.0](releases/3.4.0.md). Include 3.3.0 and 3.3.1 changes when testing upgrades from 3.2.6. Check legacy ten-row profiles, new profiles, layout changes and the PoE switch lock.
