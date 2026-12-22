$ErrorActionPreference = 'Stop'
$container = "bookflow-m7-t004-$([guid]::NewGuid().ToString('N'))"
$password = "T0045_$([guid]::NewGuid().ToString('N'))"
$marker = "t004-$([guid]::NewGuid().ToString('N'))"
$port = $null
try {
  docker run -d --pull=never --rm --name $container `
    --label bookflow.verification=m7-t004.5 `
    --label bookflow.verification-marker=$marker `
    --network bridge --publish '127.0.0.1::5432' `
    -e POSTGRES_PASSWORD=$password postgres:17 | Out-Null
  for ($i = 0; $i -lt 30; $i++) {
    $published = docker port $container 5432/tcp 2>$null
    if ($published -match ':(\d+)$') { $port = $Matches[1] }
    if ($port) { break }
    Start-Sleep -Milliseconds 200
  }
  if (-not $port) { throw 'No dynamic PostgreSQL port was assigned' }
  for ($i = 0; $i -lt 60; $i++) {
    docker exec $container pg_isready -U postgres -h 127.0.0.1 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0) { break }
    Start-Sleep -Milliseconds 250
  }
  if ($LASTEXITCODE -ne 0) { throw 'PostgreSQL did not become ready' }
  docker exec $container psql -h 127.0.0.1 -U postgres -d postgres -v ON_ERROR_STOP=1 -c "CREATE TABLE t004_verification_marker(marker text primary key, server_version_num text not null); INSERT INTO t004_verification_marker VALUES ('$marker', current_setting('server_version_num'));" | Out-Null
  if ($LASTEXITCODE -ne 0) { throw 'Marker initialization failed' }
  $env:TEST_DATABASE_URL = "postgres://postgres:$password@127.0.0.1:$port/postgres"
  $env:T004_EXPECTED_PORT = $port
  $env:T004_EXPECTED_MARKER = $marker
  wsl.exe -d Debian -- bash -lc "cd /mnt/d/curso_Ingenieria_de_Software_con_IA_y_Coding_Agents/projects/appointments/backend && export TEST_DATABASE_URL='$env:TEST_DATABASE_URL' T004_EXPECTED_PORT='$port' T004_EXPECTED_MARKER='$marker' CARGO_TARGET_DIR=/home/marcelo/.cache/cargo-target/bookflow-t004-recovery && rustup run 1.88.0 cargo test --offline --locked --test geographic_directory_migrations -- --test-threads=1"
  if ($LASTEXITCODE -ne 0) { throw "Integration suite failed with exit code $LASTEXITCODE" }
  wsl.exe -d Debian -- bash -lc "cd /mnt/d/curso_Ingenieria_de_Software_con_IA_y_Coding_Agents/projects/appointments/backend && export TEST_DATABASE_URL='$env:TEST_DATABASE_URL' T004_EXPECTED_PORT='$port' T004_EXPECTED_MARKER='$marker' CARGO_TARGET_DIR=/home/marcelo/.cache/cargo-target/bookflow-t004-recovery && rustup run 1.88.0 cargo test --offline --locked --lib"
  if ($LASTEXITCODE -ne 0) { throw "Library suite failed with exit code $LASTEXITCODE" }
}
finally {
  docker rm -f $container 2>$null | Out-Null
  $cleanupExit = $LASTEXITCODE
  if ($cleanupExit -ne 0) { throw "Disposable container cleanup failed with exit code $cleanupExit" }
  $previousErrorAction = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  docker inspect $container 2>$null | Out-Null
  $ErrorActionPreference = $previousErrorAction
  if ($LASTEXITCODE -eq 0) { throw 'Disposable container still exists after cleanup' }
  Remove-Item Env:TEST_DATABASE_URL -ErrorAction SilentlyContinue
  Remove-Item Env:T004_EXPECTED_PORT -ErrorAction SilentlyContinue
  Remove-Item Env:T004_EXPECTED_MARKER -ErrorAction SilentlyContinue
}
