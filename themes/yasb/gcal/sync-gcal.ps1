param(
  [string]$ConfigPath = (Join-Path $PSScriptRoot 'config.json'),
  [string]$OutPath = (Join-Path $PSScriptRoot 'events.json'),
  [string]$RichOutPath = (Join-Path $PSScriptRoot 'events_rich.json')
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path $ConfigPath)) {
  Write-Error "Missing config: $ConfigPath. Copy config.json.example to config.json and set ical_url to your Google Calendar secret iCal URL."
}

$cfg = Get-Content $ConfigPath -Raw | ConvertFrom-Json
$url = [string]$cfg.ical_url
if (-not $url -or $url -notmatch '^https?://') {
  Write-Error "config.json must contain a valid https:// ical_url (Google Calendar: Settings > your calendar > Integrate calendar > Secret address in iCal format)."
}

$resp = Invoke-WebRequest -Uri $url -UseBasicParsing -Headers @{ 'User-Agent' = 'yasb-gcal-sync/1.0' }
$ics = [string]$resp.Content
$ics = $ics -replace "`r`n[ `t]", ''
$ics = $ics -replace "`n[ `t]", ''
$lines = $ics -split "`r?`n"

function Parse-IcsDate([string]$raw) {
  if (-not $raw) { return $null }
  $v = $raw.Trim()
  if ($v -match '^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})') {
    $y=[int]$Matches[1]; $m=[int]$Matches[2]; $d=[int]$Matches[3]; $hh=[int]$Matches[4]; $mm=[int]$Matches[5]
    $kind = if ($v.EndsWith('Z')) { [DateTimeKind]::Utc } else { [DateTimeKind]::Local }
    $dt = [DateTime]::new($y,$m,$d,$hh,$mm,0,$kind)
    if ($kind -eq [DateTimeKind]::Utc) { $dt = $dt.ToLocalTime() }
    return [pscustomobject]@{ Date = $dt.Date; Time = $dt.ToString('HH:mm'); HasTime = $true }
  }
  if ($v -match '^(\d{4})(\d{2})(\d{2})') {
    $y=[int]$Matches[1]; $m=[int]$Matches[2]; $d=[int]$Matches[3]
    return [pscustomobject]@{ Date = [DateTime]::new($y,$m,$d); Time = $null; HasTime = $false }
  }
  return $null
}
function Unescape-IcsText([string]$s) { if (-not $s) { return '' } return ($s -replace '\\n', ' ' -replace '\\,', ',' -replace '\\;', ';' -replace '\\\\', '\').Trim() }
function Extract-MeetUrl([string]$desc, [string]$loc, [string]$url) {
  foreach ($candidate in @($url, $loc, $desc)) {
    if ($candidate -match '(https://meet\.google\.com/[a-z0-9-]+)') { return $Matches[1] }
    if ($candidate -match '(https://[A-Za-z0-9.-]*zoom\.us/[^\s]+)') { return $Matches[1] }
    if ($candidate -match '(https://teams\.microsoft\.com/[^\s]+)') { return $Matches[1] }
  }
  if ($url -match '^https?://\S+') { return $Matches[0] }
  return ''
}

$eventsRich = @{}
$eventsSimple = @{}
$inEvent = $false
$cur = @{}
foreach ($line in $lines) {
  if ($line -eq 'BEGIN:VEVENT') { $inEvent = $true; $cur = @{}; continue }
  if ($line -eq 'END:VEVENT') {
    if ($inEvent -and $cur['SUMMARY'] -and $cur['DTSTART']) {
      $start = Parse-IcsDate $cur['DTSTART']
      $end = Parse-IcsDate $cur['DTEND']
      if ($start) {
        $key = $start.Date.ToString('yyyy-MM-dd')
        $summary = Unescape-IcsText ([string]$cur['SUMMARY'])
        $location = Unescape-IcsText ([string]$cur['LOCATION'])
        $desc = Unescape-IcsText ([string]$cur['DESCRIPTION'])
        $urlField = Unescape-IcsText ([string]$cur['URL'])
        $meet = Extract-MeetUrl $desc $location $urlField
        $time = ''
        $label = $summary
        if ($start.HasTime) {
          $time = $start.Time
          if ($end -and $end.HasTime) { $time = "$($start.Time) - $($end.Time)"; $label = "$($start.Time)  $summary" } else { $label = "$($start.Time)  $summary" }
        }
        if (-not $eventsRich.ContainsKey($key)) { $eventsRich[$key] = New-Object System.Collections.Generic.List[object] }
        if (-not $eventsSimple.ContainsKey($key)) { $eventsSimple[$key] = New-Object System.Collections.Generic.List[string] }
        $eventsRich[$key].Add([pscustomobject]([ordered]@{ time = $time; title = $summary; url = $meet; location = $location }))
        if (-not $eventsSimple[$key].Contains($label)) { $eventsSimple[$key].Add($label) }
      }
    }
    $inEvent = $false; $cur = @{}; continue
  }
  if (-not $inEvent) { continue }
  if ($line -match '^([A-Z0-9-]+)(?:;[^:]*)?:(.*)$') {
    $name = $Matches[1]; $val = $Matches[2]
    if ($name -in @('DTSTART','DTEND','SUMMARY','DESCRIPTION','LOCATION','UID','URL')) { $cur[$name] = $val }
  }
}

$orderedRich = [ordered]@{}
foreach ($k in ($eventsRich.Keys | Sort-Object)) { $orderedRich[$k] = @($eventsRich[$k] | ForEach-Object { $_ }) }
$orderedSimple = [ordered]@{}
foreach ($k in ($eventsSimple.Keys | Sort-Object)) { $orderedSimple[$k] = @($eventsSimple[$k] | Sort-Object) }

$richJson = if ($eventsRich.Count -eq 0) { '{}' } else { $orderedRich | ConvertTo-Json -Depth 5 }
$simpleJson = if ($eventsSimple.Count -eq 0) { '{}' } else { $orderedSimple | ConvertTo-Json -Depth 4 }
Set-Content -Path $RichOutPath -Value $richJson -Encoding UTF8
Set-Content -Path $OutPath -Value $simpleJson -Encoding UTF8
Write-Host "Synced $($eventsRich.Count) day(s) to $OutPath and $RichOutPath"
