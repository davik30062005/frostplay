# Install:    install.ps1            (asks for admin through UAC)
# Uninstall:  install.ps1 -Uninstall
# Configure:  install.ps1 -Config    (edit frostplay.toml, check it, restart)
# -Stop and -Register are the two halves the setup program calls, already elevated.
# Files go to Program Files so only an admin can change what runs elevated.
param([switch]$Uninstall, [switch]$Config, [switch]$Stop, [switch]$Register,
    [string]$User, [string]$Dest = (Join-Path $env:ProgramFiles 'FrostPlay'), [string]$Task = 'FrostPlay')
$ErrorActionPreference = 'Stop'

function Stop-Daemon {
    if (Get-ScheduledTask -TaskName $Task -ErrorAction SilentlyContinue) { Stop-ScheduledTask -TaskName $Task }
    # Stopping the supervisor makes the worker thaw everything and exit; wait for that
    $ours = { Get-Process frostplayd -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$Dest\*" } }
    for ($i = 0; $i -lt 20 -and (& $ours); $i++) { Start-Sleep -Milliseconds 500 }
    & $ours | Stop-Process -Force
    if (Test-Path "$Dest\frostplay.exe") { & "$Dest\frostplay.exe" thaw | Out-Null }
}
function Remove-Task {
    Stop-Daemon
    if (Get-ScheduledTask -TaskName $Task -ErrorAction SilentlyContinue) { Unregister-ScheduledTask -TaskName $Task -Confirm:$false }
}
function Add-Task {
    # Elevation may have used another admin account: the task belongs to whoever is logged on
    $who = $User
    if (-not $who) { $who = (Get-CimInstance Win32_ComputerSystem).UserName }
    if (-not $who) { $who = "$env:USERDOMAIN\$env:USERNAME" }
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
    Register-ScheduledTask -TaskName $Task -Settings $settings -Force `
        -Action (New-ScheduledTaskAction -Execute "$Dest\frostplayd.exe") `
        -Trigger (New-ScheduledTaskTrigger -AtLogOn -User $who) `
        -Principal (New-ScheduledTaskPrincipal -UserId $who -LogonType Interactive -RunLevel Highest) `
        -Description 'Freezes other apps while a game is running' | Out-Null
    Start-ScheduledTask -TaskName $Task
}
# Buttons and icon are WScript.Shell flags; 4096 keeps the box on top
function Show-Box([string]$Text, [int]$Kind) { (New-Object -ComObject WScript.Shell).Popup($Text, 0, 'FrostPlay', $Kind + 4096) }
# Empty when frostplay.toml is fine, otherwise what is wrong with it
function Test-Config {
    $ErrorActionPreference = 'Continue' # stderr must not count as a script error
    [Console]::OutputEncoding = [Text.Encoding]::UTF8
    $out = & "$Dest\frostplay.exe" list 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE) { ($out -join "`n").Trim() }
}
function Edit-Config {
    # Notepad on Windows 11 hands the file to another process and returns, so waiting for it proves nothing
    Start-Process notepad.exe -ArgumentList "`"$Dest\frostplay.toml`""
    $text = "Sửa file cấu hình trong Notepad rồi lưu lại (Ctrl+S).`n`nLưu xong thì bấm OK để áp dụng. Bấm Cancel để thoát."
    $kind = 65
    while ((Show-Box $text $kind) -eq 1) {
        $wrong = Test-Config
        if (-not $wrong) {
            Stop-Daemon
            if (Get-ScheduledTask -TaskName $Task -ErrorAction SilentlyContinue) { Start-ScheduledTask -TaskName $Task } else { Add-Task }
            [void](Show-Box 'Đã áp dụng cấu hình mới.' 64)
            return
        }
        $text = "File cấu hình có lỗi nên chưa áp dụng:`n`n$wrong`n`nSửa lại, lưu rồi bấm OK."
        $kind = 49
        Start-Process notepad.exe -ArgumentList "`"$Dest\frostplay.toml`""
    }
}

$me = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    if ($Stop -or $Register) { throw 'Needs admin' }
    $a = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$PSCommandPath`" -User `"$env:USERDOMAIN\$env:USERNAME`""
    if ($Uninstall) { $a += ' -Uninstall' }
    if ($Config) { $a += ' -Config' }
    $p = Start-Process powershell.exe -Verb RunAs -ArgumentList $a -Wait -PassThru
    if ($p.ExitCode) { throw "Failed, exit code $($p.ExitCode)" }
    'Done.'
    return
}
if ($Stop) { Remove-Task; return }
if ($Register) { Add-Task; return }
if ($Config) { Edit-Config; return }

if ($Uninstall -and (Test-Path "$Dest\unins000.exe")) {
    # Installed by the setup program: its uninstaller also clears the Start menu and Settings entries
    Start-Process "$Dest\unins000.exe" -Wait
    return
}
Remove-Task
$files = 'frostplay.exe', 'frostplayd.exe', 'install.ps1'
if ($Uninstall) {
    $gone = $files + 'frostplay.log', 'frostplay.log.old', 'daemon.lock', 'frozen.lock'
    # 292: Yes/No, question mark, No by default
    if ((Test-Path "$Dest\frostplay.toml") -and (Show-Box 'Xoá luôn file cấu hình frostplay.toml? Chọn No để giữ lại cho lần cài sau.' 292) -eq 6) { $gone += 'frostplay.toml' }
    foreach ($f in $gone) { Remove-Item "$Dest\$f" -Force -ErrorAction SilentlyContinue }
    # An empty folder only: Remove-Item would stop and ask about anything left in it
    if ((Test-Path $Dest) -and -not (Get-ChildItem $Dest -Force)) { Remove-Item $Dest }
    return
}
if ($PSScriptRoot -ne $Dest) {
    New-Item -ItemType Directory $Dest -Force | Out-Null
    foreach ($f in $files) { Copy-Item "$PSScriptRoot\$f" $Dest -Force }
    # Keep a config that was already edited
    if (-not (Test-Path "$Dest\frostplay.toml")) { Copy-Item "$PSScriptRoot\frostplay.toml" $Dest }
}
Add-Task
