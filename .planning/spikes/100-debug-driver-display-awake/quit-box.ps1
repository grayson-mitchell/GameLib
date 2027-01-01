# Operates GameLib's own quit gestures on Windows from outside the page, for quit-move.mjs. It touches no other program.
# Reads one command a line and answers one line of JSON:
#   close         asks the main window to close, as its X does
#   tray          opens the tray icon's menu and chooses Quit
#   box           waits up to 5 s for GameLib's message box and answers its text and buttons
#   press <name>  presses that button of the box
#   folder <path> waits for GameLib's folder picker, types the path and chooses it; an empty path cancels it
#   last <name>   presses it, then answers every other box GameLib shows until it has ended, for up to 15 s
param([Parameter(Mandatory)][int]$GameLibPid)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Win {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetMenuString(IntPtr m, uint i, StringBuilder s, int n, uint f);
  public static IntPtr Find(int pid, string cls, bool visible) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p != pid || (visible && !IsWindowVisible(h))) return true;
      var s = new StringBuilder(256); GetClassName(h, s, 256); if (s.ToString() != cls) return true; found = h; return false; }, IntPtr.Zero);
    return found;
  }
  [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);
  /// The control of that class and id, at any depth.
  public static IntPtr Control(IntPtr box, string cls, int id) {
    IntPtr found = IntPtr.Zero;
    EnumChildWindows(box, (h, l) => { var c = new StringBuilder(64); GetClassName(h, c, 64); if (c.ToString() != cls || GetDlgCtrlID(h) != id || !IsWindowVisible(h)) return true; found = h; return false; }, IntPtr.Zero);
    return found;
  }
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, Each f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  /// The buttons of a box, by their text without the & of the shortcut.
  public static Dictionary<string, IntPtr> Buttons(IntPtr box) {
    var all = new Dictionary<string, IntPtr>(StringComparer.OrdinalIgnoreCase);
    EnumChildWindows(box, (h, l) => { var c = new StringBuilder(64); GetClassName(h, c, 64); var s = new StringBuilder(256); GetWindowText(h, s, 256);
      if (c.ToString() == "Button" && IsWindowVisible(h) && s.Length > 0) all[s.ToString().Replace("&", "")] = h; return true; }, IntPtr.Zero);
    return all;
  }
  public static string LastItem(IntPtr menuWindow) {
    IntPtr menu = SendMessage(menuWindow, 0x1E1, IntPtr.Zero, IntPtr.Zero); // MN_GETHMENU
    var s = new StringBuilder(256); GetMenuString(menu, (uint)(GetMenuItemCount(menu) - 1), s, 256, 0x400); return s.ToString();
  }
}
'@
function Wait-Window($class) {
  for ($i = 0; $i -lt 100; $i++) { $h = [Win]::Find($GameLibPid, $class, $true); if ($h -ne [IntPtr]::Zero) { return $h }; Start-Sleep -Milliseconds 50 }
  throw "no window of class $class"
}
function Get-Parts($h, $type) {
  $root = [Windows.Automation.AutomationElement]::FromHandle($h)
  $is = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), $type
  $root.FindAll('Descendants', $is)
}
[Console]::Out.WriteLine('{"ready":true}')
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $verb, $name = $line.Trim() -split ' ', 2
  $clock = [Diagnostics.Stopwatch]::StartNew()
  try {
    $a = @{ did = $line.Trim() }
    switch ($verb) {
      'close' {
        if ([Win]::Find($GameLibPid, '#32770', $true) -ne [IntPtr]::Zero) { throw 'a box is open, which would take the close' }
        if (-not (Get-Process -Id $GameLibPid).CloseMainWindow()) { throw 'no main window' }
      }
      'tray' {
        $tray = [Win]::Find($GameLibPid, 'tray_icon_app', $false)
        if ($tray -eq [IntPtr]::Zero) { throw 'no tray icon' }
        [void][Win]::PostMessage($tray, 6002, [IntPtr]::Zero, [IntPtr]0x205) # the tray-icon crate's message, right button up
        $menu = Wait-Window '#32768'
        $a.item = [Win]::LastItem($menu)
        if ($a.item -ne 'Quit') { [void][Win]::PostMessage($tray, 0x1F, [IntPtr]::Zero, [IntPtr]::Zero); throw "the last item is '$($a.item)'" }
        foreach ($key in 0x26, 0x0D) { [void][Win]::PostMessage($menu, 0x100, [IntPtr]$key, [IntPtr]::Zero) } # up, to the last item; enter
      }
      'box' {
        $h = Wait-Window '#32770'
        $a.text = (@(Get-Parts $h ([Windows.Automation.ControlType]::Text)) | ForEach-Object { $_.Current.Name }) -join ' | '
        $a.buttons = @([Win]::Buttons($h).Keys)
      }
      'press' {
        $all = [Win]::Buttons((Wait-Window '#32770'))
        if (-not $all.ContainsKey($name)) { throw "no button $name" }
        [void][Win]::PostMessage($all[$name], 0xF5, [IntPtr]::Zero, [IntPtr]::Zero) # BM_CLICK
      }
      'folder' {
        $h = Wait-Window '#32770'
        for ($i = 0; $i -lt 60; $i++) { $edit = [Win]::Control($h, 'Edit', 1152); if ($edit -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 50 }
        if ($edit -eq [IntPtr]::Zero) { throw 'the box is no folder picker' }
        Start-Sleep -Milliseconds 700 # it fills the field itself when it opens
        if ($name) { [void][Win]::SendMessage($edit, 0x0C, [IntPtr]::Zero, $name) } # WM_SETTEXT
        $button = [Win]::Control($h, 'Button', $(if ($name) { 1 } else { 2 }))
        if ($button -eq [IntPtr]::Zero) { throw 'no button in the picker' }
        [void][Win]::PostMessage($button, 0xF5, [IntPtr]::Zero, [IntPtr]::Zero)
        for ($i = 0; $i -lt 60 -and [Win]::Find($GameLibPid, '#32770', $true) -ne [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 50 }
        $a.closed = [Win]::Find($GameLibPid, '#32770', $true) -eq [IntPtr]::Zero
      }
      'last' {
        $first = Wait-Window '#32770'
        $all = [Win]::Buttons($first)
        if (-not $all.ContainsKey($name)) { throw "no button $name" }
        [void][Win]::PostMessage($all[$name], 0xF5, [IntPtr]::Zero, [IntPtr]::Zero)
        $seen = @{}
        $app = Get-Process -Id $GameLibPid -ErrorAction SilentlyContinue
        while ($app -and -not $app.HasExited -and $clock.ElapsedMilliseconds -lt 15000) {
          $h = [Win]::Find($GameLibPid, '#32770', $true)
          if ($h -ne [IntPtr]::Zero -and $h -ne $first -and -not $seen.ContainsKey("$h")) {
            $seen["$h"] = try { (@(Get-Parts $h ([Windows.Automation.ControlType]::Text)) | ForEach-Object { $_.Current.Name }) -join ' | ' } catch { 'gone before it was read' }
          }
          Start-Sleep -Milliseconds 15
        }
        $a.ended = -not $app -or $app.HasExited
        $a.boxes = @($seen.Values)
      }
      default { throw 'unknown command' }
    }
  } catch { $a.error = $_.Exception.Message }
  $a.ms = $clock.ElapsedMilliseconds
  [Console]::Out.WriteLine(($a | ConvertTo-Json -Compress))
}
