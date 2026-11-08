param(
    [ValidateSet('Static', 'Tests')]
    [string]$Phase = 'Static',
    [switch]$RefreshLock
)

$ErrorActionPreference = 'Stop'

# Mental model: finish the entire static pass before running the complete test pass.
function Invoke-Verification {
    if ($Phase -eq 'Static') {
        Invoke-StaticChecks
    } else {
        Invoke-AllTests
    }
}

function Invoke-StaticChecks {
    Invoke-Checked cargo @('+1.98.0-x86_64-pc-windows-gnu', 'fmt')
    Invoke-Checked cargo @('+1.98.0-x86_64-pc-windows-gnu', 'fmt', '--check')
    if ($RefreshLock) {
        Invoke-Checked cargo @('+1.98.0-x86_64-pc-windows-gnu', 'check')
    } else {
        Invoke-Checked cargo @('+1.98.0-x86_64-pc-windows-gnu', 'check', '--locked')
    }
    Invoke-Checked cargo @('+1.98.0-x86_64-pc-windows-gnu', 'clippy', '--locked', '--all-targets', '--', '-D', 'warnings')
    Invoke-Checked python @('-m', 'py_compile', 'tests/headless_smoke.py')
    Invoke-Checked node @('--check', 'tests/workflows-dom.js')
}

function Invoke-AllTests {
    Invoke-Checked cargo @('+1.98.0-x86_64-pc-windows-gnu', 'test', '--locked')
    Invoke-Checked node @('tests/dom.js')
    Invoke-Checked node @('tests/workflows-dom.js')
    Invoke-Checked python @('tests/headless_smoke.py', '--driver', 'var/tools/chromedriver-155.0.8059.84/chromedriver-win64/chromedriver.exe')
}

function Invoke-Checked {
    param(
        [string]$Executable,
        [string[]]$Arguments
    )

    & $Executable @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "Verification command failed: $Executable (exit $LASTEXITCODE)"
    }
}

Invoke-Verification
Write-Output "PASS: $Phase verification"
