"""Linux smoke build with the Rust MSVC target, LLVM and MinGW-w64 CRT.
No downloads, no publication. Native Windows builds use build_windows.ps1.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"


def run(*args):
    subprocess.run(args, check=True, cwd=ROOT)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("libdir", type=Path, help="MinGW-w64 x64 library directory")
    parser.add_argument("--runner", type=Path, help="Run release tests with wine64")
    args = parser.parse_args()
    lib = args.libdir.resolve(strict=True)
    if not (lib / "crt2.o").is_file():
        parser.error("missing x64 CRT")
    zig = json.loads(subprocess.check_output(["zig", "env"]))
    if zig["version"] != "0.13.0":
        parser.error("this recipe needs Zig 0.13.0")
    src = Path(zig["lib_dir"]).resolve()
    out = ROOT / "target" / "cross-libs"
    out.mkdir(parents=True, exist_ok=True)
    for ar in lib.glob("lib*.a"):
        name = out / (ar.name[3:-2] + ".lib")
        if not name.exists():
            name.symlink_to(ar)
        if name.resolve() != ar.resolve():
            parser.error("inconsistent import libraries, use an empty target directory")
    alias = out / "liblibcmt.a"
    if not alias.exists():
        alias.symlink_to("msvcrt.lib")
    for mode, unit, obj in [("build-obj", "compiler_rt/stack_probe.zig", "stack.obj"),
                            ("build-lib", "c.zig", "zigcrt.lib")]:
        run("zig", mode, src / unit, "-target", "x86_64-windows-msvc",
            "-OReleaseSmall", f"-femit-bin={out / obj}")
    run("zig", "c++", "-target", "x86_64-windows-msvc", "-O2", "-g0",
        "-fno-exceptions", "-fno-threadsafe-statics", "-fno-rtti", "-ffunction-sections",
        "-fdata-sections", "-c", "tools/msvc_typeinfo.cc", "-o", out / "descriptor.obj")
    linker = [lib / "crt2.o", "mingw32.lib", "mingwex.lib", "msvcrt.lib", "/lldmingw",
              out / "stack.obj", "/alternatename:___chkstk_ms=__chkstk", "zigcrt.lib",
              out / "descriptor.obj", "/debug:none", "/nodefaultlib:libcmt",
              "/nodefaultlib:libvcruntime", "/nodefaultlib:libucrt"]
    flags = ["-Ctarget-feature=+crt-static", f"-Lnative={out}",
             f"--remap-path-prefix={ROOT.parent}=.", f"--remap-path-prefix={Path.home()}=rust"]
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    flags.append(f"--remap-path-prefix={cargo_home}=cargo")
    flags.extend(f"-Clink-arg={arg}" for arg in linker)
    os.environ["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    os.environ["CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER"] = "rust-lld"
    common = ["--frozen", "--release", "--target", TARGET]
    if args.runner:
        os.environ["CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER"] = str(args.runner.resolve())
        run("cargo", "test", *common, "--all-targets", "--", "--test-threads=1")
    run("cargo", "build", *common, "--bin", "HecLoop")
    binary = ROOT / "target" / TARGET / "release" / "HecLoop.exe"
    run("python3", "tools/package_windows.py", binary)


if __name__ == "__main__":
    main()
