<#
.SYNOPSIS
  Builds the plugin into dist\custom-game-activity.wasm, or runs its unit
  tests with -Test.

.DESCRIPTION
  Needs plugin-pack (from the same Sunbird tag as Cargo.toml) and wasm-opt
  (binaryen) on PATH, plus rustup; the pinned nightly in rust-toolchain.toml
  is installed on first build.

  Install plugin-pack once with:
    cargo install --locked --git https://github.com/sunbird-tools/sunbird --tag v0.8.2 plugin-pack

  plugin-pack builds plugins that sit in a folder of their own inside a
  workspace, so this sets one up under target\pack: a workspace holding a
  crate that builds this folder's src\lib.rs. Cargo still finds this
  folder's rust-toolchain.toml and .cargo\config.toml from there.

.PARAMETER WasmOpt
  A folder holding wasm-opt.exe, added to PATH for this build.

.PARAMETER Test
  Runs the unit tests on this computer instead of building; needs only
  rustup. They cover the modules that don't call the host (search, protobuf,
  text helpers and the like): the rest needs the SDK's bindings, which only
  build for wasm. The same workspace is set up outside this folder, so
  .cargo\config.toml's wasm target and build-std stay out of it.
#>
[CmdletBinding()]
param([string]$WasmOpt = "", [switch]$Test)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot

# Sets up the workspace in $pack: Cargo.toml, split into the crate's part and
# its release profile (which only counts in a workspace's manifest).
function Write-Workspace([string]$pack) {
  $crate = Join-Path $pack "custom-game-activity"
  New-Item -ItemType Directory -Force $crate | Out-Null
  $manifest = (Get-Content -Raw (Join-Path $root "Cargo.toml")) -replace "`r`n", "`n"
  $at = $manifest.IndexOf("[profile.release]")
  if ($at -lt 0) { throw "Cargo.toml has no [profile.release]" }
  # The path below goes under [lib]; without one the crate would look for
  # src\lib.rs under $pack and fail far less clearly.
  if ($manifest.IndexOf("[lib]") -lt 0) { throw "Cargo.toml has no [lib]" }
  # The crate's modules sit beside lib.rs, so cargo finds them from this path.
  $lib = (Join-Path $root "src\lib.rs") -replace "\\", "/"
  $member = $manifest.Substring(0, $at).Replace("[lib]", "[lib]`npath = `"$lib`"")
  $workspace = "[workspace]`nmembers  = [ `"custom-game-activity`" ]`nresolver = `"3`"`n`n" + $manifest.Substring($at)
  [IO.File]::WriteAllText((Join-Path $crate "Cargo.toml"), $member)
  [IO.File]::WriteAllText((Join-Path $pack "Cargo.toml"), $workspace)
  Copy-Item (Join-Path $root "Cargo.lock") (Join-Path $pack "Cargo.lock") -Force
  return $crate
}

if ($Test) {
  # Outside this folder rustup doesn't see rust-toolchain.toml either, so the
  # pinned nightly is named.
  $toolchain = Get-Content -Raw (Join-Path $root "rust-toolchain.toml")
  if ($toolchain -notmatch 'channel\s*=\s*"([^"]+)"') { throw "rust-toolchain.toml has no channel" }
  $channel = $Matches[1]
  $pack = Join-Path ([IO.Path]::GetTempPath()) "custom-game-activity-test"
  Write-Workspace $pack | Out-Null
  # Put back as it was afterwards, so the caller's session keeps its own.
  $oldTarget = $env:CARGO_TARGET_DIR
  $env:CARGO_TARGET_DIR = Join-Path $root "target\host"
  Push-Location $pack
  try {
    & cargo "+$channel" test --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed (exit $LASTEXITCODE)" }
  } finally {
    Pop-Location
    $env:CARGO_TARGET_DIR = $oldTarget
  }
  return
}

# PATH and CARGO_TARGET_DIR are put back as they were once the build ends,
# so running this again doesn't keep growing PATH.
$oldPath = $env:Path
$oldTarget = $env:CARGO_TARGET_DIR
try {
  if ($WasmOpt) { $env:Path = "$WasmOpt;$env:Path" }

  foreach ($tool in "plugin-pack", "wasm-opt") {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
      throw "$tool isn't on PATH. See the notes at the top of this script."
    }
  }

  $pack = Join-Path $root "target\pack"
  $crate = Write-Workspace $pack

  $env:CARGO_TARGET_DIR = Join-Path $root "target"
  & plugin-pack $crate --out (Join-Path $root "dist")
  if ($LASTEXITCODE -ne 0) { throw "plugin-pack failed (exit $LASTEXITCODE)" }
} finally {
  $env:Path = $oldPath
  $env:CARGO_TARGET_DIR = $oldTarget
}
# Keep the lock file in step if cargo changed it.
Copy-Item (Join-Path $pack "Cargo.lock") (Join-Path $root "Cargo.lock") -Force

# The plugin repository index Sunbird's Plugin Catalog reads when a user adds
# the GitHub repo (steb-git/custom-game-activity): the latest release's
# external.json. Upload it with the .wasm on every release; the sha256 must
# match that .wasm, or Sunbird refuses the download. The url names this
# version's own copy on the `rust` release (custom-game-activity-<version>.wasm,
# kept there beside the newer ones): Sunbird keeps an index it read until the
# catalog is refreshed, and a url to a file each release replaces would then
# fetch a newer .wasm that doesn't match the old sha256. Upload both .wasm
# files (the versioned one is in dist\catalog) and external.json.
$version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$wasm = Join-Path $root "dist\custom-game-activity.wasm"
$index = @(
  [ordered]@{
    name        = "custom-game-activity"
    description = "Show any game as your Playing status, with game search, console badges and custom titles"
    platform    = "desktop"
    format      = "wasm"
    url         = "https://github.com/steb-git/custom-game-activity/releases/download/rust/custom-game-activity-$version.wasm"
    sha256      = (Get-FileHash $wasm -Algorithm SHA256).Hash.ToLowerInvariant()
  }
)
$json = ConvertTo-Json -InputObject $index -Depth 3
[IO.File]::WriteAllText((Join-Path $root "dist\external.json"), $json + "`n")
# In its own folder: installed by hand (+File), Sunbird names a plugin after
# its file, so this copy would install as a second plugin, custom-game-activity-<version>.
$catalog = Join-Path $root "dist\catalog"
New-Item -ItemType Directory -Force $catalog | Out-Null
Copy-Item $wasm (Join-Path $catalog "custom-game-activity-$version.wasm") -Force
Write-Host "Built $wasm and dist\external.json"
