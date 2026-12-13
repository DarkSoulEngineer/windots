# Show-desktop toggle: hide every window on the focused workspace, then bring
# them back on the next press. GlazeWM has no workspace-wide hide command, so
# this walks the focused workspace's windows and toggles each one's minimized
# state. If any window is visible, the press hides them all; if none are, it
# restores them all.
$ErrorActionPreference = 'Stop'

$workspace = (glazewm query workspaces | ConvertFrom-Json).data.workspaces |
    Where-Object { $_.hasFocus } | Select-Object -First 1
if ($null -eq $workspace) { exit 0 }

# Collect windows through any nested split containers.
$windows = [System.Collections.Generic.List[object]]::new()
$containers = [System.Collections.Generic.Queue[object]]::new()
$containers.Enqueue($workspace)
while ($containers.Count -gt 0) {
    $container = $containers.Dequeue()
    foreach ($child in @($container.children)) {
        if ($child.type -eq 'window') { $windows.Add($child) }
        else { $containers.Enqueue($child) }
    }
}
if ($windows.Count -eq 0) { exit 0 }

$visible = @($windows | Where-Object { $_.state.type -ne 'minimized' })
$targets = if ($visible.Count -gt 0) { $visible } else { $windows }

foreach ($window in $targets) {
    glazewm command --id $window.id toggle-minimized | Out-Null
}
