param([Parameter(Mandatory=$true)][string]$Redist)

$ErrorActionPreference = "Stop"

try {
    $dll = Join-Path $env:WINDIR "System32\VCRUNTIME140_1.dll"
    $regPath = "HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64"

    $installed = Get-ItemProperty -Path $regPath -ErrorAction SilentlyContinue

    if ((Test-Path $dll) -and $installed -and $installed.Installed -eq 1) {
        Write-Host "VC++ x64 runtime already available."
        exit 0
    }

    $sig = Get-AuthenticodeSignature -LiteralPath $Redist

    if ($sig.Status -ne "Valid" -or
        $sig.SignerCertificate.Subject -notmatch "O=Microsoft Corporation") {
        Write-Error "Microsoft VC++ installer signature invalid."
        exit 20
    }

    if ($installed -and $installed.Installed -eq 1) {
        $arguments = "/repair /passive /norestart"
    }
    else {
        $arguments = "/install /passive /norestart"
    }

    Write-Host "Requesting administrator permission for Microsoft VC++..."

    $process = Start-Process -FilePath $Redist `
        -ArgumentList $arguments `
        -Verb RunAs -Wait -PassThru

    $code = [int]$process.ExitCode

    if ($code -eq 0 -or $code -eq 3010 -or $code -eq 1638) {
        if (Test-Path $dll) {
            if ($code -eq 3010) { exit 3010 }
            exit 0
        }

        Write-Error "VC++ installer finished, but required DLL is missing."
        exit 21
    }

    Write-Error "VC++ installer exit code: $code"
    exit 22
}
catch {
    Write-Error "VC++ prerequisite failed: $_"
    exit 23
}