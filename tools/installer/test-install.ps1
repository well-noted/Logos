# Installs the Logos installer silently into a temporary folder, checks what it put there, starts the
# installed program, checks that a double-clicked .lga reaches it, then uninstalls silently and checks
# that nothing is left. Any failed check stops the script with a non-zero exit code.
#
#   powershell -File tools\installer\test-install.ps1 -Installer path\to\Logos_X.Y.Z_x64-setup.exe
#
# Run by .github/workflows/release-installer.yml on a clean runner. It installs and uninstalls for the
# current user, so on a PC with Logos already installed, give it another -InstallDir and expect the
# uninstaller to remove Logos's registered file types and shortcut as well.
param(
    [Parameter(Mandatory = $true)] [string] $Installer,
    [string] $InstallDir = (Join-Path ([IO.Path]::GetTempPath()) "logos-install-test"),
    [int] $LaunchSeconds = 20,
    # The short commit id the installer was built from, as `logos --version` must print it (blank: any)
    [string] $ExpectedCommit = ""
)

$ErrorActionPreference = "Stop"
$report = New-Object System.Collections.Generic.List[string]

function Pass([string] $what) {
    Write-Host "PASS  $what"
    $report.Add("- PASS: $what")
}

function Fail([string] $what) {
    Write-Host "FAIL  $what"
    $report.Add("- **FAIL: $what**")
    Finish 1
}

function Finish([int] $code) {
    if ($env:GITHUB_STEP_SUMMARY) {
        "### Install test`n" + ($report -join "`n") | Add-Content -Path $env:GITHUB_STEP_SUMMARY -Encoding utf8
    }
    exit $code
}

function Wait-Until([scriptblock] $condition, [int] $seconds) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) {
        if (& $condition) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return [bool](& $condition)
}

