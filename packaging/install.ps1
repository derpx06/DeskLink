# Install or update DeskLink on Windows 10 or 11 with one line in PowerShell:
#   irm https://desklink.derpx06.com/install.ps1 | iex
# Downloads the setup for this computer from the newest GitHub release, checks it against the release's SHA256SUMS and
# runs it. $env:DESKLINK_BASE points at another place with the same files. Linux has install.sh.

function Install-DeskLink {
    $ErrorActionPreference = 'Stop'
    # Windows 10's own PowerShell would still try the old, refused ones.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072
    function Fail($why) { throw "DeskLink: $why" }

    if ($PSVersionTable.PSVersion.Major -ge 6 -and -not $IsWindows) { Fail 'this is for Windows. On Linux: curl -fsSL https://desklink.derpx06.com/install.sh | sh' }
    if ([Environment]::OSVersion.Version.Build -lt 17763) { Fail 'it needs Windows 10, version 1809 (October 2018) or newer. Windows Update has it' }
    # What the computer is, not what this PowerShell was made for.
    $arch = switch ((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment').PROCESSOR_ARCHITECTURE) {
        'AMD64' { 'x64' }
        'ARM64' { 'arm64' }
        default { Fail 'it needs a 64-bit Windows' }
    }
    $file = "DeskLink-setup-$arch.exe"

    $base = $env:DESKLINK_BASE
    if (-not $base) {
        # The feed, not the API: that allows 60 lookups an hour per address, which a school or a mobile network shares.
        try { $feed = (Invoke-WebRequest -UseBasicParsing 'https://github.com/derpx06/DeskLink/releases.atom').Content }
        catch { Fail 'could not reach GitHub. Check the internet connection and try again' }
        if ($feed -notmatch '/releases/tag/(v[0-9][^"<]*)') { Fail 'no release is published yet' }
        $base = "https://github.com/derpx06/DeskLink/releases/download/$($Matches[1])"
    }

    $folder = Join-Path ([IO.Path]::GetTempPath()) "desklink-$([Guid]::NewGuid())"
    New-Item -ItemType Directory $folder | Out-Null
    try {
        curl.exe -fsSL --retry 3 -o "$folder\SHA256SUMS" "$base/SHA256SUMS"
        if ($LASTEXITCODE) { Fail 'could not download the checksums' }
        $line = Get-Content "$folder\SHA256SUMS" | Where-Object { $_ -match "^([0-9a-f]{64}) [ *]$([regex]::Escape($file))$" }
        if (-not $line) { Fail "this release has nothing for Windows on $arch yet" }
        $sum = "$line".Substring(0, 64)
        Write-Host "Downloading $file"
        curl.exe -fL --retry 3 --progress-bar -o "$folder\$file" "$base/$file"
        if ($LASTEXITCODE) { Fail "could not download $base/$file" }
        if ((Get-FileHash "$folder\$file" -Algorithm SHA256).Hash -ne $sum) { Fail 'checksum mismatch, nothing installed' }
        Write-Host 'Installing. Windows may ask once to let your devices through its firewall.'
        $setup = Start-Process "$folder\$file" '/SILENT /SUPPRESSMSGBOXES /NORESTART /OPEN' -PassThru
        # Not -Wait: that waits for DeskLink too, which the setup opens. Without the handle there is no exit code.
        $null = $setup.Handle
        $setup.WaitForExit()
        if ($setup.ExitCode) { Fail "the setup ended with code $($setup.ExitCode). Download it from https://desklink.derpx06.com/download/ and open it: it says what is wrong" }
        Write-Host 'DeskLink is installed and open. Next time it is in the Start menu.'
    }
    finally { Remove-Item -Recurse -Force $folder -ErrorAction SilentlyContinue }
}

# Not `exit`: under `| iex` that would close the person's window. Last lines, so a half-downloaded script runs nothing.
try { Install-DeskLink } catch { Write-Host $_.Exception.Message -ForegroundColor Red }
