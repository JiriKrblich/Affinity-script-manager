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
function Install-PackageUnderTest([string]$Options) {
    $installer = Start-Process -FilePath $packages[0].FullName -ArgumentList $Options -Wait -PassThru
    if ($installer.ExitCode -ne 0) { throw "NSIS exited with $($installer.ExitCode)" }
}

Install-PackageUnderTest "/S /D=$destination"
$binary = Join-Path $destination 'affinity-script-manager.exe'
if (!(Test-Path -LiteralPath $binary)) { throw 'Custom install path was ignored' }
function Assert-Architecture($Path, $Expected) {
    $stream = [IO.File]::OpenRead($Path)
    try {
        $reader = [IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "Invalid DOS header in $Path" }
        $stream.Position = 60
        $offset = $reader.ReadUInt32()
        $stream.Position = $offset
        if ($reader.ReadUInt32() -ne 0x4550) { throw "Invalid PE header in $Path" }
        $machine = $reader.ReadUInt16()
        if ($machine -ne $Expected) { throw "Unexpected PE architecture $machine in $Path" }
    } finally {
        $stream.Dispose()
    }
}

$expected = if ($Target.StartsWith('aarch64-')) { 0xAA64 } else { 0x8664 }
Assert-Architecture $binary $expected
# A dynamically linked WebView2 loader must also match the installed executable.
$loader = Join-Path $destination 'WebView2Loader.dll'
if (Test-Path -LiteralPath $loader) { Assert-Architecture $loader $expected }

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

function Stop-TestApp($Process) {
    if (!$Process.HasExited) {
        $null = $Process.CloseMainWindow()
        if (!$Process.WaitForExit(5000)) {
            $Process.Kill()
            $Process.WaitForExit()
            throw 'Script Manager failed to close normally'
        }
    }
}

function Assert-EditorValue($Process, $Label, $ExpectedText) {
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    do {
        $field = Wait-Control $Process $Label ([Windows.Automation.ControlType]::Edit)
        $value = $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
        $state = $value.Current
        if (!$state.IsReadOnly -and $state.Value -ceq $ExpectedText) { return }
        Start-Sleep -Milliseconds 200
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Missing editable field with expected value for $Label"
}

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--force-renderer-accessibility'
$profileRoot = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'com.example.affinityscriptmanager'
if (Test-Path -LiteralPath $profileRoot) { throw 'Expected a clean release profile' }
$preferences = Join-Path $profileRoot 'preferences.json'
$library = Join-Path $profileRoot 'MyScripts'
$utf8 = [Text.UTF8Encoding]::new($false)
$app = Start-Process -FilePath $binary -PassThru
try {
    $button = Wait-Control $app 'Code Editor' ([Windows.Automation.ControlType]::Button)
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Assert-EditorValue $app 'JavaScript' ''
    $settings = [IO.File]::ReadAllText($preferences) | ConvertFrom-Json
    if ($settings.appearance -cne 'dark' -or $settings.glass -isnot [bool] -or $settings.glass) {
        throw 'Unexpected first-run Windows appearance'
    }
} finally {
    Stop-TestApp $app
}

# Use a single line to avoid UI Automation's platform-specific newline handling.
# Windows PowerShell reads this script as ANSI, so construct Unicode at runtime.
$fileName = "Local $([char]0x010D).js"
$text = "// $([char]0x017D)lut$([char]0x00FD) script"
$path = Join-Path $library $fileName
[IO.File]::WriteAllText($path, $text, $utf8)
$hash = (Get-FileHash -LiteralPath $path).Hash
$settings.start = 'develop'
[IO.File]::WriteAllText($preferences, ($settings | ConvertTo-Json), $utf8)
$settingsHash = (Get-FileHash -LiteralPath $preferences).Hash

# Exercise NSIS repair without passing /D again. Keep the original program
# aside so an installer which writes elsewhere cannot pass by launching it.
$originalBinary = Join-Path $env:RUNNER_TEMP "ASM original $([guid]::NewGuid()).exe"
Move-Item -LiteralPath $binary -Destination $originalBinary
Install-PackageUnderTest '/S /UPDATE'
if (!(Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw 'NSIS did not restore the executable in the original custom directory'
}
Assert-Architecture $binary $expected
if ((Get-FileHash -LiteralPath $binary).Hash -cne (Get-FileHash -LiteralPath $originalBinary).Hash) {
    throw 'Reinstallation did not restore the same executable'
}
if ((Get-FileHash -LiteralPath $preferences).Hash -cne $settingsHash -or
    (Get-FileHash -LiteralPath $path).Hash -cne $hash) {
    throw 'NSIS modified the user profile during reinstallation'
}
Write-Output 'Verified NSIS repair in the custom directory and preserved profile'
$app = Start-Process -FilePath $binary -PassThru
try {
    # No navigation on the second launch. Restoring the start page must load
    # the local file through the native library and the packaged WASM editor.
    Assert-EditorValue $app 'File name' $fileName
    Assert-EditorValue $app 'JavaScript' $text
} finally {
    Stop-TestApp $app
}
if ((Get-FileHash -LiteralPath $path).Hash -cne $hash) { throw 'Startup changed the script' }
Write-Output "Verified installed $Target WebView2 editor, Windows defaults and restart"
