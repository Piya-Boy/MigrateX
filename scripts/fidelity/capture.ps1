# Screenshot the app's client area (design/fidelity/README.md). -Clicks "x,y;x,y" clicks
# those client points first, 300ms apart (also "p<ms>" waits, "x,y,w<n>" scrolls n notches), for example to pick Dark in the theme menu; the
# app is stopped before its 30s autosave, so the stored preferences stay as they were.
param([string]$Exe, [string]$Out, [int]$WaitMs = 4000, [string]$Clicks = "")
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  public struct RECT { public int L, T, R, B; }
  public struct POINT { public int X, Y; }
}
"@
[W]::SetProcessDPIAware() | Out-Null
$p = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Milliseconds $WaitMs
$p.Refresh(); $h = $p.MainWindowHandle
$r = New-Object W+RECT; [W]::GetClientRect($h, [ref]$r) | Out-Null
$pt = New-Object W+POINT; [W]::ClientToScreen($h, [ref]$pt) | Out-Null
if ($Clicks) {
  [W]::SetForegroundWindow($h) | Out-Null
  foreach ($c in ($Clicks -split ';' | Where-Object { $_ })) {
    # "p2000" waits 2000ms; "x,y,w-3" turns the wheel 3 notches down at x,y.
    if ($c -match '^p(\d+)$') { Start-Sleep -Milliseconds ([int]$Matches[1]); continue }
    $xy = $c -split ','
    [W]::SetCursorPos($pt.X + [int]$xy[0], $pt.Y + [int]$xy[1]) | Out-Null
    Start-Sleep -Milliseconds 300
    if ($xy.Count -gt 2 -and $xy[2] -match '^w(-?\d+)$') {
      [W]::mouse_event(0x0800, 0, 0, [BitConverter]::ToUInt32([BitConverter]::GetBytes([int]$Matches[1] * 120), 0), [IntPtr]::Zero)
      Start-Sleep -Milliseconds 600; continue
    }
    [W]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
    [W]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 600
  }
  # Park the pointer in the corner so no hover state shows.
  [W]::SetCursorPos($pt.X + $r.R - 10, $pt.Y + $r.B - 10) | Out-Null
  Start-Sleep -Milliseconds 800
}
$w = $r.R - $r.L; $hh = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap $w, $hh
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($pt.X, $pt.Y, 0, 0, (New-Object System.Drawing.Size $w, $hh))
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
"dpi=$([W]::GetDpiForWindow($h)) size=${w}x${hh}"
Stop-Process -Id $p.Id
