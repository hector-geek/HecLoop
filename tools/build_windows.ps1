# Run from x64 Developer PowerShell. This script does not publish anything.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
function Invoke-Checked([string]$Tool, [string[]]$Arguments) {
    & $Tool @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Tool failed ($LASTEXITCODE)" }
}
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
$previousPath = $env:PATH
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    foreach ($tool in 'rustup', 'rustc', 'cargo', 'python') {
        if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "Missing $tool" }
    }
    if (-not [Environment]::Is64BitOperatingSystem) { throw 'Windows x64 is required' }
    if (-not (Get-Command rc.exe -ErrorAction SilentlyContinue)) {
        $sdk = Get-ChildItem ("{0}\Windows Kits\10\bin" -f [Environment]::GetFolderPath('ProgramFilesX86')) -Directory |
            Where-Object { $_.Name -match '^10\.0\.\d+\.\d+$' -and (Test-Path "$($_.FullName)\x64\rc.exe") } |
            Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
        if (-not $sdk) { throw 'Install the Windows SDK resource compiler' }
        $env:PATH = "$($sdk.FullName)\x64;$env:PATH"
    }
    $target = 'x86_64-pc-windows-msvc'
    Invoke-Checked python @('-c', 'import sys; sys.exit(sys.version_info < (3,11))')
    Invoke-Checked rustup @('target','add',$target)
    Invoke-Checked rustup @('component','add','rustfmt','clippy')
    $env:CARGO_ENCODED_RUSTFLAGS = @('-Ctarget-feature=+crt-static', '-Clink-arg=/Brepro', '-Clink-arg=/DEBUG:NONE',
        "--remap-path-prefix=$($PWD.Path)=.", "--remap-path-prefix=$HOME=rust") -join [char]31
    Invoke-Checked python @('tools/test_release.py')
    Invoke-Checked python @('tools/handbook.py','check')
    Invoke-Checked python @('tools/release_preflight.py')
    Invoke-Checked cargo @('fmt','--all','--','--check')
    Invoke-Checked cargo @('fetch','--locked','--target',$target)
    Invoke-Checked cargo @('clippy','--frozen','--target',$target,'--all-targets','--all-features','--','-D','warnings')
    Invoke-Checked cargo @('test','--frozen','--target',$target,'--release','--all-targets','--','--test-threads=1')
    Invoke-Checked cargo @('build','--frozen','--target',$target,'--release','--bin','HecLoop')
    $exe = "target\$target\release\HecLoop.exe"
    $vi = (Get-Item $exe).VersionInfo
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(\d+\.\d+\.\d+)"$').Matches[0].Groups[1].Value
    if ($vi.FileVersion -cne "$version.0" -or $vi.ProductVersion -cne "$version.0" -or
        $vi.CompanyName -cne 'Hector Geek' -or $vi.FileDescription -cne 'HecLoop' -or
        $vi.ProductName -cne 'HecLoop' -or $vi.InternalName -cne 'HecLoop' -or
        $vi.OriginalFilename -cne 'HecLoop.exe' -or $vi.LegalCopyright -cne 'Copyright (c) 2026 Hector Geek') {
        throw 'Unexpected Windows version resources'
    }
    Invoke-Checked python @('tools/package_windows.py',$exe)
    $digest = (Get-FileHash dist/HecLoop.exe -Algorithm SHA256).Hash.ToLowerInvariant()
    if ((Get-Content dist/SHA256.txt -Raw).Trim() -cne "$digest  HecLoop.exe") { throw 'SHA-256 mismatch' }
    Write-Output "dist/HecLoop.exe  $digest"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    $env:PATH = $previousPath
    Pop-Location
}
