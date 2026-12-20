"""Sign approved Stable assets locally or verify them using only the public key."""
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

ROOT = Path(__file__).resolve().parents[1]
PUBLIC = ROOT / "assets/update-public.txt"
SPKI = bytes.fromhex("302a300506032b6570032100")


def key_bytes():
    text = PUBLIC.read_text(encoding="ascii").strip()
    if not re.fullmatch("[0-9a-f]{64}", text):
        raise ValueError("Owner Ed25519 public key is not configured")
    return bytes.fromhex(text)


def canonical(version, exe, approved):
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    op = parser.add_mutually_exclusive_group(required=True)
    op.add_argument("--public", type=Path, help="Import owner PUBLIC PEM before building")
    op.add_argument("--sign", type=Path, help="Local signing key outside the checkout")
    op.add_argument("--assemble", action="store_true", help="Use the public signature in UPDATE_SIGNATURE")
    op.add_argument("--verify", action="store_true")
    parser.add_argument("--approved", default=os.getenv("APPROVED", ""))
    args = parser.parse_args()
    if args.public:
        der = subprocess.check_output(["openssl", "pkey", "-pubin", "-in", args.public, "-outform", "DER"])
        if not der.startswith(SPKI) or len(der) != len(SPKI) + 32:
            parser.error("Expected an Ed25519 public key")
        PUBLIC.write_text(der[len(SPKI):].hex() + "\n", encoding="ascii", newline="\n")
        return
    key = key_bytes()
    d = ROOT / "dist"
    manifest, sig = d / "update.json", d / "update.json.sig"
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    exe = (d / "HecLoop.exe").read_bytes()
    if key.hex().encode() not in exe:
        parser.error("Rebuild with the owner's public key before manual approval")
    raw = canonical(version, exe, args.approved)
    if (d / "SHA256.txt").read_bytes() != (args.approved.lower() + "  HecLoop.exe\n").encode():
        parser.error("Wrong checksum file")
    if args.verify:
        if manifest.read_bytes() != raw:
            parser.error("Unexpected manifest")
        signature = sig.read_bytes()
    elif args.sign:
        if os.getenv("CI") or args.sign.resolve().is_relative_to(ROOT):
            parser.error("Signing requires an offline owner key outside the checkout")
        with tempfile.TemporaryDirectory() as folder:
            message = Path(folder) / "update.json"
            message.write_bytes(raw)
            signature = subprocess.check_output(["openssl", "pkeyutl", "-sign", "-rawin",
                                                  "-inkey", args.sign, "-in", message])
    else:
        signature = base64.b64decode(os.environ["UPDATE_SIGNATURE"], validate=True)
    verify(raw, signature, key)
    if not args.verify:
        manifest.write_bytes(raw)
        sig.write_bytes(signature)
    if args.sign:
        print(base64.b64encode(signature).decode("ascii"))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error) if isinstance(error, ValueError) else "Check OpenSSL, signature and files.")
