$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
$installed=$env:ADALAR_PATH
$staged=$env:ADALAR_STAGE
function Test-AdalarPublisher {
    $blob=[Convert]::FromBase64String($env:ADALAR_PUBLIC)
    $key=[Security.Cryptography.CngKey]::Import($blob,[Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
    $verifier=[Security.Cryptography.ECDsaCng]::new($key)
    $sha=[Security.Cryptography.SHA256]::Create()
    $stream=[IO.File]::OpenRead($staged)
    try {
        $hash=$sha.ComputeHash($stream)
        if([BitConverter]::ToString($hash).Replace('-','') -ne $env:ADALAR_HASH){throw 'hash'}
        if(!$verifier.VerifyHash($hash,$signature)){throw 'signature'}
        $info=[Diagnostics.FileVersionInfo]::GetVersionInfo($staged)
        if($info.ProductName -ne 'Adalar' -or [version]$info.ProductVersion -ne [version]$env:ADALAR_VERSION){throw 'version'}
        if([version]$info.ProductVersion -le [version][Diagnostics.FileVersionInfo]::GetVersionInfo($installed).ProductVersion){throw 'rollback'}
    } finally {$stream.Dispose();$sha.Dispose();$verifier.Dispose();$key.Dispose()}
}
try {
    $web=[Net.WebClient]::new()
    try {
        $signature=[Convert]::FromBase64String($web.DownloadString($env:ADALAR_SOURCE+'.sig'))
        if($signature.Length -ne 64){throw 'signature'}
        $web.DownloadFile($env:ADALAR_SOURCE,$staged)
    } finally {$web.Dispose()}
    Test-AdalarPublisher
    $app=Get-Process -Id ([int]$env:ADALAR_PID) -ErrorAction Stop
    [Console]::WriteLine('verified')
    [Console]::Out.Flush()
    if(!$app.WaitForExit(20000)){throw 'timeout'}
    Start-Sleep -Milliseconds 1200
    $backup=$staged+'.previous'
    try {
        Test-AdalarPublisher
        [IO.File]::Replace($staged,$installed,$backup)
        try {
            Start-Process -FilePath $installed -WorkingDirectory ([IO.Path]::GetDirectoryName($installed)) -WindowStyle Hidden
        } catch {
            [IO.File]::Replace($backup,$installed,$staged)
            throw
        }
        if([IO.File]::Exists($backup)){[IO.File]::Delete($backup)}
    } catch {
        if([IO.File]::Exists($staged)){Start-Process -FilePath $installed -WindowStyle Hidden}
        throw
    }
} finally {
    if([IO.File]::Exists($staged)){[IO.File]::Delete($staged)}
}