function Logos-Shortcuts {
    $roots = @(
        (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"),
        (Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs")
    ) | Where-Object { Test-Path $_ }
    foreach ($r in $roots) {
        Get-ChildItem -Path $r -Recurse -Filter "Logos*.lnk" -ErrorAction SilentlyContinue
    }
}

function Uninstall-Entries {
    $keys = @(
        "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall",
        "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall"
    )
    foreach ($k in $keys) {
        if (-not (Test-Path $k)) { continue }
        foreach ($sub in Get-ChildItem $k -ErrorAction SilentlyContinue) {
            $p = Get-ItemProperty $sub.PSPath -ErrorAction SilentlyContinue
            if ($p.DisplayName -eq "Logos") { $sub.PSPath }
        }
    }
}

# The current user's PATH as stored (unexpanded), its type, and its non-empty entries.
function User-Path {
    $k = Get-Item "HKCU:\Environment"
    $raw = [string]$k.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $kind = ""
    try { $kind = [string]$k.GetValueKind("Path") } catch { }
    [pscustomobject]@{ Raw = $raw; Kind = $kind; Entries = @($raw -split ";" | Where-Object { $_ -ne "" }) }
}

function Has-Entry($path, [string] $dir) {
    @($path.Entries | Where-Object { $_.TrimEnd("\") -ieq $dir.TrimEnd("\") }).Count -gt 0
}

function Install-To([string] $dir, [string[]] $options) {
    $a = @("/S") + $options + @("/D=$dir")
    $p = Start-Process -FilePath $Installer -ArgumentList $a -Wait -PassThru
    if ($p.ExitCode -ne 0) { Fail "the installer ($($options -join ' ')) exited with code $($p.ExitCode)" }
}

function Uninstall-From([string] $dir) {
    Get-Process -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($dir, [StringComparison]::OrdinalIgnoreCase) } |
        ForEach-Object { try { $_.Kill() } catch { } }
    Start-Process -FilePath (Join-Path $dir "uninstall.exe") -ArgumentList "/S" -Wait | Out-Null
    if (-not (Wait-Until { -not (Test-Path $dir) } 120)) { Fail "the install folder $dir is still there after the uninstaller ran" }
}

# The processor a program is for, from its header.
function Program-Arch([string] $path) {
    $b = [IO.File]::ReadAllBytes($path)
    $machine = [BitConverter]::ToUInt16($b, [BitConverter]::ToInt32($b, 0x3C) + 4)
    switch ($machine) { 0x8664 { "x64" } 0xAA64 { "arm64" } default { "0x{0:X4}" -f $machine } }
}

function Stop-InstalledLogos {
    Get-Process -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($InstallDir, [StringComparison]::OrdinalIgnoreCase) } |
        ForEach-Object { try { $_.Kill() } catch { } }
}

if (-not (Test-Path $Installer)) { Fail "installer not found: $Installer" }
$Installer = (Resolve-Path $Installer).Path
# The version to expect comes from the installer's file name (Logos_X.Y.Z_x64-setup.exe, or _arm64).
if ((Split-Path $Installer -Leaf) -notmatch "^Logos_(\d+\.\d+\.\d+)_(x64|arm64)-setup\.exe$") { Fail "installer name is not Logos_X.Y.Z_x64-setup.exe or Logos_X.Y.Z_arm64-setup.exe: $Installer" }
$ExpectVer = $Matches[1]
$ExpectArch = $Matches[2]
$VerRe = [regex]::Escape($ExpectVer)
if (Test-Path $InstallDir) { Fail "$InstallDir already exists; the test needs an empty place to install" }
Write-Host "Installer: $Installer ($([math]::Round((Get-Item $Installer).Length / 1MB, 1)) MB)"
Write-Host "Install to: $InstallDir"
$pathBefore = User-Path

if (@(Logos-Shortcuts).Count -gt 0) { Fail "a Logos Start-menu shortcut exists before the install; the test needs a clean machine" }
if (@(Uninstall-Entries).Count -gt 0) { Fail "Logos is already registered as installed; the test needs a clean machine" }

# ---- install ----------------------------------------------------------------------------------
# NSIS: /S is silent; /D= sets the folder, must be the last argument and is not quoted.
$p = Start-Process -FilePath $Installer -ArgumentList @("/S", "/D=$InstallDir") -Wait -PassThru
if ($p.ExitCode -ne 0) { Fail "the installer exited with code $($p.ExitCode)" }
Pass "silent install exited with 0"

if (-not (Test-Path $InstallDir)) { Fail "the installer made no folder at $InstallDir" }
Write-Host "Installed files:"
Get-ChildItem $InstallDir -Force | ForEach-Object { Write-Host "  $($_.Name)" }

# ---- what was installed -----------------------------------------------------------------------
$exes = @(Get-ChildItem $InstallDir -Filter *.exe | Where-Object { $_.Name -notin @("uninstall.exe", "logos.exe") })
if ($exes.Count -ne 1) { Fail "expected exactly one program beside uninstall.exe and logos.exe, found $($exes.Count): $($exes.Name -join ', ')" }
$exe = $exes[0].FullName
Pass "the program is installed: $($exes[0].Name) ($([math]::Round($exes[0].Length / 1MB, 1)) MB)"

# The logos command is ticked by default, so a silent install without options has it; the PATH
# is unticked, so a silent install leaves the user's PATH alone.
$cli = Join-Path $InstallDir "logos.exe"
if (-not (Test-Path $cli)) { Fail "logos.exe is not installed by default" }
# Both programs are for the processor the installer is named after.
foreach ($f in @($exe, $cli)) {
    $arch = Program-Arch $f
    if ($arch -ne $ExpectArch) { Fail "$(Split-Path $f -Leaf) is a program for $arch, not $ExpectArch" }
}
Pass "the programs are for $ExpectArch"
Pass "the logos command is installed by default ($([math]::Round((Get-Item $cli).Length / 1MB, 1)) MB)"
$ver = (& $cli --version 2>&1 | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { Fail "logos --version exited with ${LASTEXITCODE}: $ver" }
if ($ver -notmatch "^logos $VerRe \(([0-9a-f]{8,12}(-dirty)?|unknown)\)$") { Fail "logos --version printed '$ver', expected 'logos $ExpectVer (<commit>)'" }
if ($ExpectedCommit -and $ver -notlike "*($ExpectedCommit)") { Fail "logos --version printed '$ver', expected the commit $ExpectedCommit" }
Pass "logos --version: $ver"
$help = (& $cli help 2>&1 | Out-String)
if ($LASTEXITCODE -ne 0 -or $help -notlike "*logos --version*") { Fail "logos help failed or does not list --version" }
Pass "logos help runs"
$pathNow = User-Path
if ($pathNow.Raw -ne $pathBefore.Raw -or $pathNow.Kind -ne $pathBefore.Kind) { Fail "a default install changed the user's PATH" }
Pass "a default install leaves the user's PATH alone"

if (-not (Test-Path (Join-Path $InstallDir "uninstall.exe"))) { Fail "uninstall.exe is missing" }
Pass "uninstall.exe is installed"

$jar = Join-Path $InstallDir "logos-bridge-0.0.0.jar"
if (-not (Test-Path $jar) -or (Get-Item $jar).Length -lt 10000) { Fail "the bridge jar is missing or empty: $jar" }
Pass "the bridge jar is beside the program ($((Get-Item $jar).Length) bytes)"

$models = Join-Path $InstallDir "models"
$modelFiles = @(Get-ChildItem $models -Recurse -File -ErrorAction SilentlyContinue)
if ($modelFiles.Count -lt 10) { Fail "models/ holds $($modelFiles.Count) files (expected the examples)" }
if (-not (Test-Path (Join-Path $models "library.toml"))) { Fail "models/library.toml is missing (the examples' index)" }
$nlogox = @($modelFiles | Where-Object { $_.Extension -eq ".nlogox" })
if ($nlogox.Count -lt 1) { Fail "models/ holds no .nlogox model" }
Pass "models/ holds $($modelFiles.Count) files, $($nlogox.Count) of them .nlogox models"

# The page template ships beside the programs, and the installed command makes a page with it.
$page = Join-Path ([IO.Path]::GetTempPath()) "logos-export-test.html"
Remove-Item $page -Force -ErrorAction SilentlyContinue
$made = (& $cli export-page $nlogox[0].FullName --out $page 2>&1 | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $page)) { Fail "logos export-page failed: $made" }
if ((Get-Item $page).Length -lt 1MB) { Fail "logos export-page wrote a page of only $((Get-Item $page).Length) bytes" }
Remove-Item $page -Force
Pass "logos export-page: $made"
# Tauri names each of the app's own files in the program as plain text.
$appText = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
foreach ($f in @("page.js", "page.css", "worker.js", "logos_web.wasm.gz", "label-font.ttf")) {
    if ($appText.IndexOf("/web/$f", [StringComparison]::Ordinal) -lt 0) { Fail "the app was built without the web page template (web/$f)" }
}
$appText = $null
Pass "the app holds the web page template"

if (@(Logos-Shortcuts).Count -lt 1) { Fail "no Logos shortcut in the Start menu" }
Pass "Start-menu shortcut: $((Logos-Shortcuts | Select-Object -First 1).FullName)"

$entries = @(Uninstall-Entries)
if ($entries.Count -ne 1) { Fail "expected one 'Logos' entry in Add or remove programs, found $($entries.Count)" }
Pass "registered in Add or remove programs"

$progIds = @{}
foreach ($ext in @(".lga", ".lgs")) {
    $key = "Registry::HKEY_CLASSES_ROOT\$ext"
    if (-not (Test-Path $key)) { Fail "the file type $ext is not registered" }
    $progId = (Get-ItemProperty $key).'(default)'
    if (-not $progId) { Fail "the file type $ext has no program id" }
    $progIds[$ext] = $progId
    $open = "Registry::HKEY_CLASSES_ROOT\$progId\shell\open\command"
    if (-not (Test-Path $open)) { Fail "$ext ($progId) has no open command" }
    $cmd = (Get-ItemProperty $open).'(default)'
    if ($cmd -notlike "*$($exes[0].Name)*") { Fail "$ext opens with '$cmd', not the installed program" }
    Pass "$ext is registered ($progId): $cmd"
}

# ---- run it -----------------------------------------------------------------------------------
$out = Join-Path ([IO.Path]::GetTempPath()) "logos-run-out.txt"
$err = "$out.err"
$app = Start-Process -FilePath $exe -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
Start-Sleep -Seconds $LaunchSeconds
if ($app.HasExited) {
    Write-Host "stderr:"; Get-Content $err -ErrorAction SilentlyContinue | Select-Object -Last 30 | ForEach-Object { Write-Host "  $_" }
    Fail "the installed program exited within $LaunchSeconds s with code $($app.ExitCode)"
}
$title = (Get-Process -Id $app.Id).MainWindowTitle
Pass "the installed program is still running after $LaunchSeconds s (window title: '$title')"
Write-Host "stderr (first lines):"
Get-Content $err -ErrorAction SilentlyContinue | Select-Object -First 15 | ForEach-Object { Write-Host "  $_" }
Stop-InstalledLogos
Start-Sleep -Seconds 2

# ---- a double-clicked .lga reaches the program with its path ----------------------------------
$assocDir = Join-Path ([IO.Path]::GetTempPath()) "logos-assoc-test"
New-Item -ItemType Directory -Force $assocDir | Out-Null
$lga = Join-Path $assocDir "Test assignment.lga"
Set-Content -Path $lga -Value "not a real package" -Encoding ascii
Start-Process -FilePath $lga
$seen = Wait-Until {
    $found = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
        Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($InstallDir, [StringComparison]::OrdinalIgnoreCase) -and $_.CommandLine -like "*Test assignment.lga*" }
    [bool]$found
} 30
if (-not $seen) { Fail "opening a .lga from the shell did not start the installed program with the file's path" }
Pass "opening a .lga from the shell starts the installed program with the file's path"
Stop-InstalledLogos
Start-Sleep -Seconds 2

# ---- uninstall --------------------------------------------------------------------------------
# The NSIS uninstaller copies itself to a temporary folder and returns at once, so wait for the
# folder to go instead of for the process.
Start-Process -FilePath (Join-Path $InstallDir "uninstall.exe") -ArgumentList "/S" -Wait | Out-Null
$gone = Wait-Until { -not (Test-Path $InstallDir) } 120
if (-not $gone) {
    Write-Host "Left behind:"
    Get-ChildItem $InstallDir -Recurse -Force -ErrorAction SilentlyContinue | Select-Object -First 30 | ForEach-Object { Write-Host "  $($_.FullName)" }
    Fail "the install folder is still there after the uninstaller ran"
}
Pass "uninstall removed the install folder"

$null = Wait-Until { @(Logos-Shortcuts).Count -eq 0 } 15
if (@(Logos-Shortcuts).Count -ne 0) { Fail "the Start-menu shortcut is still there: $((Logos-Shortcuts).FullName -join ', ')" }
Pass "uninstall removed the Start-menu shortcut"

if (@(Uninstall-Entries).Count -ne 0) { Fail "the Add or remove programs entry is still there" }
Pass "uninstall removed the Add or remove programs entry"

# The NSIS uninstaller puts back what the extension opened with before (nothing, here) and deletes the
# program id, so the extension's key may stay with an empty default: what must be gone is the program
# id and any pointer to it.
foreach ($ext in @(".lga", ".lgs")) {
    $progId = $progIds[$ext]
    if (Test-Path "Registry::HKEY_CLASSES_ROOT\$progId") { Fail "the program id $progId ($ext) is still registered after uninstall" }
    $key = "Registry::HKEY_CLASSES_ROOT\$ext"
    if (Test-Path $key) {
        $left = (Get-ItemProperty $key).'(default)'
        if ($left -eq $progId) { Fail "$ext still opens with $progId after uninstall" }
    }
}
Pass "uninstall removed the .lga and .lgs registrations (program ids gone, nothing points at Logos)"

# ---- the optional components, by their silent switches ---------------------------------------
# /CLI=0 leaves the logos command out; /PATH=1 adds the install folder to the user's PATH (the
# uninstaller takes it out again, and leaves a PATH it never changed alone).
$v1 = "$InstallDir-nocli"
Install-To $v1 @("/CLI=0")
if (Test-Path (Join-Path $v1 "logos.exe")) { Fail "/CLI=0 still installed logos.exe" }
if (-not (Get-ChildItem $v1 -Filter "logos-app.exe")) { Fail "/CLI=0 left out the app" }
Pass "/CLI=0 installs the app without the logos command"
Uninstall-From $v1
Pass "that install uninstalled cleanly"

$v2 = "$InstallDir-nocli-path"
Install-To $v2 @("/CLI=0", "/PATH=1")
if (Test-Path (Join-Path $v2 "logos.exe")) { Fail "/CLI=0 /PATH=1 still installed logos.exe" }
if ((User-Path).Raw -ne $pathBefore.Raw) { Fail "/PATH=1 without the command changed the user's PATH" }
Pass "/PATH=1 without the command leaves the PATH alone"
Uninstall-From $v2

$v3 = "$InstallDir-path"
Install-To $v3 @("/PATH=1")
if (-not (Test-Path (Join-Path $v3 "logos.exe"))) { Fail "/PATH=1 install has no logos.exe" }
$during = User-Path
if (-not (Has-Entry $during $v3)) { Fail "/PATH=1 did not put $v3 in the user's PATH: $($during.Raw)" }
if ($during.Kind -ne "ExpandString") { Fail "the PATH is stored as $($during.Kind), expected ExpandString" }
foreach ($e in $pathBefore.Entries) {
    if (-not (Has-Entry $during $e)) { Fail "/PATH=1 dropped the PATH entry $e" }
}
Pass "/PATH=1 put the install folder in the user's PATH and kept its $($pathBefore.Entries.Count) entries"
# A new process with that PATH finds the command by name
$found = (cmd /c "set PATH=$([Environment]::ExpandEnvironmentVariables($during.Raw))&& logos --version" 2>&1 | Out-String).Trim()
if ($found -notmatch "^logos $VerRe \(") { Fail "logos by name, with the new PATH, printed '$found'" }
Pass "a new terminal finds logos by name: $found"
Uninstall-From $v3
$after = User-Path
if (Has-Entry $after $v3) { Fail "the uninstaller left the install folder in the user's PATH" }
if (($after.Entries -join ";") -ne ($pathBefore.Entries -join ";")) { Fail "the PATH after uninstall differs from before: '$($after.Raw)'" }
Pass "uninstall took the install folder out of the PATH and left the rest as it was"

Write-Host "All install-test checks passed."
Finish 0
