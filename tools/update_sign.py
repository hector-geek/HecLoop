"""Prepare or independently verify a Stable package. No private key access."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib

from package_windows import validate as validate_pe

ROOT = Path(__file__).resolve().parents[1]
PUBLIC = ROOT / "assets/update-public.txt"
SPKI = bytes.fromhex("302a300506032b6570032100")


def key_bytes():
    text = PUBLIC.read_text(encoding="ascii")
    if not re.fullmatch(r"[0-9a-f]{64}\n", text):
        raise ValueError("Owner Ed25519 public key is not configured")
    return bytes.fromhex(text)


def canonical(version, exe, approved):
    if (not re.fullmatch(r"(?:0|[1-9][0-9]{0,4})(?:\.(?:0|[1-9][0-9]{0,4})){2}", version)
            or max(map(int, version.split("."))) > 65535):
        raise ValueError("Expected a Stable Windows version")
    digest = hashlib.sha256(exe).hexdigest()
    if digest != approved.lower() or not 512 <= len(exe) <= 32 * 1024**2:
        raise ValueError("Check the approved EXE and size")
    fields = dict(product="HecLoop", version=version, file="HecLoop.exe",
                  platform="windows-x64", size=len(exe), sha256=digest)
    return (json.dumps(fields, sort_keys=True, separators=(",", ":")) + "\n").encode()


def verify(raw, signature, public):
    if len(signature) != 64:
        raise ValueError("Wrong signature length")
    with tempfile.TemporaryDirectory() as folder:
        d = Path(folder)
        (d / "public.der").write_bytes(SPKI + public)
        (d / "manifest").write_bytes(raw)
        (d / "signature").write_bytes(signature)
        result = subprocess.run(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin",
                                 "-keyform", "DER", "-inkey", "public.der", "-in", "manifest",
                                 "-sigfile", "signature"], cwd=d, capture_output=True)
        if result.returncode:
            raise ValueError("Unverified update signature")


def package(directory, version, approved, key):
    exe = (directory / "HecLoop.exe").read_bytes()
    raw = canonical(version, exe, approved)
    validate_pe(exe)
    identity = f'version="{version}.0" processorArchitecture="amd64" name="HecLoop"'
    if identity.encode() not in exe or key.hex().encode() not in exe:
        raise ValueError("Wrong application identity or embedded key")
    if (directory / "SHA256.txt").read_bytes() != (approved.lower() + "  HecLoop.exe\n").encode():
        raise ValueError("Wrong checksum file")
    return raw


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    op = parser.add_mutually_exclusive_group(required=True)
    op.add_argument("--prepare", action="store_true")
    op.add_argument("--verify", action="store_true")
    parser.add_argument("--approved", default=os.getenv("APPROVED", ""))
    args = parser.parse_args()
    key = key_bytes()
    d = ROOT / "dist"
    manifest, sig = d / "update.json", d / "update.json.sig"
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    raw = package(d, version, args.approved, key)
    if args.verify:
        if manifest.read_bytes() != raw:
            parser.error("Unexpected manifest")
        verify(raw, sig.read_bytes(), key)
    else:
        if sig.exists():
            parser.error("Use a clean output directory before preparing a manifest")
        manifest.write_bytes(raw)
        print(base64.b64encode(raw).decode("ascii"))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error) if isinstance(error, ValueError) else "Check OpenSSL, signature and files.")
