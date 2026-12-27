# Install:    install.ps1            (asks for admin through UAC)
# Uninstall:  install.ps1 -Uninstall
# Files go to Program Files so only an admin can change what runs elevated.
param([switch]$Uninstall, [string]$User = "$env:USERDOMAIN\$env:USERNAME")
$ErrorActionPreference = 'Stop'
$task = 'FrostPlay'
$dest = Join-Path $env:ProgramFiles 'FrostPlay'
$me = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $a = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -User `"$User`""
    if ($Uninstall) { $a += ' -Uninstall' }
    $p = Start-Process powershell.exe -Verb RunAs -ArgumentList $a -Wait -PassThru
    if ($p.ExitCode) { throw "Failed, exit code $($p.ExitCode)" }
    'Done.'
    return
}
if (Get-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue) {
    Stop-ScheduledTask -TaskName $task
    Unregister-ScheduledTask -TaskName $task -Confirm:$false
}
# Stopping the supervisor makes the worker thaw everything and exit; wait for that
for ($i = 0; $i -lt 20 -and (Get-Process frostplayd -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 }
Get-Process frostplayd -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$dest\*" } | Stop-Process -Force
if (Test-Path "$dest\frostplay.exe") { & "$dest\frostplay.exe" thaw }

$files = 'frostplay.exe', 'frostplayd.exe', 'install.ps1'
if ($Uninstall) {
    foreach ($f in $files + 'frostplay.toml', 'frostplay.log', 'frostplay.log.old', 'daemon.lock', 'frozen.lock') { Remove-Item "$dest\$f" -Force -ErrorAction SilentlyContinue }
    # An empty folder only: Remove-Item would stop and ask about anything left in it
    if ((Test-Path $dest) -and -not (Get-ChildItem $dest -Force)) { Remove-Item $dest }
    return
}
New-Item -ItemType Directory $dest -Force | Out-Null
foreach ($f in $files) { Copy-Item "$PSScriptRoot\$f" $dest -Force }
# Keep a config that was already edited
if (-not (Test-Path "$dest\frostplay.toml")) { Copy-Item "$PSScriptRoot\frostplay.toml" $dest }

$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
    -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
Register-ScheduledTask -TaskName $task -Settings $settings `
    -Action (New-ScheduledTaskAction -Execute "$dest\frostplayd.exe") `
    -Trigger (New-ScheduledTaskTrigger -AtLogOn -User $User) `
    -Principal (New-ScheduledTaskPrincipal -UserId $User -LogonType Interactive -RunLevel Highest) `
    -Description 'Freezes other apps while a game is running' | Out-Null
Start-ScheduledTask -TaskName $task
