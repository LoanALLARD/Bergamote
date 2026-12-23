# Installs Bergamote with its setup program, the way a silent deployment would, checks what it
# put on the machine, starts the installed app, updates it in one click to a version 9.9.9 built for
# the occasion, then uninstalls it.
#
#   pwsh -File windows/scripts/installer-test.ps1
#
# Both setup programs must have been built: windows/publish (the real one) and windows/publish-next
# (the same app as version 9.9.9), see .github/workflows/build.yml.
$ErrorActionPreference = "Stop"
$setup = Get-ChildItem (Join-Path $PSScriptRoot "..\publish\Bergamote-Setup-*.exe") | Select-Object -First 1
$next = Get-ChildItem (Join-Path $PSScriptRoot "..\publish-next\Bergamote-Setup-9.9.9.exe") -ErrorAction SilentlyContinue | Select-Object -First 1
$installed = Join-Path $env:LOCALAPPDATA "Programs\Bergamote\Bergamote.exe"
$shortcut = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Bergamote.lnk"
$uninstaller = Join-Path $env:LOCALAPPDATA "Programs\Bergamote\unins000.exe"
$failed = $false
$report = @()
function Check($ok, $label) {
    $line = if ($ok) { "ok     $label" } else { "FAILED $label" }
    Write-Host $line
    $script:report += $line
    if (-not $ok) { $script:failed = $true }
}

# A stand-in for GitHub, on this machine: it announces version 9.9.9 with the fingerprint of its
# setup program, and serves that file.
$site = "http://localhost:8098"
$name = "Bergamote-9.9.9-windows-x64-setup.exe"
$github = Start-ThreadJob -ArgumentList $site, $name, $next.FullName -ScriptBlock {
    param($site, $name, $file)
    $digest = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLowerInvariant()
    $asset = @{ name = $name; size = (Get-Item $file).Length; digest = "sha256:$digest"; browser_download_url = "https://github.com/LoanALLARD/Bergamote/releases/download/v9.9.9/$name" }
    $answer = [System.Text.Encoding]::UTF8.GetBytes((@{ tag_name = "v9.9.9"; assets = @($asset) } | ConvertTo-Json -Depth 4))
    $listener = [System.Net.HttpListener]::new()
    $listener.Prefixes.Add("$site/")
    $listener.Start()
    while ($true) {
        # Waiting in short steps, so that the job can be stopped at the end of the test.
        $request = $listener.GetContextAsync()
        while (-not $request.Wait(200)) { }
        $context = $request.Result
        $bytes = if ($context.Request.Url.AbsolutePath -eq "/setup") { [System.IO.File]::ReadAllBytes($file) } else { $answer }
        $context.Response.ContentLength64 = $bytes.Length
        try { $context.Response.OutputStream.Write($bytes, 0, $bytes.Length); $context.Response.Close() } catch { }
    }
}
$env:BERGAMOTE_UPDATE_URL = "$site/latest"
$env:BERGAMOTE_UPDATE_DOWNLOAD = "$site/setup"
$env:BERGAMOTE_DEBUG = "1"
$data = Join-Path $env:LOCALAPPDATA "Bergamote"
$settings = Join-Path $env:APPDATA "Bergamote\settings.json"
$debug = Join-Path $data "debug.log"
Remove-Item -Recurse -Force $data -ErrorAction SilentlyContinue
Remove-Item -Force $settings -ErrorAction SilentlyContinue
function Wait-Log($pattern, $seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    do {
        if ((Test-Path $debug) -and ((Get-Content $debug -Raw) -match $pattern)) { return $true }
        Start-Sleep -Milliseconds 400
    } while ((Get-Date) -lt $deadline)
    return $false
}

