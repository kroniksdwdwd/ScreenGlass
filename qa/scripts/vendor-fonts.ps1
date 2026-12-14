# Vendor the pixel fonts locally (offline-safe) and build fonts.css.
$ErrorActionPreference = "Stop"
$dir = Join-Path $PSScriptRoot "..\..\src\assets\fonts"
$dir = [System.IO.Path]::GetFullPath($dir)
$cssPath = Join-Path $dir "google.css"
$css = Get-Content $cssPath -Raw

$blocks = [regex]::Matches($css, "@font-face\s*\{([^}]*)\}")
$entries = @()
foreach ($block in $blocks) {
    $body = $block.Groups[1].Value
    $family = ([regex]::Match($body, "font-family:\s*'([^']+)'")).Groups[1].Value
    $weight = ([regex]::Match($body, "font-weight:\s*(\d+)")).Groups[1].Value
    $url = ([regex]::Match($body, "url\((https:[^)]+)\)")).Groups[1].Value
    $range = ([regex]::Match($body, "unicode-range:\s*([^;]+);")).Groups[1].Value.Trim()
    if (-not $family -or -not $url) { continue }

    if ($range -match "U\+0400-045F") { $subset = "cyrillic" }
    elseif ($range -match "U\+0100-02BA") { $subset = "latin-ext" }
    elseif ($range -match "U\+0000-00FF") { $subset = "latin" }
    else { continue }

    $slug = ($family.ToLower() -replace "\s+", "-")
    $file = "$slug-$subset.woff2"
    $target = Join-Path $dir $file
    if (-not (Test-Path $target)) {
        Invoke-WebRequest -Uri $url -OutFile $target -UseBasicParsing
        Write-Output "downloaded $file"
    }
    $entries += [pscustomobject]@{ Family = $family; Weight = $weight; File = $file; Range = $range; Subset = $subset }
}

$lines = @("/* Pixel UI fonts, vendored for offline use.", "   Pixelify Sans (SIL OFL 1.1) - Cyrillic + Latin.", "   Silkscreen (SIL OFL 1.1) - Latin display. */")
$seen = @{}
foreach ($entry in $entries) {
    if ($seen.ContainsKey($entry.File)) { continue }
    $seen[$entry.File] = $true
    $lines += "@font-face {"
    $lines += "  font-family: '$($entry.Family)';"
    $lines += "  font-style: normal;"
    $lines += "  font-weight: 100 900;"
    $lines += "  font-display: swap;"
    $lines += "  src: url('$($entry.File)') format('woff2');"
    $lines += "  unicode-range: $($entry.Range);"
    $lines += "}"
}
Set-Content -Path (Join-Path $dir "fonts.css") -Value ($lines -join "`n") -Encoding UTF8
Remove-Item $cssPath
Write-Output "fonts.css written"
Get-ChildItem $dir | Select-Object Name, Length
