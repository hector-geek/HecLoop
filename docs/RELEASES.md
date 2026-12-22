# Stable releases

[English](RELEASES.md) | [Русский](RELEASES.ru.md)

HecLoop uses `hecloop` and Stable tags matching `vMAJOR.MINOR.PATCH`. Cargo supplies the version for Help, update metadata and Windows resources. Keep the lockfile, both READMEs, changelog and [release notes](releases/3.1.0.md) in sync.

## Production setup

The [Windows workflow](../.github/workflows/windows.yml) targets `hector-geek/HecLoop` (repository ID `1502955877`). Configure these GitHub controls separately before release.

- Protect the default branch `hecloop` and Stable tags against unauthorized changes, deletion and force pushes. Review changes to workflows, scripts, dependencies and the embedded key before approval.
- Under **Settings → Environments → production**, allow deployments only from the branch `hecloop`. Require `hector-geek` as the sole reviewer and disable administrative bypass. For a sole owner dispatching and reviewing the same run, leave **Prevent self-review** off.
- Set `HECLOOP_ED25519_PRIVATE_KEY` only as an environment secret in `production`. Use a single standard Base64 line encoding the 48-byte unencrypted RFC 8410 Ed25519 PKCS#8 DER key. Base64 provides no secrecy. Never place the value in a workflow input, command line, file in the checkout, diagnostic report or build log. Do not duplicate the secret at repository or organization scope.
- The workflow needs read access to Actions reviews and repository contents. Only the publishing job needs `contents: write`. GitHub must allow environment approvals. Missing approval, insufficient access or a key mismatch stops the release.

## Publish an approved build

1. Enable `git config core.hooksPath .githooks`, review the diff and run the [checks](CONTRIBUTING.md) and [Windows build](BUILD.md). On Linux, run `python3 tools/test_signing.py` with Node.js and OpenSSL 3 to exercise the inline signer with a temporary key. Keep the production key out of tests.
2. Test the actual binary. Record the version, full 40-character commit ID and SHA-256 from `Get-FileHash .\dist\HecLoop.exe -Algorithm SHA256`. Check branch CI before creating the matching Stable tag at the approved commit. A push or pull request runs checks only. A tag does not dispatch the workflow.
3. From **Actions → Windows x64 → Run workflow** select the `hecloop` branch. As the owner, enter the tested version without `v`, the full lowercase commit ID and the approved digest. The branch head, tag, version and rebuilt EXE must all match. Cross-builds and native Windows builds may differ. A hash mismatch fails the job before signing and makes only the Windows EXE and checksum available for retesting as a temporary Actions artifact. Verify the replacement manually and obtain new approval before a fresh dispatch.
4. Check the commit, workflow diff, version, digest and bilingual notes before approving **production**. A fresh dispatch is required for another attempt. The job checks the recorded owner review, both refs and release order. It uses a clean hosted runner without checkout, downloaded artifacts, project code or application execution. Only the inline signing step receives the secret. It checks the manifest and derives the public key before signing. The only output is the public signature.
5. A separate job checks the review and refs again, verifies the signed bytes and the downloaded artifact, and checks the EXE hash immediately before release. It uses the notes from the approved commit and verifies the published body, release state and four asset digests. If publication is interrupted, inspect the release and any partial draft before proceeding. Never overwrite an existing release.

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

## Verification

The sole trusted Ed25519 public key is in `assets/update-public.txt`. Release checks compare it with the workflow key and a pinned SHA-256 fingerprint. Changing the key would require a migration plan for installed clients, a new build and fresh testing.

The four attachments are `HecLoop.exe`, `SHA256.txt`, `update.json` and `update.json.sig`. Ed25519 signs the exact compact UTF-8 JSON bytes, sorted by field name, with one final LF. The raw 64-byte signature binds the product, Windows x64 platform, file name, version, byte count and SHA-256. This authenticates the update manifest independently of Authenticode.

To verify independently, put the four files in `dist/` in a trusted source tree for the same version. Run `python tools/update_sign.py --verify --approved SHA256` with the independently recorded digest in place of `SHA256` and OpenSSL 3 available. Verify the trusted public key through a known source.
