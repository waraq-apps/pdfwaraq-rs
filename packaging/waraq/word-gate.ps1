# Waraq word gate: fails when the retired brand word appears in any file of a package.
# Bytes and UTF-16 (Windows version resources) are both searched, case ignored.
#
# Skipped, and nothing else:
#   - the package's licenses\ folder (licence texts the licences require unchanged);
#   - the word when "air" stands directly before it: a word of Brotli's built-in dictionary
#     (RFC 7932). Approved by the Waraq coordinator, 8 Dec 2026.
#
# Usage: pwsh word-gate.ps1 -Package <folder>
param([Parameter(Mandatory)][string] $Package)

$ErrorActionPreference = 'Stop'
if (-not (Test-Path -LiteralPath $Package -PathType Container)) { throw "no package folder $Package" }
$latin1 = [Text.Encoding]::GetEncoding(28591)
$pattern = '(?i)(?<!a\x00?i\x00?r\x00?)c\x00?r\x00?a\x00?f\x00?t'
$total = 0
$files = 0
$seen = @{}
# Everything in the package except the folder "licenses" at its top.
$checked = Get-ChildItem -LiteralPath $Package -Force |
  Where-Object { -not ($_.PSIsContainer -and $_.Name -eq 'licenses') } |
  ForEach-Object { if ($_.PSIsContainer) { Get-ChildItem -LiteralPath $_.FullName -Recurse -File -Force } else { $_ } }
foreach ($file in $checked) {
  $files++
  $text = $latin1.GetString([IO.File]::ReadAllBytes($file.FullName))
  $found = [regex]::Matches($text, $pattern)
  $inName = [regex]::Matches($file.Name, $pattern).Count
  Write-Output "$($file.Name): $($found.Count + $inName)"
  $total += $found.Count + $inName
  foreach ($m in $found) {
    $from = [Math]::Max(0, $m.Index - 50)
    $around = $text.Substring($from, [Math]::Min(110, $text.Length - $from)) -replace '[^\x20-\x7e]+', '.'
    $seen["$($file.Name) | $around"] = 1
  }
}
$seen.Keys | Sort-Object | Select-Object -First 400
if ($files -eq 0) { throw 'nothing was checked' }
if ($total -gt 0) { throw "$total occurrences in the package" }
Write-Output "word gate passed: $files files"
