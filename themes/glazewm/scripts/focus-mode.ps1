# Focus mode toggle: pin the focused window above everything else without
# changing its size or position. GlazeWM only supports "shown on top" for
# floating windows, and toggle-floating restores the window's stored floating
# placement (often the whole monitor). set-floating also ignores its size and
# position flags once a window has been floated before, so the current rect is
# reapplied with separate size/position commands.
$ErrorActionPreference = 'Stop'

$window = (glazewm query focused | ConvertFrom-Json).data.focused
if ($null -eq $window -or $window.type -ne 'window') { exit 0 }
$id = $window.id

if ($window.state.type -eq 'floating') {
    glazewm command --id $id set-tiling | Out-Null
    exit 0
}

glazewm command --id $id set-floating --shown-on-top=true --centered=false | Out-Null
glazewm command --id $id size --width $window.width --height $window.height | Out-Null
glazewm command --id $id position --x-pos $window.x --y-pos $window.y | Out-Null
