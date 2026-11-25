# Fray Windows PowerShell Installer
# Usage: iwr -useb https://raw.githubusercontent.com/Realdhiru/fray/main/install.ps1 | iex
$ErrorActionPreference = "Stop"

$repo = "Realdhiru/fray"
$binName = "fray.exe"
$installDir = "$env:USERPROFILE\.local\bin"
if ($env:BIN_DIR) {
    $installDir = $env:BIN_DIR
}

$target = "x86_64-pc-windows-msvc"
$tag = if ($env:FRAY_VERSION) { $env:FRAY_VERSION } else { "latest" }

if ($tag -eq "latest") {
    $releaseUrl = "https://github.com/$repo/releases/latest/download"
} else {
    $releaseUrl = "https://github.com/$repo/releases/download/$tag"
}

$archiveName = "fray-$target.zip"
$downloadUrl = "$releaseUrl/$archiveName"
$checksumUrl = "$releaseUrl/checksums.sha256"

$tmpDir = [System.IO.Path]::Combine([System.IO.Path]::GetTempPath(), [System.Guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $tmpDir | Out-Null

try {
    Write-Host "==> Downloading fray AI music stem separator ($target)..." -ForegroundColor Cyan
    $zipPath = Join-Path $tmpDir $archiveName
    Invoke-WebRequest -Uri $downloadUrl -OutFile $zipPath -UseBasicParsing

    # Verify SHA-256
    try {
        $checksumPath = Join-Path $tmpDir "checksums.sha256"
        Invoke-WebRequest -Uri $checksumUrl -OutFile $checksumPath -UseBasicParsing
        $checksumContent = Get-Content $checksumPath
        $expectedLine = $checksumContent | Select-String $archiveName
        if ($expectedLine) {
            $expectedHash = ($expectedLine -split "\s+")[0].Trim().ToLower()
            $actualHash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLower()
            if ($expectedHash -ne $actualHash) {
                Write-Error "Checksum verification failed! Expected: $expectedHash, got: $actualHash"
                exit 1
            }
            Write-Host "    Checksum OK: $actualHash" -ForegroundColor Green
        }
    } catch {
        Write-Warning "Could not verify checksum file; proceeding with installation."
    }

    # Extract
    Expand-Archive -Path $zipPath -DestinationPath $tmpDir -Force

    if (-not (Test-Path $installDir)) {
        New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    }

    $sourceExe = Join-Path $tmpDir $binName
    if (-not (Test-Path $sourceExe)) {
        $sourceExe = Join-Path $tmpDir "fray.exe"
    }

    $destExe = Join-Path $installDir $binName
    Copy-Item -Path $sourceExe -Destination $destExe -Force

    Write-Host "==> Successfully installed fray to $destExe" -ForegroundColor Green

    # Check PATH
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($userPath -notlike "*$installDir*") {
        Write-Host ""
        Write-Host "Notice: $installDir is not in your User PATH." -ForegroundColor Yellow
        Write-Host "Adding $installDir to your User PATH..." -ForegroundColor Cyan
        [Environment]::SetEnvironmentVariable("Path", "$userPath;$installDir", "User")
        $env:Path = "$env:Path;$installDir"
    }

    Write-Host "Run 'fray' to launch the interactive terminal interface." -ForegroundColor Cyan
} finally {
    Remove-Item -Recurse -Force $tmpDir -ErrorAction SilentlyContinue
}
