<#
.SYNOPSIS
  Builds the plugin into dist\custom-game-activity.wasm.

.DESCRIPTION
  Needs plugin-pack (from the same Sunbird rev as Cargo.toml) and wasm-opt
  (binaryen) on PATH, plus rustup; the pinned nightly in rust-toolchain.toml
  is installed on first build.

  Install plugin-pack once with:
    cargo install --locked --git https://github.com/sunbird-tools/sunbird --rev 27b7f5173fbaec8bda1d695fac4fabe37891c72a plugin-pack

  plugin-pack builds plugins that sit in a folder of their own inside a
  workspace, so this sets one up under target\pack: a workspace holding a
  crate that builds this folder's src\lib.rs. Cargo still finds this
  folder's rust-toolchain.toml and .cargo\config.toml from there.

.PARAMETER WasmOpt
  A folder holding wasm-opt.exe, added to PATH for this build.
#>
[CmdletBinding()]
param([string]$WasmOpt = "")

$ErrorActionPreference = "Stop"
if ($WasmOpt) { $env:Path = "$WasmOpt;$env:Path" }

foreach ($tool in "plugin-pack", "wasm-opt") {
  if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
    throw "$tool isn't on PATH. See the notes at the top of this script."
  }
}

$root = $PSScriptRoot
$pack = Join-Path $root "target\pack"
$crate = Join-Path $pack "custom-game-activity"
New-Item -ItemType Directory -Force $crate | Out-Null

# Cargo.toml, split into the crate's part and its release profile (which
# only counts in a workspace's manifest).
$manifest = (Get-Content -Raw (Join-Path $root "Cargo.toml")) -replace "`r`n", "`n"
$at = $manifest.IndexOf("[profile.release]")
if ($at -lt 0) { throw "Cargo.toml has no [profile.release]" }
$lib = (Join-Path $root "src\lib.rs") -replace "\\", "/"
$member = $manifest.Substring(0, $at).Replace("[lib]", "[lib]`npath = `"$lib`"")
$workspace = "[workspace]`nmembers  = [ `"custom-game-activity`" ]`nresolver = `"3`"`n`n" + $manifest.Substring($at)
[IO.File]::WriteAllText((Join-Path $crate "Cargo.toml"), $member)
[IO.File]::WriteAllText((Join-Path $pack "Cargo.toml"), $workspace)
Copy-Item (Join-Path $root "Cargo.lock") (Join-Path $pack "Cargo.lock") -Force

$env:CARGO_TARGET_DIR = Join-Path $root "target"
try {
  & plugin-pack $crate --out (Join-Path $root "dist")
  if ($LASTEXITCODE -ne 0) { throw "plugin-pack failed (exit $LASTEXITCODE)" }
} finally {
  Remove-Item Env:CARGO_TARGET_DIR
}
# Keep the lock file in step if cargo changed it.
Copy-Item (Join-Path $pack "Cargo.lock") (Join-Path $root "Cargo.lock") -Force
Write-Host "Built $(Join-Path $root 'dist\custom-game-activity.wasm')"
