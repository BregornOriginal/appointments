#requires -Version 7.2

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$root = Split-Path -Parent $PSScriptRoot
$compose = Join-Path $root 'infra/keycloak/compose.yaml'
$project = "bookflow-m21c-$([guid]::NewGuid().ToString('N').Substring(0, 8))"

$env:COMPOSE_PROJECT_NAME = $project
$env:KEYCLOAK_BOOTSTRAP_ADMIN_USERNAME = Read-Host 'Local Keycloak admin username'
$env:KEYCLOAK_BOOTSTRAP_ADMIN_PASSWORD = Read-Host 'Local Keycloak admin password' -AsSecureString |
    ConvertFrom-SecureString -AsPlainText

function ConvertTo-Base64Url([byte[]]$Bytes) {
    return [Convert]::ToBase64String($Bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')
}

function Invoke-Compose([string[]]$Arguments) {
    & docker compose -f $compose -p $project @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "docker compose failed: $($Arguments -join ' ')"
    }
}

function Assert-Status([string]$Uri, [hashtable]$Headers, [int]$ExpectedStatus) {
    try {
        $actualStatus = (Invoke-WebRequest -Uri $Uri -Headers $Headers -UseBasicParsing).StatusCode
    } catch {
        $actualStatus = [int]$_.Exception.Response.StatusCode.value__
    }

    if ($actualStatus -ne $ExpectedStatus) {
        throw "Expected HTTP $ExpectedStatus, got $actualStatus from $Uri"
    }
}

$listener = $null

