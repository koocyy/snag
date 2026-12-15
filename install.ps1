# Install snag on Windows (PowerShell):
#   irm https://raw.githubusercontent.com/koocyy/snag/main/install.ps1 | iex
#
# Downloads the latest release, checks its SHA-256 checksum, puts snag.exe in
# %LOCALAPPDATA%\Programs\snag and adds that folder to your user PATH.
# Settings (set them first, e.g. $env:SNAG_VERSION = '0.1.0'):
#   SNAG_VERSION       install that version instead of the latest
#   SNAG_INSTALL_DIR   install there instead
#   SNAG_NO_PATH=1     don't change PATH

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $repo = 'koocyy/snag'
    $name = 'snag-x86_64-pc-windows-msvc'
    if ($env:SNAG_VERSION) {
        $base = "https://github.com/$repo/releases/download/v$($env:SNAG_VERSION.TrimStart('v'))"
    } else {
        $base = "https://github.com/$repo/releases/latest/download"
    }
    $dir = $env:SNAG_INSTALL_DIR
    if (-not $dir) { $dir = Join-Path $env:LOCALAPPDATA 'Programs\snag' }

    function Get-Download($url, $file) {
        try {
            if ($file) { Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file }
            else { Invoke-WebRequest -UseBasicParsing -Uri $url }
        } catch {
            throw "snag: download failed: $url ($($_.Exception.Message))"
        }
    }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("snag-install-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        Write-Host "snag: downloading $name"
        $zip = Join-Path $tmp "$name.zip"
        Get-Download "$base/$name.zip" $zip
        $sums = (Get-Download "$base/SHA256SUMS").Content
        if ($sums -is [byte[]]) { $sums = [Text.Encoding]::UTF8.GetString($sums) }

        $line = $sums -split "`n" | Where-Object { $_ -match " $([regex]::Escape("$name.zip"))\s*$" } | Select-Object -First 1
        if (-not $line) { throw "snag: no checksum for $name.zip" }
        $want = ($line -split '\s+')[0]
        $got = (Get-FileHash -Algorithm SHA256 -Path $zip).Hash
        if ($got -ne $want) { throw 'snag: checksum mismatch, the download is damaged. Nothing was installed.' }

        Expand-Archive -Path $zip -DestinationPath $tmp
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $exe = Join-Path $dir 'snag.exe'
        try {
            Copy-Item -Force (Join-Path $tmp "$name\snag.exe") $exe
        } catch {
            throw "snag: couldn't replace $exe. Close any running snag and try again."
        }
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }

    Write-Host "snag: installed $(& $exe --version) to $exe"
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $parts = @($userPath -split ';' | Where-Object { $_ })
    if ($env:SNAG_NO_PATH) {
        Write-Host "snag: PATH left unchanged. Run it as $exe"
    } elseif ($parts -contains $dir) {
        Write-Host 'snag: run: snag'
    } else {
        [Environment]::SetEnvironmentVariable('Path', (($parts + $dir) -join ';'), 'User')
        $env:Path = "$env:Path;$dir"
        Write-Host "snag: added $dir to your PATH. Run: snag (new terminals pick it up too)"
    }
}
