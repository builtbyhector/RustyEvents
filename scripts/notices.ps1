# Reúne en un archivo las licencias de los paquetes que se enlazan en el ejecutable.
[CmdletBinding()]
param([Parameter(Mandatory)] [string] $Output)

$ErrorActionPreference = 'Stop'
$platform = 'x86_64-pc-windows-msvc'
# Paquetes que se publican sin su licencia. Los textos proceden de sus repositorios.
$missing = [ordered]@{
    '^(ecolor|eframe|egui.*|emath|epaint.*)$' = 'egui-*.txt'
    '^accesskit'                             = 'accesskit-*.txt'
    '^clipboard-win$'                        = 'clipboard-win-*.txt'
    '^profiling$'                            = 'profiling-*.txt'
}

[Console]::OutputEncoding = [Text.Encoding]::UTF8
$metadata = cargo metadata --format-version 1 --locked --filter-platform $platform | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'cargo metadata falló.' }
$linked = cargo tree --locked --edges 'normal,no-proc-macro' --target $platform --prefix none --format '{p}'
if ($LASTEXITCODE) { throw 'cargo tree falló.' }
$linked = $linked | ForEach-Object { ($_ -split ' ')[0..1] -join ' ' } | Sort-Object -Unique

$list = [Collections.Generic.List[string]]::new()
$texts = [ordered]@{}
foreach ($package in $metadata.packages | Sort-Object name, version) {
    $id = "$($package.name) v$($package.version)"
    if ($package.source -eq $null -or $linked -notcontains $id) { continue }
    $folder = Split-Path $package.manifest_path
    $files = @(Get-ChildItem $folder -File | Where-Object Name -match '^(licen[sc]e|copying|copyright|notice|unlicense)')
    foreach ($pattern in $missing.Keys) {
        if ($package.name -match $pattern) { $files += Get-ChildItem "$PSScriptRoot\licenses" -Filter $missing[$pattern] }
    }
    # Las fuentes incluidas en el ejecutable tienen licencias propias.
    if (Test-Path "$folder\fonts") { $files += Get-ChildItem "$folder\fonts" -Filter *.txt }
    if (!$files) { throw "$id no incluye su licencia. Añádela a scripts\licenses." }
    $list.Add("$id, $($package.license), $($package.repository)")
    foreach ($file in $files) {
        $text = [IO.File]::ReadAllText($file.FullName).Replace("`r`n", "`n").Trim()
        if (!$texts.Contains($text)) { $texts[$text] = [Collections.Generic.List[string]]::new() }
        $texts[$text].Add("$id ($($file.Name))")
    }
}

$line = '=' * 80
$parts = @("RustyEvents includes the following third-party software.`n`n$($list -join "`n")`n`nSQLite is included through libsqlite3-sys and is in the public domain.`nThe notices of the Rust standard library are in RUST-LIBRARY-NOTICES.html.")
$parts += $texts.Keys | ForEach-Object { "$line`n$($texts[$_] -join "`n")`n$line`n`n$_" }
[IO.File]::WriteAllText($Output, ($parts -join "`n`n") + "`n")
"$($list.Count) paquetes y $($texts.Count) textos de licencia"