try {
    $verifierBytes = [byte[]]::new(32)
    [Security.Cryptography.RandomNumberGenerator]::Fill($verifierBytes)
    $verifier = ConvertTo-Base64Url $verifierBytes

    $challengeBytes = [Security.Cryptography.SHA256]::HashData(
        [Text.Encoding]::ASCII.GetBytes($verifier)
    )
    $challenge = ConvertTo-Base64Url $challengeBytes

    $stateBytes = [byte[]]::new(32)
    [Security.Cryptography.RandomNumberGenerator]::Fill($stateBytes)
    $state = ConvertTo-Base64Url $stateBytes

    $listener = [Net.HttpListener]::new()
    $listener.Prefixes.Add('http://127.0.0.1:18081/callback/')
    $listener.Start()

    Invoke-Compose @('up', '-d', '--build')

    $deadline = (Get-Date).AddMinutes(3)
    do {
        Start-Sleep -Seconds 3
        try {
            $health = (Invoke-WebRequest http://127.0.0.1:18080/health -UseBasicParsing).StatusCode
        } catch {
            $health = 0
        }
    } while ($health -ne 200 -and (Get-Date) -lt $deadline)

    if ($health -ne 200) {
        throw 'BookFlow health timeout'
    }

    if (-not (Test-NetConnection 127.0.0.1 -Port 8180 -InformationLevel Quiet)) {
        throw 'Keycloak is not reachable from Windows'
    }

    $issuer = 'http://localhost:8180/realms/bookflow-local'
    $discovery = Invoke-RestMethod "$issuer/.well-known/openid-configuration"

    if ($discovery.issuer -cne $issuer) {
        throw 'Issuer mismatch'
    }

    $jwks = Invoke-RestMethod $discovery.jwks_uri

    if (@($jwks.keys).Count -lt 1) {
        throw 'JWKS unavailable'
    }

    $dockerDiscoveryJson = & docker compose -f $compose -p $project exec -T backend wget -qO- 'http://keycloak:8080/realms/bookflow-local/.well-known/openid-configuration'
    if ($LASTEXITCODE -ne 0) {
        throw 'Discovery is not reachable from the backend network'
    }
    $dockerDiscovery = $dockerDiscoveryJson | ConvertFrom-Json
    if ($dockerDiscovery.issuer -cne $issuer) {
        throw 'Issuer mismatch between Windows and Docker discovery'
    }
    & docker compose -f $compose -p $project exec -T backend wget -qO- $dockerDiscovery.jwks_uri | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw 'JWKS is not reachable from the backend network'
    }
    Write-Host 'PostgreSQL, Keycloak, realm, hostname, discovery and JWKS: PASS'

    $clinic = '11111111-1111-1111-1111-111111111111'
    $professional = '22222222-2222-2222-2222-222222222222'
    $service = '33333333-3333-3333-3333-333333333333'
    $schedule = '55555555-5555-5555-5555-555555555555'
    $sql = @"
BEGIN;
INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ('$clinic', 'smoke-clinic', 'Smoke Clinic', 'UTC', 'published');
INSERT INTO professionals (id, clinic_id, display_name, active) VALUES ('$professional', '$clinic', 'Smoke Professional', true);
INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents, active) VALUES ('$service', '$clinic', 'Smoke Service', 30, 100, true);
INSERT INTO professional_services (professional_id, clinic_id, service_id) VALUES ('$professional', '$clinic', '$service');
INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ('$schedule', '$professional', 4, '09:00', '17:00');
COMMIT;
"@
    $sql | & docker compose -f $compose -p $project exec -T database psql -v ON_ERROR_STOP=1 -U bookflow -d bookflow
    if ($LASTEXITCODE -ne 0) {
        throw 'Business fixture SQL failed'
    }
    $fixtureCheck = & docker compose -f $compose -p $project exec -T database psql -v ON_ERROR_STOP=1 -At -U bookflow -d bookflow -c "SELECT count(*) FROM clinics WHERE id='$clinic'; SELECT count(*) FROM professionals WHERE id='$professional' AND clinic_id='$clinic'; SELECT count(*) FROM services WHERE id='$service' AND clinic_id='$clinic'; SELECT count(*) FROM professional_services WHERE professional_id='$professional' AND service_id='$service'; SELECT count(*) FROM professional_schedules WHERE id='$schedule' AND professional_id='$professional' AND day_of_week=4 AND start_time='09:00' AND end_time='17:00';"
    if ($LASTEXITCODE -ne 0 -or @($fixtureCheck).Count -ne 5 -or @($fixtureCheck | Where-Object { $_ -ne '1' }).Count -ne 0) {
        throw 'Business fixture verification failed'
    }
    Write-Host 'Business fixtures and Thursday availability: PASS'

    $authorizationEndpoint = $discovery.authorization_endpoint
    $tokenEndpoint = $discovery.token_endpoint
    $redirectUri = 'http://127.0.0.1:18081/callback/'
    $encodedRedirectUri = [uri]::EscapeDataString($redirectUri)
    $authorizationUrl = "$authorizationEndpoint`?client_id=bookflow-web&redirect_uri=$encodedRedirectUri&response_type=code&scope=openid&code_challenge=$challenge&code_challenge_method=S256&state=$state"

    Start-Process $authorizationUrl
    Write-Host 'Authenticate patient in browser; callback timeout is 5 minutes'

    $callbackTask = $listener.GetContextAsync()
    if (-not $callbackTask.Wait(300000)) {
        throw 'OAuth callback timeout'
    }

    $callback = $callbackTask.Result
    if ($callback.Request.QueryString['state'] -cne $state) {
        throw 'State mismatch'
    }

    $authorizationCode = $callback.Request.QueryString['code']
    if ([string]::IsNullOrWhiteSpace($authorizationCode)) {
        throw 'Authorization code missing'
    }

    $message = [Text.Encoding]::UTF8.GetBytes('Authentication received. Close this window.')
    $callback.Response.OutputStream.Write($message, 0, $message.Length)
    $callback.Response.Close()

    $tokens = Invoke-RestMethod $tokenEndpoint -Method Post -ContentType 'application/x-www-form-urlencoded' -Body @{
        grant_type    = 'authorization_code'
        client_id     = 'bookflow-web'
        redirect_uri  = $redirectUri
        code          = $authorizationCode
        code_verifier = $verifier
    }

    if ([string]::IsNullOrWhiteSpace($tokens.access_token) -or
        [string]::IsNullOrWhiteSpace($tokens.id_token)) {
        throw 'Token response incomplete'
    }

    $payload = $tokens.access_token.Split('.')[1].Replace('-', '+').Replace('_', '/')
    while ($payload.Length % 4) {
        $payload += '='
    }
    $claims = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($payload)) | ConvertFrom-Json

    if ($claims.iss -cne $issuer) {
        throw 'Token issuer mismatch'
    }
    if (@($claims.aud) -cnotcontains 'bookflow-api') {
        throw 'Token audience mismatch'
    }
    Write-Host 'Authorization Code + PKCE and token claims: PASS'

    $patient = '44444444-4444-4444-4444-444444444444'
    $identitySql = @"
