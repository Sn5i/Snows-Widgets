param([int]$ParentPid = 0)
$ErrorActionPreference = 'SilentlyContinue'

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public static class DpiX { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[void][DpiX]::SetProcessDPIAware()

$AE = [System.Windows.Automation.AutomationElement]
$Scope = [System.Windows.Automation.TreeScope]
$trayCond  = New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, 'Shell_TrayWnd')
$startCond = New-Object System.Windows.Automation.PropertyCondition($AE::AutomationIdProperty, 'StartButton')
$btnCond   = New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, 'Taskbar.TaskListButtonAutomationPeer')

# Prints "startX,startY,startW,startH,appsRight" (physical px) whenever it changes.
# appsRight = right edge of the last app button on the taskbar.
$last = ''
while ($true) {
  if ($ParentPid -gt 0) {
    try { [void][System.Diagnostics.Process]::GetProcessById($ParentPid) } catch { break }
  }
  try {
    $tray = $AE::RootElement.FindFirst($Scope::Children, $trayCond)
    if ($tray) {
      $start = $tray.FindFirst($Scope::Descendants, $startCond)
      if ($start) {
        $sr = $start.Current.BoundingRectangle
        $maxRight = [int]($sr.X + $sr.Width)
        $buttons = $tray.FindAll($Scope::Descendants, $btnCond)
        foreach ($b in $buttons) {
          $r = $b.Current.BoundingRectangle
          if ($b.Current.IsOffscreen -or $r.Width -le 0 -or $r.Height -le 0) { continue }
          $right = [int]($r.X + $r.Width)
          if ($right -gt $maxRight) { $maxRight = $right }
        }
        $line = '{0},{1},{2},{3},{4}' -f [int]$sr.X, [int]$sr.Y, [int]$sr.Width, [int]$sr.Height, $maxRight
        if ($line -ne $last) {
          [Console]::Out.WriteLine($line)
          [Console]::Out.Flush()
          $last = $line
        }
      }
    }
  } catch { }
  Start-Sleep -Milliseconds 600
}
