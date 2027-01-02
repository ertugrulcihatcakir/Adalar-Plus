param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference='Stop'
$path=(Resolve-Path -LiteralPath $Exe).Path
$key=[Security.Cryptography.CngKey]::Open('Adalar-Plus.Release.2027')
try {
    $public=[Convert]::ToBase64String($key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob))
    if($public -cne (Get-Content "$PSScriptRoot\src\release.pub" -Raw).Trim()){throw 'Unexpected signing key'}
    $signer=[Security.Cryptography.ECDsaCng]::new($key)
    $sha=[Security.Cryptography.SHA256]::Create()
    $hash=$sha.ComputeHash([IO.File]::ReadAllBytes($path))
    $sig=$signer.SignHash($hash)
    if(!$signer.VerifyHash($hash,$sig)){throw 'Invalid signature'}
    [IO.File]::WriteAllText("$path.sig",[Convert]::ToBase64String($sig))
    Get-FileHash $path -Algorithm SHA256
} finally {
    if($sha){$sha.Dispose()}
    if($signer){$signer.Dispose()}
    $key.Dispose()
}
