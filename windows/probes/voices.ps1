param([string]$Output, [string]$Sentence)

function Show-Voices {
    foreach ($category in 'Speech', 'Speech_OneCore') {
        $tokens = New-Object -ComObject SAPI.SpObjectTokenCategory
        $tokens.SetId("HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\$category\Voices", $false)
        foreach ($token in $tokens.EnumerateTokens()) {
            [pscustomobject]@{ Category = $category; Name = $token.GetDescription(); Language = $token.GetAttribute('Language'); Token = $token }
        }
    }
}

Show-Voices | Format-Table Category, Name, Language | Out-String | Write-Host
Get-WindowsCapability -Online -Name 'Language.*~ar-*' | Format-Table Name, State | Out-String | Write-Host
foreach ($capability in 'Language.Basic~~~ar-EG~0.0.1.0', 'Language.TextToSpeech~~~ar-EG~0.0.1.0') {
    $elapsed = Measure-Command { Add-WindowsCapability -Online -Name $capability | Out-String | Write-Host }
    Write-Host "$capability took $($elapsed.TotalSeconds) s"
}

$voices = @(Show-Voices)
$voices | Format-Table Category, Name, Language | Out-String | Write-Host
$arabic = $voices | Where-Object Language -Match '01$|C01' | Select-Object -First 1
if (-not $arabic) { throw 'No Arabic voice' }
$stream = New-Object -ComObject SAPI.SpFileStream
$stream.Format.Type = 18
$stream.Open($Output, 3, $false)
$voice = New-Object -ComObject SAPI.SpVoice
$voice.Voice = $arabic.Token
$voice.AudioOutputStream = $stream
[void]$voice.Speak($Sentence)
$stream.Close()
Get-Item $Output
