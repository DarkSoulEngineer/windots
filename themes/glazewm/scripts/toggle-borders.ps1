# Border toggle: GlazeWM has no runtime command to turn window borders on or
# off, so this flips `enabled` under every `border:` block in config.yaml and
# reloads the config. The focused-window border decides the new state, and all
# border blocks are set to match it so they never drift apart.
$ErrorActionPreference = 'Stop'

$config = Join-Path $env:USERPROFILE '.glzr\glazewm\config.yaml'
$text = [IO.File]::ReadAllText($config)
$pattern = '(?m)^(\s+border:\r?\n\s+enabled:\s*)(true|false)'

$first = [regex]::Match($text, $pattern)
if (-not $first.Success) { throw "No 'border: enabled:' block found in $config" }
$next = if ($first.Groups[2].Value -eq 'true') { 'false' } else { 'true' }

$text = [regex]::Replace($text, $pattern, { param($m) $m.Groups[1].Value + $next })
[IO.File]::WriteAllText($config, $text)

glazewm command wm-reload-config | Out-Null
