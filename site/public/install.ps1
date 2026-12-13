# Shiv one-line installer & updater for Windows (PowerShell).
#
# Usage:
#   irm https://baxter-society.github.io/shiv/install.ps1 | iex
#
# Options (when invoked as a script):
#   -Version <tag>   Install a specific release tag (e.g. v0.30.0)
#   -Portable        Install standalone portable shiv.exe into %LOCALAPPDATA%\Shiv
#   -Uninstall       Uninstall Shiv (leaves Deadlock mods and config untouched)

[CmdletBinding()]
param(
    [string]$Version = "",
    [switch]$Portable,
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$Repo = "baxter-society/shiv"
$ApiUrl = "https://api.github.com/repos/$Repo/releases/latest"
$DownloadBase = "https://github.com/$Repo/releases/download"
$PortableDir = Join-Path $env:LOCALAPPDATA "Shiv"
$Headers = @{ "User-Agent" = "shiv-installer" }

function Get-RawUserPath {
    $Key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $false)
    if (-not $Key) { return "" }
    try {
        $Val = $Key.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        if ($null -eq $Val) { return "" }
        return [string]$Val
    } finally {
        $Key.Close()
    }
}

function Set-RawUserPath([string]$Value) {
    $Key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
    if (-not $Key) {
        $Key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Environment")
    }
    try {
        $Key.SetValue("Path", $Value, [Microsoft.Win32.RegistryValueKind]::ExpandString)
    } finally {
        $Key.Close()
    }
}

function Add-UserPathEntry([string]$Dir) {
    $Current = Get-RawUserPath
    $Parts = $Current.Split(";") | Where-Object { $_ -and $_.Trim() -ne "" }
    if ($Parts | Where-Object { $_.TrimEnd("\") -ieq $Dir.TrimEnd("\") }) {
        return
    }
    $NewPath = if ($Parts.Count -gt 0) { ($Parts + $Dir) -join ";" } else { $Dir }
    Set-RawUserPath $NewPath
    if ($env:Path -notlike "*$Dir*") {
        $env:Path = "$env:Path;$Dir"
    }
}

function Remove-UserPathEntry([string]$Dir) {
    $Current = Get-RawUserPath
    if (-not $Current) { return }
    $Filtered = $Current.Split(";") | Where-Object {
        $_ -and $_.Trim() -ne "" -and ($_.TrimEnd("\") -ine $Dir.TrimEnd("\"))
    }
    Set-RawUserPath ($Filtered -join ";")
}

function Verify-Sha256([string]$FilePath, [string]$ShaFilePath) {
    $Line = (Get-Content -Path $ShaFilePath -TotalCount 1).Trim()
    if (-not $Line) {
        throw "Checksum file is empty: $ShaFilePath"
    }
    $Expected = ($Line -split "\s+")[0].ToLowerInvariant()
    $Actual = (Get-FileHash -Path $FilePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Actual -ne $Expected) {
        throw "SHA-256 verification failed for $(Split-Path -Leaf $FilePath) (expected $Expected, got $Actual)"
    }
}

function Resolve-Tag([string]$Requested) {
    if ($Requested) {
        $Tag = if ($Requested.StartsWith("v")) { $Requested } else { "v$Requested" }
    } else {
        $Release = Invoke-RestMethod -Uri $ApiUrl -Headers $Headers
        $Tag = $Release.tag_name
    }
    if (-not $Tag -or $Tag -notmatch "^v[0-9][0-9A-Za-z._-]*$") {
        throw "Invalid release tag: $Tag"
    }
    return $Tag
}

if ($Uninstall) {
    $Uninstaller = Join-Path $env:LOCALAPPDATA "Programs\Shiv\unins000.exe"
    if (Test-Path $Uninstaller) {
        Write-Host "Running Shiv uninstaller..."
        $Proc = Start-Process -FilePath $Uninstaller -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART" -Wait -PassThru
        if ($Proc.ExitCode -ne 0) {
            throw "Uninstaller exited with code $($Proc.ExitCode)"
        }
        Write-Host "Shiv uninstalled."
        return
    }
    $PortableExe = Join-Path $PortableDir "shiv.exe"
    if (Test-Path $PortableExe) {
        Remove-Item -Force $PortableExe
        Remove-UserPathEntry $PortableDir
        Write-Host "Removed portable Shiv from $PortableDir."
        return
    }
    Write-Host "No Shiv installation found."
    return
}

$Tag = Resolve-Tag $Version
$Ver = $Tag.TrimStart("v")
$Asset = if ($Portable) { "Shiv-$Ver-x64-portable.exe" } else { "Shiv-$Ver-x64-setup.exe" }
$Url = "$DownloadBase/$Tag/$Asset"

$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("shiv-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TempDir | Out-Null

try {
    $BinPath = Join-Path $TempDir $Asset
    $ShaPath = "$BinPath.sha256"

    Write-Host "Downloading $Asset..."
    Invoke-WebRequest -Uri $Url -OutFile $BinPath -Headers $Headers
    Invoke-WebRequest -Uri "$Url.sha256" -OutFile $ShaPath -Headers $Headers
    Verify-Sha256 $BinPath $ShaPath
    Write-Host "Verified SHA-256 checksum."

    if ($Portable) {
        New-Item -ItemType Directory -Force -Path $PortableDir | Out-Null
        $Dest = Join-Path $PortableDir "shiv.exe"
        Copy-Item -Force $BinPath $Dest
        Add-UserPathEntry $PortableDir
        Write-Host "Installed portable Shiv $Tag to $Dest"
    } else {
        Write-Host "Installing Shiv $Tag..."
        $Proc = Start-Process -FilePath $BinPath -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TASKS="registeruri,addtopath"' -Wait -PassThru
        if ($Proc.ExitCode -ne 0) {
            throw "Installer exited with code $($Proc.ExitCode)"
        }
        Write-Host "Installed Shiv $Tag."
    }

    Write-Host "Open a new terminal and run 'shiv status' to verify the CLI."
} finally {
    Remove-Item -Recurse -Force $TempDir -ErrorAction SilentlyContinue
}
