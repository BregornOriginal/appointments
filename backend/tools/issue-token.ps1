param(
  [Parameter(Mandatory=$true)][string]$Subject,
  [Parameter(Mandatory=$true)][string]$Secret,
  [Parameter(Mandatory=$true)][string]$Issuer,
  [Parameter(Mandatory=$true)][string]$Audience,
  [int]$TtlSeconds = 3600
)
$ErrorActionPreference = 'Stop'
function ConvertTo-Base64Url([byte[]]$Bytes) {
  [Convert]::ToBase64String($Bytes).TrimEnd('=').Replace('+','-').Replace('/','_')
}
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$header = ConvertTo-Base64Url([Text.Encoding]::UTF8.GetBytes('{"alg":"HS256","typ":"JWT"}'))
$payload = ConvertTo-Base64Url([Text.Encoding]::UTF8.GetBytes((@{sub=$Subject;iss=$Issuer;aud=$Audience;iat=$now;exp=($now + $TtlSeconds)} | ConvertTo-Json -Compress)))
$input = "$header.$payload"
$hmac = [Security.Cryptography.HMACSHA256]::new([Text.Encoding]::UTF8.GetBytes($Secret))
"$input.$(ConvertTo-Base64Url($hmac.ComputeHash([Text.Encoding]::UTF8.GetBytes($input))))"
