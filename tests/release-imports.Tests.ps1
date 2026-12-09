# Verify that the Windows release executable statically links the C runtime and
# does not depend on Visual C++ redistributable DLLs missing on fresh Windows.
[CmdletBinding()]
param([string]$Executable)

$ErrorActionPreference = 'Stop'
if (-not $Executable) {
    $Executable = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release\vstretch.exe'
}

function Assert([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

$Executable = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Executable)
Assert (Test-Path -LiteralPath $Executable -PathType Leaf) "Release executable not found: $Executable"

$bytes = [IO.File]::ReadAllBytes($Executable)
Assert ($bytes.Length -ge 0x40) 'Executable is too small to contain a DOS header.'
Assert ($bytes[0] -eq 0x4D -and $bytes[1] -eq 0x5A) 'Missing MZ header.'

$pe = [BitConverter]::ToInt32($bytes, 0x3C)
Assert ($pe -ge 0 -and ($pe + 24) -le $bytes.Length) 'Invalid PE header offset.'
Assert (
    $bytes[$pe] -eq 0x50 -and $bytes[$pe + 1] -eq 0x45 -and
    $bytes[$pe + 2] -eq 0x00 -and $bytes[$pe + 3] -eq 0x00
) 'Missing PE signature.'

$numSections = [BitConverter]::ToUInt16($bytes, $pe + 6)
$optSize = [BitConverter]::ToUInt16($bytes, $pe + 20)
$opt = $pe + 24
Assert (($opt + $optSize) -le $bytes.Length) 'PE optional header exceeds file bounds.'

$magic = [BitConverter]::ToUInt16($bytes, $opt)
Assert ($magic -eq 0x20B) ("Expected 64-bit PE32+ executable, got magic 0x{0:X}." -f $magic)

$numDataDirs = [BitConverter]::ToUInt32($bytes, $opt + 108)
$dataDirs = $opt + 112
Assert ($numDataDirs -ge 2 -and ($dataDirs + 16) -le ($opt + $optSize)) 'PE import data directory missing.'

$secBase = $opt + $optSize
Assert (($secBase + ($numSections * 40)) -le $bytes.Length) 'PE section table exceeds file bounds.'
$sections = for ($i = 0; $i -lt $numSections; $i++) {
    $s = $secBase + ($i * 40)
    [pscustomobject]@{
        VirtualSize = [uint64][BitConverter]::ToUInt32($bytes, $s + 8)
        VirtualAddress = [uint64][BitConverter]::ToUInt32($bytes, $s + 12)
        SizeOfRawData = [uint64][BitConverter]::ToUInt32($bytes, $s + 16)
        PointerToRawData = [uint64][BitConverter]::ToUInt32($bytes, $s + 20)
    }
}

function Resolve-Rva([uint32]$Rva) {
    $addr = [uint64]$Rva
    foreach ($sec in $sections) {
        if ($addr -ge $sec.VirtualAddress) {
            $delta = $addr - $sec.VirtualAddress
            if ($delta -lt $sec.SizeOfRawData) {
                $offset = $sec.PointerToRawData + $delta
                Assert ($offset -lt [uint64]$bytes.Length) ("Resolved RVA 0x{0:X} exceeds file bounds." -f $Rva)
                return [int]$offset
            }
        }
    }
    throw ("Could not resolve PE RVA 0x{0:X}." -f $Rva)
}

function Read-AsciiZ([int]$Offset) {
    $end = $Offset
    while ($end -lt $bytes.Length -and $bytes[$end] -ne 0) { $end++ }
    Assert ($end -lt $bytes.Length) 'Unterminated DLL name string in PE import table.'
    [Text.Encoding]::ASCII.GetString($bytes, $Offset, $end - $Offset)
}

$imports = New-Object 'System.Collections.Generic.List[string]'

$importRva = [BitConverter]::ToUInt32($bytes, $dataDirs + 8)
if ($importRva -ne 0) {
    $off = Resolve-Rva $importRva
    while (($off + 20) -le $bytes.Length) {
        $allZero = $true
        for ($f = 0; $f -lt 20; $f += 4) {
            if ([BitConverter]::ToUInt32($bytes, $off + $f) -ne 0) {
                $allZero = $false
                break
            }
        }
        if ($allZero) { break }
        $nameRva = [BitConverter]::ToUInt32($bytes, $off + 12)
        if ($nameRva -ne 0) {
            $imports.Add((Read-AsciiZ (Resolve-Rva $nameRva)))
        }
        $off += 20
    }
}

if ($numDataDirs -gt 13 -and ($dataDirs + 112) -le ($opt + $optSize)) {
    $delayRva = [BitConverter]::ToUInt32($bytes, $dataDirs + 104)
    if ($delayRva -ne 0) {
        $off = Resolve-Rva $delayRva
        while (($off + 32) -le $bytes.Length) {
            $allZero = $true
            for ($f = 0; $f -lt 32; $f += 4) {
                if ([BitConverter]::ToUInt32($bytes, $off + $f) -ne 0) {
                    $allZero = $false
                    break
                }
            }
            if ($allZero) { break }
            $attrs = [BitConverter]::ToUInt32($bytes, $off)
            Assert (($attrs -band 1) -ne 0) 'Unsupported non-RVA delay-load import descriptor.'
            $nameRva = [BitConverter]::ToUInt32($bytes, $off + 4)
            if ($nameRva -ne 0) {
                $imports.Add((Read-AsciiZ (Resolve-Rva $nameRva)))
            }
            $off += 32
        }
    }
}

$unique = @($imports | Sort-Object -Unique)
Assert ($unique.Count -gt 0) 'No PE DLL imports were found.'
Assert (@($unique | Where-Object { $_ -ieq 'kernel32.dll' }).Count -gt 0) 'Expected kernel32.dll in PE imports.'

$forbiddenPattern = '^(vcruntime|msvcp|msvcr|vccorlib|concrt|ucrtbase|api-ms-win-crt-)'
$forbidden = @($unique | Where-Object { $_ -imatch $forbiddenPattern })
Assert ($forbidden.Count -eq 0) (
    "Executable dynamically imports Visual C++ / UCRT runtime DLL(s): $($forbidden -join ', '). " +
    'Ensure +crt-static is active in .cargo/config.toml.'
)

Write-Host "PASS: release binary has no VC++/UCRT DLL imports ($($unique.Count) system DLLs: $($unique -join ', '))."
