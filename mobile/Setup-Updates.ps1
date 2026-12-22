# Run once in Windows PowerShell as your normal Windows user after gh auth login.
# The certificate stays in the user's Windows certificate store. Back it up securely.
# Never paste the signing bundle into a chat, command line, or repository.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$repo = 'Deluxe0111/Monsta-Lights-Viewer'
$secret = 'MONSTA_ANDROID_SIGNING'
$branch = 'feat/android-port'
$label = 'Monsta Lights Android Update Signing v1'
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    throw 'Install GitHub CLI, run gh auth login and retry.'
}
$existing = gh api --paginate "repos/$repo/actions/secrets" --jq '.secrets[].name'
if ($LASTEXITCODE -ne 0) { throw 'Check GitHub CLI login and repository secret access.' }
if (@($existing) -contains $secret) { throw 'Signing is already configured. Refusing to replace the existing key.' }

$runs = gh run list --repo $repo --branch $branch --event push --limit 30 --json databaseId,workflowName,status,conclusion,headSha
if ($LASTEXITCODE -ne 0) { throw 'Cannot find Android builds.' }
$run = ($runs | ConvertFrom-Json) | Where-Object { $_.workflowName -eq 'Monsta Android' } | Select-Object -First 1
if (-not $run -or $run.conclusion -ne 'success') { throw 'Wait for the latest Android build to pass before setup.' }
Write-Host "Repository $repo | $branch | build $($run.databaseId) | $($run.headSha)"
$certs = @(Get-ChildItem -Path Cert:\CurrentUser\My | Where-Object { $_.FriendlyName -eq $label })
if ($certs.Count -gt 1) { throw 'More than one matching certificate. Check certmgr.msc.' }
if ($certs.Count -eq 0) {
    if ((Read-Host 'First time only. Type CREATE to generate a new update identity') -cne 'CREATE') { return }
    $cert = New-SelfSignedCertificate -Type Custom -Subject 'CN=Monsta Lights Android' -FriendlyName $label -CertStoreLocation Cert:\CurrentUser\My -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 -KeyUsage DigitalSignature -KeyExportPolicy Exportable -NotAfter (Get-Date).AddYears(30)
} else {
    $cert = $certs[0]
}
if (-not $cert.HasPrivateKey) { throw 'Restore the certificate and its private key from backup.' }
Write-Host "Windows certificate thumbprint $($cert.Thumbprint)"
if ((Read-Host 'Type UPLOAD to store this identity in GitHub Actions and rebuild') -cne 'UPLOAD') { return }
try {
    $pass = [Guid]::NewGuid().ToString('N') + [Guid]::NewGuid().ToString('N')
    $pfx = $cert.Export([System.Security.Cryptography.X509Certificates.X509ContentType]::Pfx, $pass)
    ($pass + ':' + [Convert]::ToBase64String($pfx)) | gh secret set $secret --repo $repo
    if ($LASTEXITCODE -ne 0) { throw 'Could not save the signing identity. Keep the Windows certificate and retry.' }
} finally {
    $pass = $null
    if ($pfx) { [Array]::Clear($pfx,0,$pfx.Length) }
}
Write-Host 'Signing configured. Keep this certificate and export a password-protected backup with certmgr.msc.'
gh run rerun $run.databaseId --repo $repo
if ($LASTEXITCODE -ne 0) { throw 'Signing is set. Re-run all jobs on the latest Monsta Android run manually.' }
Write-Host "Watch https://github.com/$repo/actions/runs/$($run.databaseId)"
Write-Host 'Only install Monsta-Lights-Update-arm64 for persistent updates.'
