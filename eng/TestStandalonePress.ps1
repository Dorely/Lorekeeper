# Build from the source archive that a second caller would get. No app install,
# host runtime, profile registry or network access is needed in the scratch tree.
param([switch]$AllowDirty, [switch]$Development)

$ErrorActionPreference = 'Stop'
$pressRoot = Join-Path $PSScriptRoot '../Lorekeeper.Press'
$work = [IO.Directory]::CreateTempSubdirectory('Press-check-').FullName
$previousToolchain = $env:RUSTUP_TOOLCHAIN
Push-Location $pressRoot
try {
    $argsForCargo = @('package', '-p', 'press-engine', '--locked', '--offline', '--no-verify')
    if ($AllowDirty) { $argsForCargo += '--allow-dirty' }
    & cargo @argsForCargo
    if ($LASTEXITCODE) { throw 'Source packaging failed.' }
    $metadata = cargo metadata --locked --offline --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot read workspace metadata.' }
    $version = ($metadata.packages | Where-Object name -eq 'press-engine').version
    $source = Join-Path $metadata.target_directory "package/press-engine-$version.crate"
    $env:RUSTUP_TOOLCHAIN = (rustup show active-toolchain).Split(' ')[0]
    if ($LASTEXITCODE) { throw 'Cannot resolve pinned Rust toolchain.' }
    tar -xf $source -C $work
    if ($LASTEXITCODE) { throw 'Cannot unpack source.' }
    Set-Location (Join-Path $work "press-engine-$version")
    if (Get-ChildItem -File -Recurse -Filter 'print-artifact-profiles*') { throw 'Unexpected vendor registry.' }
    cargo test --locked --offline --quiet
    if ($LASTEXITCODE) { throw 'Isolated engine conformance failed.' }
    $binary = Join-Path $work 'binary'
    ./Package.ps1 -Destination $binary -Development:$Development
    $manifest = Get-Content -LiteralPath (Join-Path $binary 'integrity.json') -Raw | ConvertFrom-Json
    if ($manifest.files.Count + 1 -ne @(Get-ChildItem -LiteralPath $binary -File -Recurse).Count) {
        throw 'Unexpected package file count.'
    }
    foreach ($item in $manifest.files) {
        $file = Get-Item -LiteralPath (Join-Path $binary $item.path)
        if ($file.Length -ne $item.byteLength -or (Get-FileHash -LiteralPath $file.FullName).Hash -ne $item.sha256) {
            throw "Package integrity failure for $($item.path)."
        }
    }
    $sbom = Get-Content -LiteralPath (Join-Path $binary 'sbom.json') -Raw | ConvertFrom-Json
    if (($sbom.packages | Where-Object { $_.source -and !$_.checksum }) -or
        $sbom.assets.Count -ne 17 -or $sbom.packages.name -contains 'lorekeeper-press') {
        throw 'Unexpected standalone dependencies or missing checksums.'
    }
    $exe = Join-Path $binary $(if ($IsWindows) { 'press.exe' } else { 'press' })
    foreach ($name in @('card', 'book')) {
        $job = New-Item -ItemType Directory -Path (Join-Path $work $name)
        Copy-Item -LiteralPath (Join-Path $binary "examples/$name.json") -Destination (Join-Path $job 'job.json')
        $result = & $exe render --job-root $job.FullName | ConvertFrom-Json
        if ($LASTEXITCODE -or $result.sha256 -ne (Get-FileHash -LiteralPath (Join-Path $job 'output.pdf')).Hash) {
            throw "Independent $name render failed."
        }
        Write-Output "$name $($result.pages) page(s) $($result.sha256)"
    }
    $archive = Join-Path $metadata.target_directory "package/press-$version-$([Runtime.InteropServices.RuntimeInformation]::RuntimeIdentifier).tar.gz"
    tar -czf $archive -C $binary .
    if ($LASTEXITCODE) { throw 'Cannot archive the verified runtime.' }
    Get-FileHash -LiteralPath $source, $archive | Format-List
}
finally {
    Pop-Location
    $env:RUSTUP_TOOLCHAIN = $previousToolchain
    $resolved = (Resolve-Path -LiteralPath $work).Path
    if ($resolved -eq $work -and (Split-Path $resolved -Leaf).StartsWith('Press-check-') -and
        (Split-Path $resolved -Parent) -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath())) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
