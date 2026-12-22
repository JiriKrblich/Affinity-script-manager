param([Parameter(Mandatory)][string]$Target)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:ASM_RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Only run the silent installer on a disposable GitHub runner.'
}
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$packages = @(Get-ChildItem "target/$Target/release/bundle/nsis/*.exe")
if ($packages.Count -ne 1) { throw 'Expected one NSIS package' }
$destination = Join-Path $env:RUNNER_TEMP "ASM install $([guid]::NewGuid())"
$installer = Start-Process -FilePath $packages[0].FullName -ArgumentList "/S /D=$destination" -Wait -PassThru
if ($installer.ExitCode -ne 0) { throw "NSIS exited with $($installer.ExitCode)" }
$binary = Join-Path $destination 'affinity-script-manager.exe'
if (!(Test-Path -LiteralPath $binary)) { throw 'Custom install path was ignored' }
$bytes = [IO.File]::ReadAllBytes($binary)
$offset = [BitConverter]::ToInt32($bytes, 60)
$machine = [BitConverter]::ToUInt16($bytes, $offset + 4)
$expected = if ($Target.StartsWith('aarch64-')) { 0xAA64 } else { 0x8664 }
if ($machine -ne $expected) { throw "Unexpected PE architecture $machine" }

function Wait-Control($Process, $Label, $Type) {
    $deadline = [DateTime]::UtcNow.AddSeconds(45)
    $nameFilter = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::NameProperty, $Label)
    while ([DateTime]::UtcNow -lt $deadline) {
        $Process.Refresh()
        if ($Process.HasExited) { throw 'Application closed during startup' }
        if ($Process.MainWindowHandle -ne [IntPtr]::Zero) {
            $window = [Windows.Automation.AutomationElement]::FromHandle($Process.MainWindowHandle)
            $controls = $window.FindAll([Windows.Automation.TreeScope]::Descendants, $nameFilter)
            foreach ($control in $controls) {
                if ($control.Current.ControlType -eq $Type -and $control.Current.IsEnabled) {
                    return $control
                }
            }
        }
        Start-Sleep -Milliseconds 300
    }
    throw "Missing enabled control $Label"
}

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--force-renderer-accessibility'
$app = Start-Process -FilePath $binary -PassThru
try {
    $button = Wait-Control $app 'Code Editor' ([Windows.Automation.ControlType]::Button)
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    $field = Wait-Control $app 'JavaScript' ([Windows.Automation.ControlType]::Edit)
    $value = $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
    if ($value.Current.IsReadOnly) { throw 'Editor is read-only' }
    Write-Output "Verified installed $Target WebView2 editor"
} finally {
    if (!$app.HasExited) {
        $null = $app.CloseMainWindow()
        if (!$app.WaitForExit(5000)) { $app.Kill() }
    }
}
