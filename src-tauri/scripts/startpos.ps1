$ErrorActionPreference = 'Stop'
try {
  Add-Type -AssemblyName UIAutomationClient
  Add-Type -AssemblyName UIAutomationTypes
  Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public static class DpiX { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
  [void][DpiX]::SetProcessDPIAware()

  $AE = [System.Windows.Automation.AutomationElement]
  $root = $AE::RootElement
  $trayCond = New-Object System.Windows.Automation.PropertyCondition($AE::ClassNameProperty, 'Shell_TrayWnd')
  $tray = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $trayCond)
  if (-not $tray) { exit 0 }

  $startCond = New-Object System.Windows.Automation.PropertyCondition($AE::AutomationIdProperty, 'StartButton')
  $start = $tray.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $startCond)
  if (-not $start) { exit 0 }

  $r = $start.Current.BoundingRectangle
  '{0},{1},{2},{3}' -f [int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height
} catch {
  exit 0
}
