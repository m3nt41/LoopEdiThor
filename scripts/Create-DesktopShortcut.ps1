$ErrorActionPreference = 'Stop'

$project = Split-Path -Parent $PSScriptRoot
$executable = Join-Path $project 'target\release\loopedithor.exe'
$icon = Join-Path $project 'assets\loopedithor.ico'
$desktop = [Environment]::GetFolderPath('DesktopDirectory')

if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
    throw 'Compila LoopEdiThor con cargo build --release --locked primero.'
}
if (-not (Test-Path -LiteralPath $icon -PathType Leaf)) {
    throw 'Falta el icono assets\loopedithor.ico.'
}
if (-not $desktop -or -not (Test-Path -LiteralPath $desktop -PathType Container)) {
    throw 'No se encontro la carpeta de Escritorio de Windows.'
}

$linkPath = Join-Path $desktop 'LoopEdiThor.lnk'
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($linkPath)
if ((Test-Path -LiteralPath $linkPath) -and $link.TargetPath -ne $executable) {
    throw 'Ya existe un acceso directo LoopEdiThor que apunta a otra ubicacion.'
}

$link.TargetPath = $executable
$link.WorkingDirectory = $project
$link.IconLocation = "$icon,0"
$link.Description = 'LoopEdiThor by m3nt41'
$link.Save()

Write-Output $linkPath
