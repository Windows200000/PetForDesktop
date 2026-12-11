# Starts samply's symbol server for a profile, prints the per-function table, stops the server.
param([string]$Profile, [string]$Proc = 'petfordesktop', [int]$Top = 40, [string]$SymDir = '')
$Profile = (Resolve-Path $Profile).Path
$log = Join-Path $env:TEMP "samplyload.log"
Remove-Item -ErrorAction SilentlyContinue $log
$a = @('load', '--no-open', '-P', '3399'); if ($SymDir) { $a += @('--symbol-dir', $SymDir) }; $a += $Profile; $p = Start-Process samply -ArgumentList $a -RedirectStandardError $log -RedirectStandardOutput "$log.out" -PassThru -WindowStyle Hidden
$url = $null
for ($k = 0; $k -lt 120 -and -not $url; $k++) {
    Start-Sleep 2
    $t = (Get-Content -Raw -ErrorAction SilentlyContinue $log) + (Get-Content -Raw -ErrorAction SilentlyContinue "$log.out")
    if ($t -match 'symbolServer=([^\s&]+)') { $url = [Uri]::UnescapeDataString($Matches[1]) }
}
if (-not $url) { 'samply load did not start'; Get-Content $log; Stop-Process -Id $p.Id -Force; exit 1 }
python -I (Join-Path $PSScriptRoot "proftable.py") $Profile $Proc $url $Top
Stop-Process -Id $p.Id -Force
