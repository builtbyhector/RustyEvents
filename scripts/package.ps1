# Compila y empaqueta la versión de Cargo.toml en dist, sin rutas del equipo de compilación.
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root

$metadata = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'No se pudo leer Cargo.toml.' }
$sysroot = rustc --print sysroot
if ($LASTEXITCODE) { throw 'No se encontró rustc.' }
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
# Si coinciden varias rutas, rustc aplica la última.
$private = [ordered]@{
    $env:USERPROFILE = 'home'
    $cargoHome       = 'cargo'
    $sysroot         = 'rust'
    $root            = 'rustyevents'
}

# RUSTFLAGS anularía crt-static. Un archivo de configuración adicional se suma a .cargo/config.toml.
$target = "$root\target\package"
[void](New-Item -ItemType Directory -Force $target)
$flags = @($private.Keys | ForEach-Object { "'--remap-path-prefix=$_=$($private[$_])'" })
$flags += "'-Clink-arg=/PDBALTPATH:rustyevents.pdb'"
$config = "[target.x86_64-pc-windows-msvc]`nrustflags = [$($flags -join ', ')]`n"
[IO.File]::WriteAllText("$target\remap.toml", $config)

cargo build --release --locked --bin rustyevents --target-dir $target --config "$target\remap.toml"
if ($LASTEXITCODE) { throw 'La compilación falló.' }
$executable = "$target\release\rustyevents.exe"

# Latin-1 conserva cada byte. Sin los ceros, también se encuentra el texto en UTF-16.
$content = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($executable))
$content = $content.Replace("`0", '').Replace('/', '\').Replace('\\', '\')
$leaks = @(@($private.Keys) + ':\Users\' | Where-Object {
    $content.IndexOf($_, [StringComparison]::OrdinalIgnoreCase) -ge 0
})
if ($leaks) { throw "El ejecutable contiene rutas privadas: $($leaks -join ', ')" }

$name = "RustyEvents-$($metadata.packages[0].version)-windows-x64"
$folder = "$root\dist\$name"
$files = @('README.md', 'README.es.md', 'CHANGELOG.md', 'LICENSE') +
    @(Get-ChildItem docs\*.md, docs\*.csv, docs\images\* | ForEach-Object { $_.FullName.Substring($root.Length + 1) })
[void](New-Item -ItemType Directory -Force "$folder\docs\images")
foreach ($file in $files) { Copy-Item $file "$folder\$file" }
Copy-Item $executable $folder
& "$PSScriptRoot\notices.ps1" -Output "$folder\THIRD-PARTY-NOTICES.txt"
Copy-Item "$sysroot\share\doc\rust\COPYRIGHT-library.html" "$folder\RUST-LIBRARY-NOTICES.html"
$count = @(Get-ChildItem $folder -Recurse -File -Force).Count
if ($count -ne $files.Count + 3) { throw "$folder contiene archivos ajenos al paquete. Revísalos antes de continuar." }

$zip = "$name.zip"
# El tar de Windows escribe ZIP con barras normales, a diferencia de Compress-Archive en 5.1.
& "$env:SystemRoot\System32\tar.exe" -a -c -f "dist\$zip" -C dist $name
if ($LASTEXITCODE) { throw 'No se pudo crear el ZIP.' }
$hash = (Get-FileHash "dist\$zip" -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$root\dist\$zip.sha256", "$hash *$zip`n")
"$hash *$zip"
