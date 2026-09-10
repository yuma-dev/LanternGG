# Read-only, explicit live test. Saves only an allowlisted, anonymized gameplay fixture.
$ErrorActionPreference = 'Stop'
$installs = Get-Content (Join-Path $env:ProgramData 'Riot Games/RiotClientInstalls.json') -Raw | ConvertFrom-Json
$lock = $null
foreach ($entry in $installs.associated_client.PSObject.Properties) {
    $candidate = Join-Path $entry.Name 'lockfile'
    if (!(Test-Path (Join-Path $entry.Name 'LeagueClient.exe')) -or !(Test-Path $candidate)) { continue }
    $parts = (Get-Content -LiteralPath $candidate -Raw).Trim().Split(':')
    if (Get-Process -Id ([int]$parts[1]) -ErrorAction SilentlyContinue) { $lock = $parts; break }
}
if (!$lock) { throw 'Running League client not found' }
$basic = 'Basic ' + [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes('riot:' + $lock[3]))
$base = 'https://127.0.0.1:' + $lock[2]
function Read-Lcu($path) { Invoke-RestMethod ($base + $path) -Headers @{Authorization=$basic} -SkipCertificateCheck -TimeoutSec 10 }
$own = Read-Lcu '/lol-summoner/v1/current-summoner'
$flow = Read-Lcu '/lol-gameflow/v1/session'
$other = @($flow.gameData.teamOne + $flow.gameData.teamTwo) | Where-Object puuid -NE $own.puuid | Select-Object -First 1
if (!$other) { throw 'A visible other player is required' }
$region = Read-Lcu '/riotclient/region-locale'
if ($region.region -ne 'EUW') { throw 'Only EUW is validated' }
$token = Read-Lcu '/entitlements/v1/token'
$aliases = @{}
$fixtures = @()
foreach ($target in @($own,$other)) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $page = Invoke-RestMethod ('https://euc1-red.pp.sgp.pvp.net/match-history-query/v1/products/lol/player/'+$target.puuid+'/SUMMARY?startIndex=0&count=20&tag=q_2400') -Headers @{Authorization=('Bearer '+$token.accessToken)} -TimeoutSec 20
    if ($page.games.Count -ne 20) { throw 'Expected 20 first-page matches' }
    $g = $page.games[0].json
    $p = $g.participants | Where-Object puuid -EQ $target.puuid
    $lcuHistory = Read-Lcu ('/lol-match-history/v1/products/lol/'+$target.puuid+'/matches?begIndex=0&endIndex=19')
    $lcuGame = $lcuHistory.games.games | Where-Object gameId -EQ $g.gameId | Select-Object -First 1
    if (!$lcuGame) { throw 'SGP latest match absent from LCU history' }
    $lcuParticipant = $lcuGame.participants | Where-Object championId -EQ $p.championId | Select-Object -First 1
    foreach ($field in @('kills','deaths','assists','win','totalDamageDealtToChampions')) {
        if ($lcuParticipant.stats.$field -ne $p.$field) { throw "LCU/SGP mismatch: $field" }
    }
    $copy = $g | Select-Object gameId,platformId,queueId,gameMode,gameCreation,gameStartTimestamp,gameEndTimestamp,gameDuration,gameVersion,endOfGameResult,participants
    $copy.gameId = 123456000 + $fixtures.Count
    $copy.participants = @($g.participants | ForEach-Object {
        if (!$aliases.ContainsKey($_.puuid)) { $aliases[$_.puuid] = 'fixture-player-' + $aliases.Count }
        $row = $_ | Select-Object puuid,riotIdGameName,riotIdTagline,participantId,teamId,playerSubteamId,championId,championName,win,kills,deaths,assists,totalDamageDealtToChampions,goldEarned,totalHealsOnTeammates,totalDamageShieldedOnTeammates,gameEndedInEarlySurrender,item0,item1,item2,item3,item4,item5,item6,playerAugment1,playerAugment2,playerAugment3,playerAugment4,playerAugment5,playerAugment6
        $row.puuid = $aliases[$_.puuid]; $row.riotIdGameName = $row.puuid; $row.riotIdTagline = 'TEST'
        $row
    })
    $fixtures += @{target=$aliases[$target.puuid];games=@(@{json=$copy});isSelf=($target.puuid -eq $own.puuid);lcuParity=$true}
    [PSCustomObject]@{Self=($target.puuid -eq $own.puuid);Games=$page.games.Count;Participants=$g.participants.Count;LcuParity=$true;LatencyMs=$watch.ElapsedMilliseconds} | ConvertTo-Json -Compress
}
$fixturePath = Join-Path $PSScriptRoot 'sgp-live-sanitized.json'
@{capturedAt=(Get-Date).ToUniversalTime().ToString('o');note='Live EUW SGP field projection; identities and game IDs replaced; no credentials';samples=$fixtures} | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $fixturePath
