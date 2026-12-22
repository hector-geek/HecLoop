"""Exercise the actual inline Actions steps offline, using ephemeral test keys only."""
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile
import textwrap
import unittest

import update_sign

WORKFLOW = (update_sign.ROOT / ".github/workflows/windows.yml").read_text(encoding="utf8")
SIGN, VERIFY = [textwrap.dedent(script) for script in re.findall(
    r"shell: node \{0\}\n.*?^        run: \|\n((?:^          [^\n]*\n)+)", WORKFLOW, re.S | re.M)]
SIGNING_INPUT = "HECLOOP_ED25519_PRIVATE_KEY"


class Signing(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.output = self.root / "output"
        self.dist = self.root / "dist"
        self.dist.mkdir()
        # The test key is generated in memory and is never serialized to disk.
        pair = subprocess.check_output(["node", "-e", """
          const {privateKey,publicKey} = require('node:crypto').generateKeyPairSync('ed25519');
          const priv = privateKey.export({format:'der',type:'pkcs8'});
          const pub = publicKey.export({format:'der',type:'spki'}).subarray(-32);
          process.stdout.write(Buffer.concat([priv,pub]));
        """], cwd=self.root)
        self.public = pair[-32:]
        self.secret = base64.b64encode(pair[:-32]).decode()
        self.assertNotEqual(self.public, update_sign.key_bytes())
        self.version = "3.1.0"
        # A non-runnable PE fixture with only the metadata inspected by the steps.
        data = bytearray(1024)
        data[:2] = b"MZ"
        struct.pack_into("<I", data, 60, 128)
        struct.pack_into("<4sHH", data, 128, b"PE\0\0", 0x8664, 1)
        struct.pack_into("<HHH", data, 148, 240, 2, 523)
        struct.pack_into("<H", data, 220, 2)
        self.exe = bytes(data) + self.public.hex().encode() + "HecLoop.exe\0".encode("utf-16le")
        self.exe += b'version="3.1.0.0" processorArchitecture="amd64" name="HecLoop"'
        self.digest = hashlib.sha256(self.exe).hexdigest()
        (self.dist / "HecLoop.exe").write_bytes(self.exe)
        (self.dist / "SHA256.txt").write_bytes((self.digest + "  HecLoop.exe\n").encode())
        self.raw = update_sign.package(self.dist, self.version, self.digest, self.public)
        (self.dist / "update.json").write_bytes(self.raw)
        self.env = dict(PATH=os.environ["PATH"], GITHUB_OUTPUT=str(self.output),
                        RELEASE_VERSION=self.version, APPROVED_SIZE=str(len(self.exe)), APPROVED=self.digest.upper(),
                        TRUSTED_ED25519_PUBLIC=self.public.hex())
        if "SystemRoot" in os.environ:
            self.env["SystemRoot"] = os.environ["SystemRoot"]

    def step(self, script, success, **extra):
        result = subprocess.run(["node", "-"], input=script.encode(), cwd=self.root,
                                env={**self.env, **extra}, capture_output=True, timeout=15)
        if self.secret.encode() in result.stderr + result.stdout + (
                self.output.read_bytes() if self.output.exists() else b""):
            self.fail("Signing material appeared in output")
        self.assertEqual(result.returncode == 0, success)

    def sign(self, success=True, raw=None, key=None, **extra):
        self.output.unlink(missing_ok=True)
        self.step(SIGN, success, MANIFEST_B64=base64.b64encode(raw or self.raw).decode(),
                  **{SIGNING_INPUT: self.secret if key is None else key}, **extra)
        if not success:
            self.assertFalse(self.output.exists())
            return
        line = self.output.read_text().strip()
        self.assertRegex(line, r"^signature=[A-Za-z0-9+/]{86}==$")
        return line.split("=", 1)[1]

    def test_exact_manifest_and_four_files(self):
        signature = self.sign()
        self.step(VERIFY, True, SIGNATURE_B64=signature)
        self.assertEqual({p.name for p in self.dist.iterdir()},
                         {"HecLoop.exe", "SHA256.txt", "update.json", "update.json.sig"})
        sig = (self.dist / "update.json.sig").read_bytes()
        update_sign.verify(self.raw, sig, self.public)
        with self.assertRaises(ValueError):
            update_sign.verify(self.raw, sig, update_sign.key_bytes())
        with self.assertRaises(ValueError):
            update_sign.verify(self.raw.rstrip(), sig, self.public)

    def test_missing_malformed_or_wrong_owner_key(self):
        for value in ("", "!!!", self.secret + " ", base64.b64encode(bytes(48)).decode()):
            self.sign(False, key=value)
        self.sign(False, TRUSTED_ED25519_PUBLIC=update_sign.key_bytes().hex())

    def test_reject_unapproved_manifest(self):
        for field, bad in dict(version="3.1.1", size=0, sha256="0"*64, platform="linux",
                               product="Other", file="Other.exe", extra=True).items():
            doc = {**json.loads(self.raw), field: bad}
            self.sign(False, raw=(json.dumps(doc, sort_keys=True, separators=(",", ":"))+"\n").encode())
        self.sign(False, raw=self.raw.rstrip())
        self.sign(False, APPROVED="f"*64)
        self.sign(False, APPROVED_SIZE=str(len(self.exe) + 1))
        for bad in ("3.1.0-rc", "03.1.0", "3.1.65536"):
            self.sign(False, RELEASE_VERSION=bad, raw=self.raw.replace(b"3.1.0", bad.encode()))

    def test_recheck_downloaded_files(self):
        signature = self.sign()
        self.step(VERIFY, False, SIGNATURE_B64=signature, APPROVED="f"*64)
        self.step(VERIFY, False, SIGNATURE_B64=signature, TRUSTED_ED25519_PUBLIC=update_sign.key_bytes().hex())
        self.step(VERIFY, False, SIGNATURE_B64=base64.b64encode(bytes(64)).decode())
        for file in list(self.dist.iterdir()):
            data = file.read_bytes()
            for mutation in [data[:-1], data[:-1] + bytes([data[-1] ^ 1])]:
                file.write_bytes(mutation)
                self.step(VERIFY, False, SIGNATURE_B64=signature)
            file.write_bytes(data)
        self.assertFalse((self.dist / "update.json.sig").exists())
        (self.dist / "extra").touch()
        self.step(VERIFY, False, SIGNATURE_B64=signature)

    def test_owner_gate_with_simulated_github(self):
        gate = WORKFLOW.split("      - &gate", 1)[1].split("        run: |\n", 1)[1].split("      - name:", 1)[0]
        review = dict(user=dict(id=370945328, login="hector-geek"), state="approved",
                      environments=[dict(name="production")])
        commit = "a" * 40
        env = dict(self.env, GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_RUN_ATTEMPT="1",
                   GITHUB_REF="refs/heads/hecloop", APPROVED_COMMIT=commit, GITHUB_SHA=commit,
                   GITHUB_REPOSITORY_ID="1502955877", GITHUB_REPOSITORY="hector-geek/HecLoop",
                   GITHUB_ACTOR_ID="370945328", GITHUB_ACTOR="hector-geek", GITHUB_RUN_ID="1",
                   REVIEWS=json.dumps([review]), BRANCH=commit, TAG=commit, LAST="v3.0.1")
        responses = r"""
        api_fixture() {
          case "$*" in
            */approvals) echo "$REVIEWS" ;;
            */git/ref/heads/*) jq -nc --arg s "$BRANCH" '{type:"commit",sha:$s}' ;;
            */git/ref/tags/*) echo '{"type":"tag","sha":"mock"}' ;;
            */git/tags/mock*) jq -nc --arg s "$TAG" '{type:"commit",sha:$s}' ;;
            */releases\?per_page=100*) jq -nc --arg t "$LAST" '[[{tag_name:$t,draft:false,prerelease:false}]]' ;;
            *) return 1 ;;
          esac
        }
        """
        script = responses + gate.replace("gh api ", "api_fixture ")
        for changes in [{}, dict(GITHUB_RUN_ATTEMPT="2"), dict(GITHUB_EVENT_NAME="push"),
                        dict(GITHUB_REPOSITORY_ID="0"), dict(GITHUB_REF="refs/tags/v3.1.0"),
                        dict(REVIEWS="[]"), dict(REVIEWS=json.dumps([{**review, "state": "rejected"}])),
                        dict(REVIEWS=json.dumps([{**review, "user": {"id": 0}}])),
                        dict(TAG="b"*40), dict(BRANCH="b"*40), dict(LAST="v3.1.0"), dict(LAST="v3.2.0")]:
            with self.subTest(condition=tuple(changes.keys())):
                result = subprocess.run(["bash", "-c", script], cwd=self.root, capture_output=True,
                                        env={**env, **changes}, timeout=10)
                self.assertEqual(result.returncode == 0, not changes)

    def test_workflow_boundary(self):
        self.assertEqual(WORKFLOW.count(SIGNING_INPUT + ":"), 1)
        self.assertEqual(WORKFLOW.count("secrets."), 1)
        signer = WORKFLOW.split("\n  sign:\n")[1].split("\n  publish:\n")[0]
        self.assertIn("environment: production", signer)
        self.assertIn("actions/runs/$GITHUB_RUN_ID/approvals", signer)
        self.assertNotRegex(signer, r"uses:|checkout|contents: write|tools/|dist/|child_process")
        self.assertIn("secrets." + SIGNING_INPUT, signer)
        self.assertEqual(WORKFLOW.count(SIGNING_INPUT), signer.count(SIGNING_INPUT))
        self.assertEqual(WORKFLOW.count("contents: write"), 1)
        self.assertEqual(WORKFLOW.count("gh release create"), 1)
        for job in (signer, WORKFLOW.split("\n  publish:\n")[1]):
            for guard in ("github.event_name == 'workflow_dispatch'", "github.repository_id == '1502955877'",
                          "github.ref == 'refs/heads/hecloop'", "inputs.commit == github.sha"):
                self.assertIn(guard, job)
        for action in re.findall(r"uses: (\S+)", WORKFLOW):
            self.assertRegex(action, r"^actions/[\w-]+@[a-f0-9]{40}$")


if __name__ == "__main__":
    unittest.main()
