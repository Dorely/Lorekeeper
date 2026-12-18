# Run from an unpacked source crate, with locked dependencies cached.
param([Parameter(Mandatory)][string]$Destination, [switch]$Development)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'PressResources.ps1')
$root = [IO.Path]::GetFullPath($Destination)
if (Test-Path -LiteralPath $root) { throw 'Choose a new directory for the package.' }

Push-Location $PSScriptRoot
try {
    $metadata = cargo metadata --offline --locked --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot read the locked package metadata.' }
    $checksums = Get-PressChecksums -PressRoot $PSScriptRoot -Metadata $metadata -LocalPackages @('press-engine')
    $build = @('build', '--offline', '--locked', '--bin', 'press')
    $profile = 'debug'
    if (-not $Development) { $build += '--release'; $profile = 'release' }
    & cargo @build
    if ($LASTEXITCODE) { throw 'Standalone build failed.' }
    $name = if ($env:OS -eq 'Windows_NT') { 'press.exe' } else { 'press' }
    $exe = Join-Path $metadata.target_directory "$profile/$name"
    $description = & $exe describe --json | ConvertFrom-Json
    $engine = $metadata.packages | Where-Object name -eq 'press-engine'
    if ($LASTEXITCODE -or $description.engineVersion -ne $engine.version -or $description.jobVersion -ne 1) {
        throw 'Engine and schema versions disagree.'
    }

    New-Item -ItemType Directory -Path $root | Out-Null
    Copy-Item -LiteralPath $exe -Destination $root
    foreach ($item in @('LICENSE', 'licenses', 'README.md', 'job-v1.schema.json', 'examples')) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $item) -Destination $root -Recurse
    }
    Write-PressResources -RuntimeRoot $root -Metadata $metadata -LockedChecksums $checksums
    $files = @(Get-ChildItem -LiteralPath $root -File -Recurse | Sort-Object FullName | ForEach-Object {
        [ordered]@{
            path = $_.FullName.Substring($root.Length + 1).Replace('\', '/')
            sha256 = Get-Sha256Hex -Path $_.FullName
            byteLength = $_.Length
        }
    })
    $manifest = [ordered]@{ engineVersion = $engine.version; jobVersion = 1; files = $files }
    [IO.File]::WriteAllText((Join-Path $root 'integrity.json'), ($manifest | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))
}
finally {
    Pop-Location
}