BEGIN;
INSERT INTO users(id, external_subject) VALUES ('$patient', '$($claims.sub)');
INSERT INTO user_auth_identities(issuer, subject, user_id) VALUES ('$issuer', '$($claims.sub)', '$patient');
COMMIT;
"@
    $identitySql | & docker compose -f $compose -p $project exec -T database psql -v ON_ERROR_STOP=1 -U bookflow -d bookflow
    if ($LASTEXITCODE -ne 0) {
        throw 'Identity fixture SQL failed'
    }

    $accessHeaders = @{ Authorization = "Bearer $($tokens.access_token)" }
    Assert-Status 'http://127.0.0.1:18080/api/v1/clinics' @{} 200
    Assert-Status "http://127.0.0.1:18080/api/v1/clinics/smoke-clinic/availability?professional_id=$professional&service_id=$service&date=2027-01-07" @{} 200
    Assert-Status 'http://127.0.0.1:18080/api/v1/appointments' $accessHeaders 200

    $bookingBody = @{
        clinic_id      = $clinic
        professional_id = $professional
        service_id     = $service
        starts_at      = '2027-01-07T14:00:00Z'
    } | ConvertTo-Json
    $booking = Invoke-WebRequest http://127.0.0.1:18080/api/v1/appointments -Method Post -Headers $accessHeaders -ContentType 'application/json' -Body $bookingBody -UseBasicParsing
    if ($booking.StatusCode -ne 201) {
        throw 'Booking failed'
    }

    $hsHeader = ConvertTo-Base64Url ([Text.Encoding]::UTF8.GetBytes('{"alg":"HS256","typ":"JWT"}'))
    $hsPayload = ConvertTo-Base64Url ([Text.Encoding]::UTF8.GetBytes((@{
        sub = $claims.sub
        iss = $issuer
        aud = 'bookflow-api'
        exp = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 300
        typ = 'Bearer'
    } | ConvertTo-Json -Compress)))
    $hmac = [Security.Cryptography.HMACSHA256]::new([Text.Encoding]::UTF8.GetBytes('smoke-only-not-a-runtime-secret'))
    $hsInput = "$hsHeader.$hsPayload"
    $hsToken = "$hsInput.$(ConvertTo-Base64Url ($hmac.ComputeHash([Text.Encoding]::UTF8.GetBytes($hsInput))))"
    Assert-Status 'http://127.0.0.1:18080/api/v1/appointments' @{ Authorization = "Bearer $hsToken" } 401
    Assert-Status 'http://127.0.0.1:18080/api/v1/appointments' @{ Authorization = "Bearer $($tokens.id_token)" } 401

    & docker compose -f $compose -p $project exec -T database psql -v ON_ERROR_STOP=1 -U bookflow -d bookflow -c "DELETE FROM user_auth_identities WHERE subject='$($claims.sub)'"
    if ($LASTEXITCODE -ne 0) {
        throw 'Fixture cleanup failed'
    }
    Assert-Status 'http://127.0.0.1:18080/api/v1/appointments' $accessHeaders 403
    Write-Host 'PASS: catalog 200, linked 200, booking 201, HS256 401, ID token 401, unlinked 403'
} catch {
    Write-Host 'Smoke setup failed; diagnostic state before cleanup:' -ForegroundColor Yellow
    & docker compose -f $compose -p $project ps -a
    & docker compose -f $compose -p $project logs --no-color --tail 200 keycloak backend
    throw
} finally {
    if ($listener) {
        $listener.Stop()
        $listener.Close()
    }
    try {
        & docker compose -f $compose -p $project down -v --remove-orphans | Out-Null
    } finally {
        Remove-Item Env:KEYCLOAK_BOOTSTRAP_ADMIN_USERNAME -ErrorAction SilentlyContinue
        Remove-Item Env:KEYCLOAK_BOOTSTRAP_ADMIN_PASSWORD -ErrorAction SilentlyContinue
    }
}
