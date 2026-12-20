$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$version = if ($env:RIPCORD_VERSION) { $env:RIPCORD_VERSION } else { 'latest' }
$repo = 'https://github.com/heliab125/Ripcord'
$base = if ($env:RIPCORD_BASE_URL) {
    $env:RIPCORD_BASE_URL.TrimEnd('/')
} elseif ($version -eq 'latest') {
    "$repo/releases/latest/download"
} else {
    "$repo/releases/download/$version"
}
$bin = if ($env:RIPCORD_INSTALL_DIR) {
    $env:RIPCORD_INSTALL_DIR
} else {
    Join-Path $env:LOCALAPPDATA 'Ripcord\bin'
}
$assets = @('ripcord-x86_64-pc-windows-gnu.zip', 'ripcord-x86_64-pc-windows-msvc.zip')
$bin = [IO.Directory]::CreateDirectory($bin).FullName
$stage = [IO.Directory]::CreateDirectory((Join-Path $bin ([IO.Path]::GetRandomFileName()))).FullName
try {
    $destination = Join-Path $bin 'ripcord.exe'
    $archive = $null
    $asset = $null
    foreach ($candidate in $assets) {
        $target = Join-Path $stage $candidate
        try {
            Invoke-WebRequest -UseBasicParsing -Uri "$base/$candidate" -OutFile $target
            $archive = $target
            $asset = $candidate
            break
        } catch {
            $status = $null
            try { $status = [int]$_.Exception.Response.StatusCode } catch {}
            if (@(404, 410) -contains $status) { continue }
            throw
        }
    }

    if ($archive) {
        $manifest = Join-Path $stage 'SHA256SUMS'
        Invoke-WebRequest -UseBasicParsing -Uri "$base/SHA256SUMS" -OutFile $manifest
        $pattern = '^([0-9a-fA-F]{64})\s+\*?(?:\./)?' + [regex]::Escape($asset) + '$'
        $expected = @(foreach ($line in Get-Content -LiteralPath $manifest) {
            if ($line -cmatch $pattern) { $Matches[1] }
        })
        if ($expected.Count -ne 1) { throw "Missing or invalid SHA256SUMS entry for $asset." }
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash
        if ($hash -ne $expected[0]) { throw "SHA256 mismatch for $asset." }
        Write-Output "SHA256 verified: $asset"

        $unpacked = Join-Path $stage 'unpacked'
        Expand-Archive -LiteralPath $archive -DestinationPath $unpacked
        $files = @(Get-ChildItem -LiteralPath $unpacked -Recurse -File -Filter 'ripcord.exe')
        if ($files.Count -ne 1 -or $files[0].Length -eq 0) {
            throw "Expected one ripcord.exe in $asset."
        }
        if ([IO.File]::Exists($destination)) {
            [IO.File]::Replace($files[0].FullName, $destination, (Join-Path $stage 'previous.exe'))
        } else {
            [IO.File]::Move($files[0].FullName, $destination)
        }
        Write-Output "Installed $destination"
    } else {
        $cargo = Get-Command cargo -ErrorAction SilentlyContinue
        if (-not $cargo) {
            throw "No prebuilt Windows archive available for $version at $base, and Cargo is not installed to build from source."
        }
        Write-Output "No prebuilt Windows archive available for $version; building Ripcord from source with Cargo."
        $buildRoot = Join-Path $stage 'build'
        $cargoArgs = @('install', '--locked', '--git', $repo, '--root', $buildRoot)
        if ($version -ne 'latest') { $cargoArgs += @('--tag', $version) }
        & cargo @cargoArgs
        if ($LASTEXITCODE -ne 0) { throw "cargo install failed with exit code $LASTEXITCODE." }
        $built = Join-Path $buildRoot 'bin\ripcord.exe'
        if (-not (Test-Path -LiteralPath $built)) { throw "Built binary not found at $built." }
        if ([IO.File]::Exists($destination)) {
            [IO.File]::Replace($built, $destination, (Join-Path $stage 'previous-built.exe'))
        } else {
            [IO.File]::Move($built, $destination)
        }
        Write-Output "Installed $destination"
    }
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
}
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($userPath -split ';') -notcontains $bin) {
    Write-Warning 'The install directory is not on your user PATH. For this session, run:'
    Write-Output ('$env:Path = ''' + $bin.Replace("'", "''") + ';'' + $env:Path')
}
Write-Output 'Next step: ripcord doctor'
