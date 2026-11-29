<#
  Prueba de punta a punta del instalador integrado, pensada para la máquina desechable
  del CI (instala de verdad en el usuario actual). No correrla en un PC propio.

  1. Instala desde una carpeta "Descargas" (con restos de la versión Python).
  2. Abre MousePC y le habla por UDP (descubrimiento y PIN).
  3. Actualiza con MousePC abierto (tiene que cerrarlo solo).
  4. Desinstala y comprueba que no queda nada (salvo la configuración).
#>
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'

function Check($ok, $what) {
    if (-not $ok) { throw "FALLÓ: $what" }
    Write-Host "ok  $what"
}

$dl = Join-Path $env:TEMP 'Descargas'
New-Item -ItemType Directory -Force $dl | Out-Null
$setup = Join-Path $dl 'MousePC-Windows.exe'
Copy-Item $Exe $setup -Force

$dir = Join-Path $env:LOCALAPPDATA 'Programs\MousePC'
$inst = Join-Path $dir 'MousePC.exe'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\MousePC'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$lnks = @(
    (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\MousePC.lnk'),
    (Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'MousePC.lnk')
)

# Restos de la versión Python en la misma carpeta: el instalador los quita.
New-Item -ItemType Directory -Force (Join-Path $dir 'app'), (Join-Path $dir 'runtime') | Out-Null
Set-Content (Join-Path $dir 'app\mousepc_server.py') '# viejo'

# ---- 1. Instalar ----
$p = Start-Process $setup -ArgumentList '--install', '--autostart' -Wait -PassThru
Check ($p.ExitCode -eq 0) 'instalar termina bien'
Check (Test-Path $inst) 'MousePC.exe copiado'
Check (-not (Test-Path (Join-Path $dir 'app'))) 'restos de Python borrados'
$reg = Get-ItemProperty $key
Check ($reg.UninstallString -eq "`"$inst`" --uninstall") 'registrado en Aplicaciones'
Write-Host "    versión: $($reg.DisplayVersion)"
Check ((Get-ItemProperty $run).MousePC -eq "`"$inst`"") 'inicio con Windows'
foreach ($l in $lnks) { Check (Test-Path $l) "acceso directo $(Split-Path $l -Leaf) en $(Split-Path (Split-Path $l) -Leaf)" }
$target = (New-Object -ComObject WScript.Shell).CreateShortcut($lnks[0]).TargetPath
Check ($target -eq $inst) 'el acceso apunta al instalado'

# ---- 2. Abrir y hablarle ----
$proc = Start-Process $inst -PassThru
Start-Sleep 3
Check (-not $proc.HasExited) 'MousePC instalado sigue abierto'
$cfg = Get-Content (Join-Path $env:APPDATA 'MousePC\config.json') | ConvertFrom-Json
$udp = New-Object System.Net.Sockets.UdpClient
$udp.Client.ReceiveTimeout = 3000
$ep = New-Object System.Net.IPEndPoint ([System.Net.IPAddress]::Loopback), $cfg.port
function Ask($json) {
    $b = [Text.Encoding]::UTF8.GetBytes($json)
    [void]$udp.Send($b, $b.Length, $ep)
    $from = New-Object System.Net.IPEndPoint ([System.Net.IPAddress]::Any), 0
    [Text.Encoding]::UTF8.GetString($udp.Receive([ref]$from)) | ConvertFrom-Json
}
Check ((Ask '{"t":"disc"}').t -eq 'here') 'responde al descubrimiento'
Check ((Ask (@{ t = 'hello'; pin = $cfg.pin; name = 'CI' } | ConvertTo-Json -Compress)).t -eq 'ok') 'acepta el PIN'

# ---- 3. Actualizar con MousePC abierto ----
$p = Start-Process $setup -ArgumentList '--install' -Wait -PassThru
Check ($p.ExitCode -eq 0) 'actualizar termina bien'
Start-Sleep 1
Check ($proc.HasExited) 'cerró el MousePC abierto para reemplazarlo'
Check ($null -eq (Get-ItemProperty $run).MousePC) 'sin --autostart quita el inicio con Windows'

# ---- 4. Desinstalar ----
$p = Start-Process $inst -ArgumentList '--uninstall', '--quiet' -Wait -PassThru
Start-Sleep 6
Check (-not (Test-Path $dir)) 'carpeta borrada'
Check (-not (Test-Path $key)) 'quitado de Aplicaciones'
foreach ($l in $lnks) { Check (-not (Test-Path $l)) "acceso $(Split-Path $l -Leaf) borrado" }
Check (Test-Path (Join-Path $env:APPDATA 'MousePC\config.json')) 'la configuración se conserva'
Write-Host 'Todo bien.'
