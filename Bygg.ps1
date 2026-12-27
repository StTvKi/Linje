[CmdletBinding()]
param([switch]$Eksempler, [switch]$Starttest, [ValidateSet('Linje Writer','Linje Solve','Linje Binder','Linje Layout','Both','All')][string]$Product = 'All')
if ($Product -in @('All','Both')) {
    $products = @('Linje Writer','Linje Solve')
    if ($Product -eq 'All') { $products += @('Linje Binder','Linje Layout') }
    foreach ($name in $products) {
        & $PSCommandPath -Product $name -Eksempler:$Eksempler -Starttest:$Starttest
    }
    return
}
$package = $Product.ToLowerInvariant().Replace(' ', '-')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$target = 'x86_64-pc-windows-msvc'
$manifest = Join-Path $PSScriptRoot 'Cargo.toml'
$env:CARGO_TARGET_DIR = Join-Path $PSScriptRoot 'target'
$env:CARGO_BUILD_BUILD_DIR = $env:CARGO_TARGET_DIR
# Give the release helper an explicit prefix for Cargo dependency paths.
if (-not $env:CARGO_HOME) {
    $env:CARGO_HOME = Join-Path $env:USERPROFILE '.cargo'
}
$dist = Join-Path $PSScriptRoot 'dist\windows'

function Invoke-Checked {
    param([string]$Program, [string[]]$Arguments)
    Write-Host ">> $Program $Arguments"
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program stoppet med feilkode $LASTEXITCODE." }
}

function Get-RustLicenseFiles {
    param([string]$CopyrightFile, [string]$LicenseDirectory)
    # Read the same files that will be packaged. Test-Path alone cannot
    # distinguish a missing file from an inaccessible one.
    $path = $LicenseDirectory
    try {
        $files = [IO.Directory]::GetFiles($path, '*', [IO.SearchOption]::AllDirectories)
        foreach ($path in (@($CopyrightFile) + $files)) {
            $handle = [IO.File]::OpenRead($path)
            try {
                if ($handle.ReadByte() -eq -1) { throw "Tom lisensfil: $path" }
            } finally {
                $handle.Dispose()
            }
        }
    } catch [System.UnauthorizedAccessException], [System.Security.SecurityException] {
        throw "Tilgang nektet til $path. Kontroller lesetilgang med samme brukerkonto i et vanlig PowerShell-vindu. Se BUILD.md. $($_.Exception.Message)"
    } catch [IO.DirectoryNotFoundException], [IO.FileNotFoundException] {
        if ($path -eq $CopyrightFile) {
            throw "Rust-dokumentasjon mangler: $path. Kontroller Rust-installasjonen og rustc."
        }
        throw "Rust-lisens mangler: $path. Kontroller rustc og reparer Rust-installasjonen."
    }
    if (!$files.Length) { throw "Tom lisensmappe: $LicenseDirectory. Kontroller Rust-installasjonen." }
    return $files
}

