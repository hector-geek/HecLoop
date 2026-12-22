"""Verify the x64 Windows GUI build and stage only its EXE and SHA-256."""
import argparse
import hashlib
import re
import struct
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NAME = "HecLoop.exe"


def validate(data: bytes) -> None:
    if len(data) < 64 or data[:2] != b"MZ":
        raise ValueError("Missing DOS header")
    pe = struct.unpack_from("<I", data, 60)[0]
    if pe + 94 > len(data) or data[pe:pe + 4] != b"PE\0\0":
        raise ValueError("Missing PE header")
    machine, sections = struct.unpack_from("<HH", data, pe + 4)
    size, flags, magic = struct.unpack_from("<HHH", data, pe + 20)
    if machine != 0x8664 or magic != 0x20B or not flags & 2 or flags & 0x2000:
        raise ValueError("Expected a Windows x64 executable")
    if size < 70 or struct.unpack_from("<H", data, pe + 24 + 68)[0] != 2:
        raise ValueError("Expected the Windows GUI subsystem")
    table = pe + 24 + size
    if not sections or table + 40 * sections > len(data):
        raise ValueError("Invalid section table")
    for i in range(sections):
        length, offset = struct.unpack_from("<II", data, table + i * 40 + 16)
        if length and offset + length > len(data):
            raise ValueError("Truncated PE section")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    parser.add_argument("--tag")
    args = parser.parse_args()
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    if args.tag is not None:
        if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", args.tag) or args.tag != "v" + version:
            parser.error(f"Expected tag v{version}")
    data = args.binary.read_bytes()
    validate(data)
    key = (ROOT / "assets/update-public.txt").read_bytes().strip()
    if not re.fullmatch(b"[0-9a-f]{64}", key) or data.count(key) != 1:
        raise ValueError("Missing or ambiguous embedded Stable key")
    # Check ASCII and UTF-16 strings before the binary can enter dist.
    import public_preflight
    for encoding, offset in [("latin1", 0), ("utf-16le", 0), ("utf-16le", 1)]:
        strings = data[offset:].decode(encoding, "replace")
        if re.search(r"(?i)\.pdb\b|RSDS|NB10", strings):
            raise ValueError("CodeView or PDB data in executable")
        if public_preflight.PERSONAL_PATH.search(strings) or public_preflight.EMAIL.search(strings):
            raise ValueError("Machine path or email in executable")
        if any(pattern.search(strings) for pattern in public_preflight.SECRET_PATTERNS):
            raise ValueError("Potential credential in executable")
    for value in ("HecLoop", NAME, "Hector Geek", f"{version}.0", "Copyright (c) 2026 Hector Geek"):
        if (value + "\0").encode("utf-16le") not in data:
            raise ValueError("Missing release identity in executable")
    if f'version="{version}.0" processorArchitecture="amd64" name="HecLoop"'.encode() not in data:
        raise ValueError("Missing or stale application manifest")
    digest = hashlib.sha256(data).hexdigest()
    args.out.mkdir(parents=True, exist_ok=True)
    exe = args.out / NAME
    exe.write_bytes(data)
    checksum = args.out / "SHA256.txt"
    checksum.write_text(f"{digest}  {NAME}\n", encoding="ascii", newline="\n")
    if hashlib.sha256(exe.read_bytes()).hexdigest() != checksum.read_text().split()[0]:
        raise RuntimeError("Staged executable failed checksum validation")
    print(f"{NAME} {version} | Windows x64 | {len(data)} bytes | {digest}")


if __name__ == "__main__":
    main()
