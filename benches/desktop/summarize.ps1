[CmdletBinding()]
param([Parameter(Mandatory)] [string] $InputCsv)

$ErrorActionPreference = 'Stop'
$culture = [Globalization.CultureInfo]::InvariantCulture
Import-Csv -LiteralPath $InputCsv | Group-Object App, Operation, Unit | ForEach-Object {
    $values = @($_.Group | ForEach-Object {
        # Older samples may use the session's decimal separator. Grouping is never written.
        [double]::Parse($_.Value.Replace(',', '.'), [Globalization.NumberStyles]::Float, $culture)
    } | Sort-Object)
    $count = $values.Count
    $median = ($values[[int][Math]::Floor(($count - 1) / 2)] + $values[[int][Math]::Floor($count / 2)]) / 2
    $p90 = $values[[int][Math]::Ceiling(0.9 * $count) - 1]
    [pscustomobject]@{
        App = $_.Group[0].App
        Operation = $_.Group[0].Operation
        Unit = $_.Group[0].Unit
        N = $count
        Median = [Math]::Round($median, 3)
        P90 = [Math]::Round($p90, 3)
    }
}
