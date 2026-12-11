param(
    [string]$CertificatePath = "",
    [string]$CertificatePassword = ""
)

$ErrorActionPreference = "Stop"
$Root = Resolve-Path "$PSScriptRoot\..\.."
$Layout = Join-Path $PSScriptRoot "layout"
$Package = Join-Path $PSScriptRoot "OpenToDo.msix"

function Find-WindowsSdkTool([string]$Name) {
    $Command = Get-Command $Name -ErrorAction SilentlyContinue
    if ($Command) { return $Command.Source }

    $SdkBin = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
    $Tool = Get-ChildItem $SdkBin -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        ForEach-Object { Join-Path $_.FullName "x64\$Name" } |
        Where-Object { Test-Path $_ } |
        Select-Object -First 1
    if (-not $Tool) { throw "Strumento Windows SDK non trovato: $Name" }
    return $Tool
}

Push-Location $Root
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "Compilazione non riuscita" }

    if (Test-Path $Layout) { Remove-Item -Recurse -Force $Layout }
    New-Item -ItemType Directory -Path $Layout | Out-Null
    Copy-Item "$PSScriptRoot\AppxManifest.xml" "$Layout\AppxManifest.xml"
    Copy-Item -Recurse "$PSScriptRoot\Assets" "$Layout\Assets"
    Copy-Item "$Root\target\release\open-to-do.exe" "$Layout\open-to-do.exe"

    $MakeAppx = Find-WindowsSdkTool "makeappx.exe"
    & $MakeAppx pack /d $Layout /p $Package /o
    if ($LASTEXITCODE -ne 0) { throw "Creazione MSIX non riuscita" }

    if ($CertificatePath) {
        $SignTool = Find-WindowsSdkTool "signtool.exe"
        & $SignTool sign /fd SHA256 /f $CertificatePath /p $CertificatePassword $Package
        if ($LASTEXITCODE -ne 0) { throw "Firma MSIX non riuscita" }
    } else {
        Write-Warning "Pacchetto creato senza firma. Per installarlo, firmalo con un certificato attendibile sul PC di destinazione."
    }

    Write-Host "Pacchetto creato: $Package"
} finally {
    Pop-Location
}
