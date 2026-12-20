# Stable releases

[English](RELEASES.md) | [Русский](RELEASES.ru.md)

HecLoop uses the `hecloop` branch and Stable tags of the form `vMAJOR.MINOR.PATCH`. The version in `Cargo.toml` drives the window title, Help, manifest and EXE resources. Keep the lockfile, READMEs, changelog and [bilingual notes](releases/3.1.0.md) synchronized.

1. Review the changes and enable `git config core.hooksPath .githooks`. Run the [checks](CONTRIBUTING.md) and [Windows build](BUILD.md).
2. Test the exact binary and record its SHA-256. Check that branch CI passed on that revision before tagging. Pushes, pull requests and tags run checks only.
3. With OpenSSL 3, sign the exact approved binary as described below. Dispatch the workflow on its tag with the tested SHA-256 and the public Base64 signature. The rebuilt digest and signature must match before the four assets can be staged. Different bytes require fresh testing. Do not replace old releases.

## Release text

Starting with 3.1.0, the single source for tag `vX.Y.Z` is `docs/releases/X.Y.Z.md`. Start with `## English`, then `## Русский`. Under each heading use the corresponding level-three headings in this order.

| English | Русский |
|---|---|
| ✨ New Features | ✨ Новые возможности |
| ⚡ Improvements | ⚡ Улучшения |
| 🐛 Bug Fixes | 🐛 Исправления |
| 🔒 Security | 🔒 Безопасность |
| 📝 Important Notes | 📝 Важная информация |

Use one short bullet per change. Describe user action where necessary. The renderer in `tools/release_preflight.py` skips pairs of empty categories. A missing counterpart, wrong order or empty list fails validation. Run `python tools/test_release.py` and `python tools/release_preflight.py`. Compare the meaning of paired items against tests, the previous Stable and the changelog. The workflow uses `gh release create --notes-file` and compares the published body to the file. Check the rendered text in both languages.

## Signing updates

Before the first trusted build, set `$KeyDir` to a protected owner directory outside this checkout. Generate the key pair once. Keep the encrypted private key and passphrase offline. Never submit either to CI. Commit only the public bytes in `assets/update-public.txt`. The value `unconfigured` disables installation and release. Replacing the public key requires a new build and manual approval. Clients need the original key to verify the next version.

```powershell
openssl genpkey -algorithm ED25519 -aes-256-cbc -out "$KeyDir/owner.pem"
openssl pkey -in "$KeyDir/owner.pem" -pubout -out "$KeyDir/update-public.pem"
python tools/update_sign.py --public "$KeyDir/update-public.pem"
```

Set `$ApprovedHash` to the SHA-256 recorded during manual testing, independently of the signing machine. Run from the repository root after checking the version and the Windows identity fields.

```powershell
python tools/update_sign.py --sign "$KeyDir/owner.pem" --approved $ApprovedHash
python tools/update_sign.py --verify --approved $ApprovedHash
```

The signing tool prints the public signature. It signs the exact canonical UTF-8 bytes of `update.json` with Ed25519. Sorted fields bind product, platform, file, version, size and SHA-256. The file ends with LF. The raw 64-byte signature is `update.json.sig`. Publish only these two files, `HecLoop.exe` and `SHA256.txt`. A checksum alone does not establish authenticity.
