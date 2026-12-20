param(
    [Parameter(Mandatory = $true)][string]$PressProjectDirectory,
    [Parameter(Mandatory = $true)][string]$RuntimeDirectory,
    [Parameter(Mandatory = $true)][ValidateSet("Debug", "Release")][string]$Configuration
)

$ErrorActionPreference = "Stop"
$runningWindows = $env:OS -eq "Windows_NT"
$pressRoot = [IO.Path]::GetFullPath($PressProjectDirectory)
$runtimeRoot = [IO.Path]::GetFullPath($RuntimeDirectory)
$repositoryRoot = [IO.Path]::GetFullPath((Join-Path $pressRoot ".."))
if (-not $runtimeRoot.StartsWith($repositoryRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw "The Press runtime output must remain inside the Lorekeeper repository."
}

. (Join-Path $pressRoot "engine/PressResources.ps1")

$cargoArguments = @("build", "--locked", "-p", "lorekeeper-press")
$cargoProfile = "debug"
if ($Configuration -eq "Release") {
    $cargoArguments += "--release"
    $cargoProfile = "release"
}

Push-Location $pressRoot
try {
    & cargo @cargoArguments
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    & cargo rustc --locked -p lorekeeper-press --lib --release --target wasm32-unknown-unknown --crate-type cdylib
    if ($LASTEXITCODE -ne 0) { throw "Press editor build failed with exit code $LASTEXITCODE" }
    $metadata = (& cargo metadata --locked --format-version 1 | ConvertFrom-Json)
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed with exit code $LASTEXITCODE" }
}
finally {
    Pop-Location
}

$lockedChecksums = Get-PressChecksums -PressRoot $pressRoot -Metadata $metadata -LocalPackages @('lorekeeper-press', 'press-engine')

if (Test-Path -LiteralPath $runtimeRoot) {
    $resolvedRuntime = [IO.Path]::GetFullPath((Resolve-Path -LiteralPath $runtimeRoot).Path)
    if ($resolvedRuntime -ne $runtimeRoot) { throw "Refusing to replace an unexpected Press runtime path." }
    Remove-Item -LiteralPath $runtimeRoot -Recurse -Force
}
New-Item -ItemType Directory -Path $runtimeRoot | Out-Null

$executableName = if ($runningWindows) { "lorekeeper-press.exe" } else { "lorekeeper-press" }
$executable = Join-Path $pressRoot "target/$cargoProfile/$executableName"
if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) { throw "The native Press executable was not produced." }
Copy-Item -LiteralPath $executable -Destination (Join-Path $runtimeRoot $executableName)

Copy-Item -LiteralPath (Join-Path $metadata.target_directory 'wasm32-unknown-unknown/release/lorekeeper_press.wasm') -Destination (Join-Path $runtimeRoot 'editor.wasm')
Write-PressResources -RuntimeRoot $runtimeRoot -Metadata $metadata -LockedChecksums $lockedChecksums -EditorFonts (Join-Path $repositoryRoot 'Lorekeeper/wwwroot/fonts')

$descriptionText = & (Join-Path $runtimeRoot $executableName) describe --json
if ($LASTEXITCODE -ne 0) { throw "The built Press renderer did not provide its capability contract." }
$description = $descriptionText | ConvertFrom-Json
if ($description.engineVersion -ne "1.2.0" -or !$description.capabilities.documentTypography -or $description.protocolVersion -ne 15 -or [string]::IsNullOrWhiteSpace($description.rendererVersion) -or
    [string]::IsNullOrWhiteSpace($description.printArtifactProfileRegistryVersion) -or
    [string]::IsNullOrWhiteSpace($description.printArtifactProfileRegistrySha256)) {
    throw "The built Press renderer returned an invalid capability contract."
}

$files = @(Get-ChildItem -LiteralPath $runtimeRoot -Recurse -File | Sort-Object FullName | ForEach-Object {
    [ordered]@{
        relativePath = $_.FullName.Substring($runtimeRoot.Length + 1).Replace('\', '/')
        byteLength = $_.Length
        sha256 = Get-Sha256Hex -Path $_.FullName
    }
})
$architecture = switch ($env:PROCESSOR_ARCHITECTURE) {
    "AMD64" { "x64" }
    "ARM64" { "arm64" }
    "x86" { "x86" }
    default { [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString().ToLowerInvariant() }
}
$manifest = [ordered]@{
    schemaVersion = 3
    platform = if ($runningWindows) {
        "windows"
    } elseif ([Runtime.InteropServices.RuntimeInformation]::IsOSPlatform([Runtime.InteropServices.OSPlatform]::OSX)) {
        "macos"
    } elseif ([Runtime.InteropServices.RuntimeInformation]::IsOSPlatform([Runtime.InteropServices.OSPlatform]::Linux)) {
        "linux"
    } else {
        "unsupported"
    }
    architecture = $architecture
    description = $description
    files = $files
}
[IO.File]::WriteAllText(
    (Join-Path $runtimeRoot "lorekeeper-press-runtime.json"),
    ($manifest | ConvertTo-Json -Depth 16),
    [Text.UTF8Encoding]::new($false))