Check ($null -ne $next) "a later version was built to update to"
Check ($null -ne $setup) "the setup program was built"
if ($setup) {
    $install = Start-Process -FilePath $setup.FullName -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -Wait -PassThru
    Check ($install.ExitCode -eq 0) "the setup program installs without asking for administrator rights"
    Check (Test-Path $installed) "the app is installed in the user's Programs folder"
    Check (Test-Path $shortcut) "a Start menu shortcut is created"
    Check (Test-Path $uninstaller) "an uninstaller is registered"

    if (Test-Path $installed) {
        $app = Start-Process -FilePath $installed -PassThru
        Start-Sleep -Seconds 8
        Check (-not $app.HasExited) "the installed app starts and keeps running"
        $before = (Get-Item $installed).VersionInfo.ProductVersion

        # Launching the app again opens its settings, where the update is offered: one click.
        Check (Wait-Log "update: UpToDate; offered: 9\.9\.9" 30) "the installed app finds out that version 9.9.9 exists"
        Start-Process -FilePath $installed -Wait
        Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
        $automation = [System.Windows.Automation.AutomationElement]
        $byTitle = New-Object System.Windows.Automation.PropertyCondition($automation::NameProperty, "Bergamote Settings")
        $byId = New-Object System.Windows.Automation.PropertyCondition($automation::AutomationIdProperty, "update")
        $button = $null
        $deadline = (Get-Date).AddSeconds(20)
        while (-not $button -and (Get-Date) -lt $deadline) {
            $window = $automation::RootElement.FindFirst([System.Windows.Automation.TreeScope]::Children, $byTitle)
            if ($window) { $button = $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $byId) }
            Start-Sleep -Milliseconds 300
        }
        Check (($null -ne $button) -and ($button.Current.Name -eq "Update to 9.9.9")) "its settings offer to update"
        if ($button) {
            $kept = Get-Content $settings -Raw | ConvertFrom-Json
            $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
            Check (Wait-Log "update: running Bergamote-9\.9\.9-setup\.exe" 60) "one click downloads the setup program, checks it and runs it"
            Check (Wait-Log "update: now running 9\.9\.9" 90) "the app comes back by itself, as version 9.9.9"
            $after = (Get-Item $installed).VersionInfo.ProductVersion
            Check ($after -like "9.9.9*") "the installed app was replaced ($before, then $after)"
            Check ($app.HasExited) "the previous version is no longer running"
            $running = @(Get-Process -Name Bergamote -ErrorAction SilentlyContinue)
            Check ($running.Count -eq 1 -and $running[0].Path -eq $installed) "exactly one Bergamote is running, the installed one"
            $now = Get-Content $settings -Raw | ConvertFrom-Json
            Check ($now.ConversionKey -eq $kept.ConversionKey -and $now.LastUpdateCheck -eq $kept.LastUpdateCheck) "its settings were kept"
            $deadline = (Get-Date).AddSeconds(40)
            $left = { @(Get-ChildItem (Join-Path $data "updates") -File -ErrorAction SilentlyContinue).Count }
            while ((& $left) -gt 0 -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
            Check ((& $left) -eq 0) "the downloaded setup program is cleaned up"
            $errors = Join-Path $data "bergamote.log"
            Check (-not (Test-Path $errors)) "no error was logged"
            if (Test-Path $errors) { Get-Content $errors | Select-Object -First 20 | Write-Host }
        }
        Write-Host "--- app log ---"
        if (Test-Path $debug) { Get-Content $debug | Write-Host }
        Get-Process -Name Bergamote -ErrorAction SilentlyContinue | ForEach-Object { $_.Kill(); $_.WaitForExit() }
    }
    if (Test-Path $uninstaller) {
        $removal = Start-Process -FilePath $uninstaller -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -Wait -PassThru
        Start-Sleep -Seconds 3
        Check ($removal.ExitCode -eq 0 -and -not (Test-Path $installed)) "uninstalling removes the app"
        Check (-not (Test-Path $shortcut)) "and its Start menu shortcut"
    }
}
Remove-Job -Job $github -Force -ErrorAction SilentlyContinue
$level = if ($failed) { "error" } else { "notice" }
Write-Host ("::{0} title=Windows installer test::{1}" -f $level, ($report -join "%0A"))
if ($failed) { exit 1 }
