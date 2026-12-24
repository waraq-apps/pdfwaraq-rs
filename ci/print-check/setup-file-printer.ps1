# Waraq release print check, part 1 of 2 (shared by every Waraq program; the app-specific part is
# the program's own test, which prints and writes a manifest; part 2 is check-pdf.py).
#
# Adds a Windows printer whose port is a file, on a CI runner, so a program can print through
# the real spooler and the result can be read back. Uses the in-box "Microsoft Print To PDF"
# driver; if the runner lacks it, the script enables the Windows feature that brings it, and
# fails with a clear message if that is impossible (there is no silent fallback).
#
# Sets for later steps (GITHUB_ENV): WARAQ_CI_PRINTER (printer name), WARAQ_CI_PRINT_FILE (the
# file each job is written to; one job at a time), WARAQ_CI_PRINT_DRIVER (driver used).
#
# Usage (pwsh): ./ci/print-check/setup-file-printer.ps1 [-Out <file.pdf>] [-Name <printer>]
param(
  [string]$Out = (Join-Path $env:RUNNER_TEMP 'waraq-print-out.pdf'),
  [string]$Name = 'Waraq CI File Printer'
)
$ErrorActionPreference = 'Stop'
$driver = 'Microsoft Print To PDF'

Start-Service Spooler
if (-not (Get-PrinterDriver -Name $driver -ErrorAction SilentlyContinue)) {
  Write-Host "print-check: '$driver' is not installed; enabling Printing-PrintToPDFServices-Features"
  Enable-WindowsOptionalFeature -Online -FeatureName Printing-PrintToPDFServices-Features -All -NoRestart | Out-Null
  if (-not (Get-PrinterDriver -Name $driver -ErrorAction SilentlyContinue)) {
    throw "print-check: the '$driver' driver is missing on this runner and could not be enabled"
  }
}
if (Get-Printer -Name $Name -ErrorAction SilentlyContinue) { Remove-Printer -Name $Name }
if (-not (Get-PrinterPort -Name $Out -ErrorAction SilentlyContinue)) { Add-PrinterPort -Name $Out }
Add-Printer -Name $Name -DriverName $driver -PortName $Out
Get-Printer -Name $Name | Format-List Name, DriverName, PortName, PrinterStatus

if ($env:GITHUB_ENV) {
  "WARAQ_CI_PRINTER=$Name" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
  "WARAQ_CI_PRINT_FILE=$Out" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
  "WARAQ_CI_PRINT_DRIVER=$driver" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
}
$env:WARAQ_CI_PRINTER = $Name
$env:WARAQ_CI_PRINT_FILE = $Out
$env:WARAQ_CI_PRINT_DRIVER = $driver
Write-Host "print-check: printer '$Name' -> $Out via '$driver'"
