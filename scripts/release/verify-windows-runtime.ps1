#requires -Version 7.0
param([Parameter(Mandatory)][string[]]$Executable)
$ErrorActionPreference = 'Stop'

# The build machine already has the VC runtime. A launch test there would
# mask missing DLLs on clean installations, so inspect the PE imports.
foreach ($path in $Executable) {
    $stream = [IO.File]::OpenRead((Resolve-Path -LiteralPath $path).Path)
    try {
        $pe = [System.Reflection.PortableExecutable.PEReader]::new($stream)
        try {
            $imports = $pe.PEHeaders.PEHeader.ImportTableDirectory
            if (!$imports.RelativeVirtualAddress) { throw "Missing PE import table in $path" }
            $table = $pe.GetSectionData($imports.RelativeVirtualAddress).GetReader(0, $imports.Size)
            # IMAGE_IMPORT_DESCRIPTOR has five DWORDs. The fourth is the DLL name RVA.
            $dependencies = while ($table.RemainingBytes -ge 20) {
                $table.Offset += 12
                $nameRva = $table.ReadInt32()
                if (!$nameRva) { break }
                $table.Offset += 4
                $name = $pe.GetSectionData($nameRva).GetReader()
                $name.ReadUTF8([Math]::Min(256, $name.Length)).Split([char]0)[0]
            }
            if (!$dependencies) { throw "No PE imports found in $path" }
            $runtime = $dependencies -match '^(vcruntime|msvcp|concrt)14.*\.dll$'
            if ($runtime) { throw "$path requires the Visual C++ Redistributable: $($runtime -join ', ')" }
            Write-Host "No external VC runtime imports in $path"
        } finally { $pe.Dispose() }
    } finally { $stream.Dispose() }
}
