param([Parameter(Mandatory)][string]$Target)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:ASM_RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Only run the silent installer on a disposable GitHub runner.'
}
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms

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

function Wait-Control($Process, $Label, $Type, $RequiredPattern = $null) {
    $deadline = [DateTime]::UtcNow.AddSeconds(45)
    $filters = foreach ($name in $Label) {
        [Windows.Automation.PropertyCondition]::new(
            [Windows.Automation.AutomationElement]::NameProperty, $name)
    }
    $nameFilter = if ($Label -is [array]) {
        [Windows.Automation.OrCondition]::new([Windows.Automation.Condition[]]$filters)
    } else { $filters }
    while ([DateTime]::UtcNow -lt $deadline) {
        $Process.Refresh()
        if ($Process.HasExited) { throw 'Application closed during startup' }
        if ($Process.MainWindowHandle -ne [IntPtr]::Zero) {
            $window = [Windows.Automation.AutomationElement]::FromHandle($Process.MainWindowHandle)
            $controls = $window.FindAll([Windows.Automation.TreeScope]::Descendants, $nameFilter)
            foreach ($control in $controls) {
                if (($null -eq $Type -or $control.Current.ControlType -eq $Type) -and $control.Current.IsEnabled) {
                    if ($null -ne $RequiredPattern -and !$control.GetCurrentPropertyValue($RequiredPattern)) {
                        continue
                    }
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

function Wait-Appearance([string]$Path, [string]$Theme, [string]$Tone, [bool]$Glass) {
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        # Do not block the application's atomic replacement while polling.
        $sharing = [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
        $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, $sharing)
        try {
            $reader = [IO.StreamReader]::new($stream)
            try { $state = $reader.ReadToEnd() | ConvertFrom-Json }
            finally { $reader.Dispose() }
        } finally { $stream.Dispose() }
        if ($state.appearance -ceq $Theme -and $state.tone -ceq $Tone -and
            $state.glass -is [bool] -and $state.glass -eq $Glass) {
            return $state
        }
        Start-Sleep -Milliseconds 150
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Expected $Theme/$Tone/glass=$Glass, got $($state.appearance)/$($state.tone)/glass=$($state.glass)"
}

function Set-AdjacentOption($Process, $Label, $Current, $Key) {
    $control = Wait-Control $Process @($Label, "$Label $Current") ([Windows.Automation.ControlType]::ComboBox)
    $control.SetFocus()
    $deadline = [DateTime]::UtcNow.AddSeconds(5)
    while (!$control.Current.HasKeyboardFocus) {
        if ([DateTime]::UtcNow -gt $deadline) { throw "Focus did not reach $Label" }
        Start-Sleep -Milliseconds 100
    }
    [Windows.Forms.SendKeys]::SendWait($Key)
}

function Switch-Glass($Process, $Expected) {
    $control = Wait-Control $Process 'Liquid Glass' $null ([Windows.Automation.AutomationElement]::IsTogglePatternAvailableProperty)
    $pattern = $control.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    if ($pattern.Current.ToggleState -ne $Expected) { throw 'Incorrect Liquid Glass switch state' }
    $pattern.Toggle()
}

function Open-Settings($Process) {
    $button = Wait-Control $Process 'App Settings' ([Windows.Automation.ControlType]::Button)
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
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
    $null = Wait-Appearance $preferences 'dark' 'Midnight' $false
    Open-Settings $app
    Set-AdjacentOption $app 'Workspace tone' 'Midnight' '{DOWN}'
    $null = Wait-Appearance $preferences 'dark' 'Ink' $false
    Switch-Glass $app ([Windows.Automation.ToggleState]::Off)
    $null = Wait-Appearance $preferences 'dark' 'Ink' $true
    Set-AdjacentOption $app 'Appearance' 'Dark' '{DOWN}'
    $settings = Wait-Appearance $preferences 'light' 'Ink' $true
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
    Open-Settings $app
    Switch-Glass $app ([Windows.Automation.ToggleState]::On)
    $null = Wait-Appearance $preferences 'light' 'Ink' $false
    Set-AdjacentOption $app 'Appearance' 'Light' '{UP}'
    $null = Wait-Appearance $preferences 'dark' 'Ink' $false
    Set-AdjacentOption $app 'Workspace tone' 'Ink' '{UP}'
    $null = Wait-Appearance $preferences 'dark' 'Midnight' $false
} finally {
    Stop-TestApp $app
}
if ((Get-FileHash -LiteralPath $path).Hash -cne $hash) { throw 'Startup changed the script' }
Write-Output "Verified installed $Target WebView2 editor, appearance controls, keyboard focus and restart"

# Start the published Electron payload without installing its NSIS registration
# over the Tauri one. Never pass --user-data-dir: the path is part of this test.
$arch = if ($expected -eq 0xAA64) { 'arm64' } else { 'x64' }
$digests = @{
    arm64 = '8e59704a2a217a27dffdd3e3f7b8f8b08c243b05983b43cc4f3f784811906cd9'
    x64 = 'aeb75cfa35b6a20ae1e092f4adfb66fdc265a1e3b454e93559e03fdec00f03a4'
}
$asset = "Script.Manager.for.Affinity-1.4.2-win-$arch.exe"
$archive = Join-Path $env:RUNNER_TEMP $asset
$legacyDir = Join-Path $env:RUNNER_TEMP "ASM Electron $([guid]::NewGuid())"
$release = 'https://github.com/JiriKrblich/Affinity-script-manager/releases/download/v1.4.2'
curl.exe --fail --location --retry 2 --max-time 90 --output $archive "$release/$asset"
if ($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $digests[$arch]) {
    throw 'Missing or unrecognized Electron 1.4.2 release'
}
& '7z.exe' x '-t7z' "-o$legacyDir" $archive
if ($LASTEXITCODE -ne 0) { throw 'Could not extract Electron payload' }
$legacyExe = Join-Path $legacyDir 'Script Manager for Affinity.exe'
Assert-Architecture $legacyExe $expected
$roaming = [Environment]::GetFolderPath('ApplicationData')
$candidates = @('Script Manager for Affinity', 'affinity-script-manager') | ForEach-Object {
    Join-Path $roaming $_
}
foreach ($candidate in $candidates) {
    if (Test-Path -LiteralPath $candidate) { throw 'Expected no Electron profile on this runner' }
}
function Start-LegacyProfile {
    $old = Start-Process -FilePath $legacyExe -WorkingDirectory $legacyDir -PassThru
    try {
        $deadline = [DateTime]::UtcNow.AddSeconds(45)
        do {
            $old.Refresh()
            if ($old.HasExited) { throw 'Electron exited during startup' }
            $found = @($candidates | Where-Object {
                (Test-Path -LiteralPath (Join-Path $_ 'config.json') -PathType Leaf) -and
                (Test-Path -LiteralPath (Join-Path $_ 'MyScripts') -PathType Container)
            })
            if ($old.MainWindowHandle -ne [IntPtr]::Zero -and $found.Count -eq 1) {
                return $found[0]
            }
            Start-Sleep -Milliseconds 250
        } while ([DateTime]::UtcNow -lt $deadline)
        throw 'Electron did not open a window with one recognized roaming profile'
    } finally {
        Stop-TestApp $old
    }
}

$legacy = Start-LegacyProfile
$legacyFile = Join-Path (Join-Path $legacy 'MyScripts') $fileName
$legacyText = "$text from Electron"
[IO.File]::WriteAllText($legacyFile, $legacyText, $utf8)
$legacyHash = (Get-FileHash -LiteralPath $legacyFile).Hash
$env:ASM_LEGACY_SDK_ROOT = $legacy
$case = 'profiles::tests::installed_profiles_round_trip_without_starting_electron'
$result = & cargo test --locked -p affinity-script-manager $case '--' '--ignored' '--exact' '--nocapture'
$code = $LASTEXITCODE
$result | Write-Output
if ($code -ne 0 -or !($result -match 'test result: ok. 1 passed;')) { throw 'Native import and profile rollback failed' }
function Assert-ProfileCopy($Root, $Source, $Name, $ExpectedHash) {
    $selected = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $Root 'active-profile.json') | ConvertFrom-Json
    if ($selected -cne $Source) { throw "Expected profile $Source, got $selected" }
    $index = switch -CaseSensitive ($Source) {
        'Script Manager for Affinity' { 0 }
        'affinity-script-manager' { 1 }
        default { throw 'Unexpected Electron profile' }
    }
    $copy = Join-Path (Join-Path $Root "import-$index/MyScripts") $Name
    if ((Get-FileHash -LiteralPath $copy).Hash -cne $ExpectedHash) { throw 'Wrong imported script' }
}

function Confirm-ProfileSwitch($Process) {
    # RFD opens a native dialog. Match both the process and the specific
    # confirmation before invoking OK. Never send Enter to the desktop.
    $question = (Get-Content -Raw -Encoding UTF8 -LiteralPath 'locales/en.json' | ConvertFrom-Json).'profiles.confirm'
    if (!$question) { throw 'Missing profile confirmation label' }
    $scope = [Windows.Automation.TreeScope]::Descendants
    $owner = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ProcessIdProperty, [int]$Process.Id)
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    do {
        $windows = [Windows.Automation.AutomationElement]::RootElement.FindAll(
            [Windows.Automation.TreeScope]::Children, $owner)
        foreach ($window in $windows) {
            if ($window.Current.ClassName -ne '#32770') { continue }
            $controls = $window.FindAll($scope, [Windows.Automation.Condition]::TrueCondition)
            $prompt = $false
            $ok = $null
            foreach ($control in $controls) {
                if ($control.Current.Name -ceq $question) {
                    $prompt = $true
                }
                if ($control.Current.Name -ceq 'OK' -and
                    $control.Current.ControlType -eq [Windows.Automation.ControlType]::Button) {
                    $ok = $control
                }
            }
            if ($prompt -and $null -ne $ok) {
                $ok.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
                return
            }
        }
        Start-Sleep -Milliseconds 200
    } while ([DateTime]::UtcNow -lt $deadline)
    throw 'Missing profile switch confirmation'
}

$legacyName = Split-Path -Leaf $legacy
$app = Start-Process -FilePath $binary -PassThru
try {
    Assert-EditorValue $app 'JavaScript' $text
    Open-Settings $app
    $folders = Wait-Control $app 'Script folders' ([Windows.Automation.ControlType]::Button)
    $folders.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Set-AdjacentOption $app 'Profiles' 'Tauri' '{DOWN}'
    $switchButton = Wait-Control $app 'Switch' ([Windows.Automation.ControlType]::Button)
    $switchButton.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Confirm-ProfileSwitch $app
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    while (!(Test-Path -LiteralPath (Join-Path $profileRoot 'active-profile.json'))) {
        if ([DateTime]::UtcNow -gt $deadline) { throw 'Profile selection was not persisted' }
        Start-Sleep -Milliseconds 200
    }
    Assert-ProfileCopy $profileRoot $legacyName $fileName $legacyHash
} finally {
    Stop-TestApp $app
}

$app = Start-Process -FilePath $binary -PassThru
try {
    $editor = Wait-Control $app 'Code Editor' ([Windows.Automation.ControlType]::Button)
    $editor.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Assert-EditorValue $app 'File name' $fileName
    Assert-EditorValue $app 'JavaScript' $legacyText
} finally {
    Stop-TestApp $app
}
if ((Get-FileHash -LiteralPath $path).Hash -cne $hash) { throw 'Import modified the native script' }
Write-Output 'Verified installed profile selection and imported editor content across restart'
if ((Start-LegacyProfile) -cne $legacy -or (Get-FileHash -LiteralPath $legacyFile).Hash -cne $legacyHash) {
    throw 'Electron could not reopen the original library unchanged'
}
Write-Output "Verified Electron 1.4.2 userData, isolated Rust migration and reopening $legacy"

# Give the installed application a genuine first launch after Electron.
# Both roaming profiles were created by this job on a disposable runner.
# Keep the manual migration above intact so an old pointer cannot mask a failure.
function Assert-LinkedFolders($Root, $Main, $Watched) {
    $configs = @(Get-ChildItem -LiteralPath $Root -Directory -Filter 'import-*')
    if ($configs.Count -ne 1) { throw 'Expected one automatically imported profile' }
    $config = Get-Content -Raw -Encoding UTF8 -LiteralPath (
        Join-Path $configs[0].FullName 'config.json') | ConvertFrom-Json
    if ($config.scriptsDirectory -cne $Main -or $config.watchedFolders.Count -ne 1 -or
        $config.watchedFolders[0] -cne $Watched) {
        throw 'Automatic migration lost custom or watched folders'
    }
    if (Test-Path -LiteralPath $Watched) { throw 'Migration created a missing watched folder' }
}

$previous = "$profileRoot.manual-$([guid]::NewGuid())"
$custom = Join-Path $env:RUNNER_TEMP "ASM custom $([guid]::NewGuid())"
$offline = Join-Path $env:RUNNER_TEMP "ASM offline $([guid]::NewGuid())"
$null = New-Item -ItemType Directory -Path $custom
$customFile = Join-Path $custom $fileName
$customText = "$text in a linked folder"
[IO.File]::WriteAllText($customFile, $customText, $utf8)
$legacyConfig = Join-Path $legacy 'config.json'
$originalConfig = [IO.File]::ReadAllBytes($legacyConfig)
$config = Get-Content -Raw -Encoding UTF8 -LiteralPath $legacyConfig | ConvertFrom-Json
$config | Add-Member -NotePropertyName scriptsDirectory -NotePropertyValue $custom -Force
$config | Add-Member -NotePropertyName watchedFolders -NotePropertyValue @($offline) -Force
Move-Item -LiteralPath $profileRoot -Destination $previous
try {
    [IO.File]::WriteAllText($legacyConfig, ($config | ConvertTo-Json -Depth 20), $utf8)
    $configHash = (Get-FileHash -LiteralPath $legacyConfig).Hash
    foreach ($launch in 1, 2) {
        $app = Start-Process -FilePath $binary -PassThru
        try {
            $editor = Wait-Control $app 'Code Editor' ([Windows.Automation.ControlType]::Button)
            $editor.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
            Assert-EditorValue $app 'File name' $fileName
            Assert-EditorValue $app 'JavaScript' $customText
            Assert-ProfileCopy $profileRoot $legacyName $fileName $legacyHash
            Assert-LinkedFolders $profileRoot $custom $offline
        } finally {
            Stop-TestApp $app
        }
        if ($launch -eq 1) {
            $customText += ' after restart'
            [IO.File]::WriteAllText($customFile, $customText, $utf8)
        }
    }
    if ((Get-FileHash -LiteralPath $legacyConfig).Hash -cne $configHash -or
        (Get-FileHash -LiteralPath $legacyFile).Hash -cne $legacyHash) {
        throw 'Automatic migration modified the original Electron profile'
    }
} finally {
    [IO.File]::WriteAllBytes($legacyConfig, $originalConfig)
    if (Test-Path -LiteralPath $profileRoot) {
        Move-Item -LiteralPath $profileRoot -Destination "$profileRoot.automatic-$([guid]::NewGuid())"
    }
    Move-Item -LiteralPath $previous -Destination $profileRoot
}
Write-Output 'Verified automatic upgrade, linked folder changes across restart and offline paths'
