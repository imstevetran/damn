# Installs Damn (https://damnlang.org) on Windows, in PowerShell:
#
#   irm https://damnlang.org/install.ps1 | iex
#
# It downloads the latest release's binaries from GitHub, checks them
# against the release's checksums, puts `damn.exe` and the package manager
# `dpm.exe` (with their old names, `elysium` and `epm`) in
# %USERPROFILE%\.damn\bin (or $env:DAMN_INSTALL\bin), and adds that to
# your PATH. $env:DAMN_VERSION = "0.8.1" picks a release.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$repo = 'imstevetran/damn'
$root = if ($env:DAMN_INSTALL) { $env:DAMN_INSTALL } else { Join-Path $HOME '.damn' }
$dir = Join-Path $root 'bin'
# x64 builds; Windows on ARM runs them too.
$target = 'x86_64-pc-windows-msvc'

function Fail($message) { throw "damn: $message" }

# The release: the one asked for, or the latest (github.com's redirect to it).
if ($env:DAMN_VERSION) {
    $version = $env:DAMN_VERSION.TrimStart('v')
} else {
    try {
        $latest = Invoke-WebRequest -UseBasicParsing -Method Head "https://github.com/$repo/releases/latest"
        $url = $latest.BaseResponse.ResponseUri.AbsoluteUri
        if (-not $url) { $url = $latest.BaseResponse.RequestMessage.RequestUri.AbsoluteUri }
    } catch { Fail "couldn't reach GitHub to find the latest release" }
    $version = ($url -split '/v')[-1]
}
if ($version -notmatch '^[0-9]') { Fail "couldn't work out the release's version" }
$base = "https://github.com/$repo/releases/download/v$version"

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("damn-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    # The checksums: the release's checksums.txt, or (for a release before
    # it had one) the sha256 digests GitHub's API keeps for its files.
    $sums = @{}
    try {
        $text = (Invoke-WebRequest -UseBasicParsing "$base/checksums.txt").Content
        if ($text -is [byte[]]) { $text = [Text.Encoding]::UTF8.GetString($text) }
        foreach ($line in $text -split "`n") {
            $parts = $line.Trim() -split '\s+'
            if ($parts.Count -eq 2) { $sums[$parts[1]] = $parts[0] }
        }
    } catch {
        $headers = @{}
        if ($env:GITHUB_TOKEN) { $headers['Authorization'] = "Bearer $env:GITHUB_TOKEN" }
        try {
            $release = Invoke-RestMethod -Headers $headers "https://api.github.com/repos/$repo/releases/tags/v$version"
        } catch { Fail "couldn't get release v$version's checksums from GitHub (its API may be busy: wait a bit, or set GITHUB_TOKEN)" }
        foreach ($a in $release.assets) {
            if ($a.digest) { $sums[$a.name] = ($a.digest -replace '^sha256:', '') }
        }
    }

    # Downloads one tool (its new name first, then its old one) as $out.
    function Fetch($names, $out) {
        foreach ($tool in $names) {
            $name = "$tool-$version-$target.gz"
            if (-not $sums.ContainsKey($name)) { continue }
            $gz = Join-Path $tmp $name
            Invoke-WebRequest -UseBasicParsing "$base/$name" -OutFile $gz
            $got = (Get-FileHash -Algorithm SHA256 $gz).Hash.ToLower()
            if ($got -ne $sums[$name].ToLower()) { Fail "$name doesn't match the release's checksum, so it wasn't installed" }
            $in = [IO.File]::OpenRead($gz)
            try {
                $unzip = New-Object IO.Compression.GZipStream($in, [IO.Compression.CompressionMode]::Decompress)
                $file = [IO.File]::Create((Join-Path $tmp $out))
                try { $unzip.CopyTo($file) } finally { $file.Dispose(); $unzip.Dispose() }
            } finally { $in.Dispose() }
            return
        }
        Fail "release v$version has no $($names[0]) binary for Windows"
    }

    Write-Host "Installing Damn $version for Windows..."
    Fetch @('damn', 'elysium') 'damn.exe'
    Fetch @('dpm', 'epm') 'dpm.exe'

    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item (Join-Path $tmp 'damn.exe') (Join-Path $dir 'damn.exe') -Force
    Copy-Item (Join-Path $tmp 'dpm.exe') (Join-Path $dir 'dpm.exe') -Force
    # The old names, as copies (Windows links need more rights).
    Copy-Item (Join-Path $dir 'damn.exe') (Join-Path $dir 'elysium.exe') -Force
    Copy-Item (Join-Path $dir 'dpm.exe') (Join-Path $dir 'epm.exe') -Force
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

$installed = & (Join-Path $dir 'damn.exe') --version
Write-Host "Installed $installed in $dir"

$path = [Environment]::GetEnvironmentVariable('Path', 'User')
if (-not (($path -split ';') -contains $dir)) {
    $new = if ($path) { "$dir;$path" } else { $dir }
    [Environment]::SetEnvironmentVariable('Path', $new, 'User')
    $env:Path = "$dir;$env:Path"
    Write-Host "Added $dir to your PATH. Open a new terminal for other windows to see it."
}
Write-Host ""
Write-Host "Start a project: damn new app my-app"
