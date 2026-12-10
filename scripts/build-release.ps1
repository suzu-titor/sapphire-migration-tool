param(
    [string]$Iscc = 'ISCC.exe',
    [string]$Toolchain = 'stable',
    [string]$ReleaseVersion = '0.1.0-alpha.1'
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
if ($ReleaseVersion -notmatch '^\d+\.\d+\.\d+-alpha\.\d+$') { throw 'Expected an alpha release version.' }
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
$previousTarget = $env:CARGO_TARGET_DIR
try {
    $root = (Get-Location).Path
    # Strip build-machine paths from shipped executables and panic locations.
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "--remap-path-prefix=$root=/sapphire",
        "--remap-path-prefix=$env:USERPROFILE=/builder",
        '-C', 'debuginfo=0'
    ) -join [char]31
    $env:CARGO_TARGET_DIR = Join-Path $root 'target/release-package'
    & cargo "+$Toolchain" build --release --locked --all-features --bins
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    # Refuse stale staging contents instead of accidentally shipping local files.
    if (Test-Path target/package) { throw 'Move the previous target/package directory before rebuilding.' }
    New-Item -ItemType Directory -Force target/package, dist | Out-Null
    foreach ($name in 'sapphire.exe','sapphire-cli.exe','sapphire-media-worker.exe') {
        Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR "release/$name") -Destination target/package
    }
    foreach ($name in 'LICENSE','README.md','SECURITY.md','STATUS.md','CHANGELOG.md','CONTRIBUTING.md','Cargo.toml') {
        Copy-Item -LiteralPath $name -Destination target/package
    }
    Copy-Item -LiteralPath licenses -Destination target/package -Recurse
    Copy-Item -LiteralPath assets -Destination target/package -Recurse
    Copy-Item -LiteralPath docs -Destination target/package -Recurse
    Copy-Item -LiteralPath installer/preview.txt -Destination target/package/PREVIEW.txt
    & $Iscc "/DReleaseVersion=$ReleaseVersion" installer/sapphire.iss
    if ($LASTEXITCODE -ne 0) { throw 'Installer compilation failed.' }
    $zip = "dist/Sapphire-$ReleaseVersion-windows-x64-portable.zip"
    Compress-Archive -Path target/package/* -DestinationPath $zip -Force
    $sums = foreach ($path in "dist/Sapphire-$ReleaseVersion-windows-x64-setup.exe", $zip) {
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash.ToLowerInvariant()
        "$hash  $([IO.Path]::GetFileName($path))"
    }
    [IO.File]::WriteAllLines((Join-Path $root 'dist/SHA256SUMS.txt'), $sums)
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    $env:CARGO_TARGET_DIR = $previousTarget
}
