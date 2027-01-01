# Changes which window is in front on Windows, for verify-front.mjs. It opens one small window of its own and touches no other program.
# Reads one command a line and answers one line of JSON with the process that is in front afterwards:
#   app     brings GameLib's main window to the front
#   other   shows a small window of its own in front of it
#   who     changes nothing
#   end     closes the small window and gives the front back to the window that had it at the start
param([Parameter(Mandatory)][int]$GameLibPid)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Front {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool on);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public static void To(IntPtr h) {
    uint p, mine = GetCurrentThreadId(), theirs = GetWindowThreadProcessId(GetForegroundWindow(), out p);
    if (IsIconic(h)) ShowWindow(h, 9);
    AttachThreadInput(mine, theirs, true); BringWindowToTop(h); SetForegroundWindow(h); AttachThreadInput(mine, theirs, false);
  }
  public static uint Pid() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return p; }
}
'@
$first = [Front]::GetForegroundWindow()
$form = $null
[Console]::Out.WriteLine('{"ready":true}')
while ($null -ne ($line = [Console]::In.ReadLine())) {
  switch ($line.Trim()) {
    'app' { [Front]::To((Get-Process -Id $GameLibPid).MainWindowHandle) }
    'other' {
      $form = New-Object Windows.Forms.Form -Property @{ Text = 'GameLib live check H6'; Size = '420,160'; StartPosition = 'CenterScreen'; TopMost = $true }
      $form.Controls.Add((New-Object Windows.Forms.Label -Property @{ Text = 'A live check is running. This window closes by itself.'; Dock = 'Fill'; TextAlign = 'MiddleCenter' }))
      $form.Show(); [Front]::To($form.Handle)
    }
    'end' { if ($form) { $form.Close(); $form = $null }; [Front]::To($first) }
  }
  foreach ($i in 1..5) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 60 }
  $p = [Front]::Pid()
  [Console]::Out.WriteLine((@{ did = $line.Trim(); front = (Get-Process -Id $p -ErrorAction SilentlyContinue).ProcessName; isGameLib = ($p -eq $GameLibPid) } | ConvertTo-Json -Compress))
}
if ($form) { $form.Close() }