$noticeTool = $null
$releaseTool = $null
Push-Location -LiteralPath $PSScriptRoot
try {
    if (-not [Environment]::Is64BitOperatingSystem) { throw 'Linje krever 64-bit Windows.' }
    if (-not (Get-Command rustup.exe -ErrorAction SilentlyContinue)) {
        throw 'Installer Rust med rustup fra https://rustup.rs og start et nytt terminalvindu.'
    }
    $env:RUSTUP_TOOLCHAIN = "stable-$target"
    $installed = & rustup.exe toolchain list
    if (-not ($installed -match '^stable-x86_64-pc-windows-msvc\b')) {
        Invoke-Checked rustup.exe @('toolchain','install',$env:RUSTUP_TOOLCHAIN,'--profile','default')
    }
    $components = & rustup.exe component list --installed
    foreach ($part in @('rustfmt','clippy','rust-docs')) {
        if (-not ($components -match "^$part-")) {
            Invoke-Checked rustup.exe @('component','add',$part)
        }
    }
    Invoke-Checked rustc.exe @('-Vv')
    $sysroot = & rustc.exe --print sysroot
    if ($LASTEXITCODE -ne 0) { throw 'Kunne ikke finne Rust-installasjonen.' }
    $docs = Join-Path $sysroot 'share\doc\rust'
    $copyright = Join-Path $docs 'COPYRIGHT-library.html'
    $licenses = Join-Path $docs 'licenses'
    $files = @(Get-RustLicenseFiles $copyright $licenses)
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $vswhere) {
        $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if (-not $vs) { throw 'Installer Desktop development with C++ med MSVC x64 og Windows SDK.' }
    }
    $common = @('--locked','--manifest-path',$manifest,'--target',$target)
    Invoke-Checked cargo.exe @('fmt','-p',$package,'-p','ark-desktop','-p','ark-core','--check')
    Invoke-Checked rustfmt.exe @('--edition','2024','--check','packaging/notices.rs','packaging/release.rs')
    try {
        Invoke-Checked cargo.exe (@('fetch') + $common)
    } catch {
        Write-Host 'Cargo kunne ikke hente avhengighetene. Ved tilkoblingsfeil, sjekk nettverk og tilgang til index.crates.io og static.crates.io. Start BYGG.cmd igjen.' -ForegroundColor Yellow
        throw
    }
    $all = $common + @('-p',$package,'-p','ark-desktop','-p','ark-core','--all-features')
    Invoke-Checked cargo.exe (@('clippy') + $all + @('--all-targets','--','-D','warnings'))
    Invoke-Checked cargo.exe (@('test') + $all)
    if ($Product -eq 'Linje Binder') {
        Invoke-Checked cargo.exe (@('test') + $common + @('-p',$package,'--all-features','language_and_date_formats','--','--ignored'))
    }
    $releaseTool = Join-Path $env:CARGO_TARGET_DIR ("release-" + [Guid]::NewGuid().ToString('N') + ".exe")
    Invoke-Checked rustc.exe @('--edition=2024','-O','packaging/release.rs','-o',$releaseTool)
    Invoke-Checked $releaseTool @('build',$sysroot,$target,'--manifest-path',$manifest,'--target',$target,'-p',$package)
    $noticeTool = Join-Path $env:CARGO_TARGET_DIR ("notices-" + [Guid]::NewGuid().ToString('N') + ".exe")
    Invoke-Checked rustc.exe @('--edition=2024','packaging/notices.rs','-o',$noticeTool)
    $null = New-Item -ItemType Directory -Path $dist -Force
    if ($Eksempler) {
        $env:ARK_STYLE_SAMPLES = Join-Path $dist 'Kontroll\Stiler'
        $env:ARK_FONT_SAMPLES = Join-Path $dist 'Kontroll\Skrifter'
        $env:ARK_TALL_SAMPLES = Join-Path $dist 'Kontroll\Linje Solve'
        if ($Product -eq 'Linje Solve') {
            Invoke-Checked cargo.exe (@('test') + $common + @('-p',$package,'styles_render_with_and_without_formulas'))
        } elseif ($Product -eq 'Linje Binder') {
            $env:ARK_STUDIO_SAMPLES = Join-Path $dist 'Kontroll\Binder'
            Invoke-Checked cargo.exe (@('test') + $common + @('-p',$package,'sample_documents_render_and_publish'))
        } elseif ($Product -eq 'Linje Layout') {
            $samples = Join-Path $dist 'Kontroll\Linje Layout'
            New-Item -ItemType Directory -Path $samples -Force | Out-Null
            $sample = Join-Path $samples "Tour-$([Guid]::NewGuid()).pdf"
            $folio = Join-Path $env:CARGO_TARGET_DIR "$target\release\linje-layout.exe"
            $process = Start-Process -FilePath $folio -ArgumentList @('--pdf','"Linje Layout\examples\Tour.layout"',('"' + $sample + '"')) -Wait -PassThru
            if ($process.ExitCode -ne 0 -or !(Test-Path -LiteralPath $sample) -or !(Get-Item -LiteralPath $sample).Length) { throw 'Linje Layout PDF mangler.' }
        } else {
            foreach ($test in @('export_style_samples','export_font_samples')) {
                Invoke-Checked cargo.exe (@('test') + $common + @('-p','ark-desktop',$test,'--','--ignored'))
            }
        }
    }
    $appManifest = Join-Path $PSScriptRoot "$Product\Cargo.toml"
    $exe = Join-Path $env:CARGO_TARGET_DIR "$target\release\$package.exe"
    $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($exe)
    $version = $info.ProductVersion
    $expected = (Select-String -LiteralPath $appManifest -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
    if ($info.ProductName -ne $Product) { throw "Feil produktnavn i $exe" }
    if ($info.FileVersion -ne $expected -or $version -ne $expected) { throw "Uventet versjonsressurs. Fant '$version', ventet '$expected'." }
    $pe = [IO.File]::ReadAllBytes($exe)
    $header = [BitConverter]::ToInt32($pe,60)
    if ([BitConverter]::ToUInt16($pe,$header+4) -ne 0x8664 -or [BitConverter]::ToUInt16($pe,$header+92) -ne 2) {
        throw 'Programmet er ikke et Windows x64 GUI-program.'
    }
    $stage = Join-Path $env:CARGO_TARGET_DIR ('.bygg-' + [Guid]::NewGuid().ToString('N'))
    $app = Join-Path $stage $Product
    $null = New-Item -ItemType Directory -Path $app -Force
    $binary = Join-Path $app "$Product.exe"
    Copy-Item -LiteralPath $exe -Destination $binary
    Copy-Item -LiteralPath 'LICENSE' -Destination $app
    Invoke-Checked $noticeTool @($Product,$target,(Join-Path $app 'THIRD-PARTY.txt'))
    Copy-Item -LiteralPath $copyright -Destination (Join-Path $app 'Rust-Copyright.html')
    $licenseDest = Join-Path $app 'Rust-Licenses'
    foreach ($source in $files) {
        $copy = Join-Path $licenseDest $source.Substring($licenses.Length + 1)
        $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($copy))
        [IO.File]::Copy($source, $copy)
        if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
            throw "Feil ved kopiering av Rust-lisens $source"
        }
    }
    if ($Starttest) {
        $shot = Join-Path $stage "$Product.png"
        $arguments = @('--screenshot',('"' + $shot + '"'))
        if ($Product -eq 'Linje Solve') {
            $notebook = Join-Path $PSScriptRoot 'Linje Solve\examples\Studio.solve'
            $arguments += ('"' + $notebook + '"')
        }
        if ($Product -eq 'Linje Binder') {
            $examples = Join-Path $PSScriptRoot 'Linje Binder\examples'
            $arguments += ('"' + $examples + '"')
        }
        $process = Start-Process -FilePath $binary -ArgumentList $arguments -PassThru
        if (-not $process.WaitForExit(90000)) { throw "Oppstart av $Product brukte over 90 sekunder. Kontroller vinduet." }
        if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $shot)) { throw "Oppstart av $Product feilet." }
        $process.Dispose()
        Copy-Item -LiteralPath $shot -Destination $dist -Force
    }
    $name = "$Product-$version-windows-x64"
    $zip = Join-Path $stage "$name.zip"
    # Allow shared reads while Windows releases the startup test executable.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::CreateFromDirectory($app, $zip, [IO.Compression.CompressionLevel]::Optimal, $true)
    $check = Join-Path $stage 'kontroll'
    Expand-Archive -LiteralPath $zip -DestinationPath $check
    foreach ($file in (Get-ChildItem -LiteralPath $app -Recurse -File -Force)) {
        $copy = Join-Path $check $file.FullName.Substring($stage.Length+1)
        if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
            throw "Feil i ZIP-filen for $copy."
        }
    }
    Invoke-Checked $releaseTool @('check',$sysroot,(Join-Path $check "$Product\$Product.exe"))
    Move-Item -LiteralPath $zip -Destination (Join-Path $dist "$name.zip") -Force
    # Keep only the verified package in dist, even after a version change.
    $previous = Join-Path $env:CARGO_TARGET_DIR ("previous-" + [Guid]::NewGuid().ToString('N'))
    foreach ($item in (Get-ChildItem -LiteralPath $dist -File)) {
        if ($item.Name -ne "$name.zip" -and $item.Name -match ('^' + $Product + '-\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?-windows-x64( \d+| \(\d+\))?\.zip$')) {
            $null = New-Item -ItemType Directory -Path $previous -Force
            Move-Item -LiteralPath $item.FullName -Destination $previous
        }
    }
    Remove-Item -LiteralPath $stage -Recurse -Force
    Write-Host "Ferdig. Pakk ut ZIP-filen og start $Product.exe" -ForegroundColor Green
    Write-Host "Pakke i $dist\$name.zip"
} finally {
    foreach ($tool in @($noticeTool, $releaseTool)) {
        if (!$tool) { continue }
        Remove-Item -LiteralPath $tool -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath ([IO.Path]::ChangeExtension($tool, 'pdb')) -Force -ErrorAction SilentlyContinue
    }
    Pop-Location
}
