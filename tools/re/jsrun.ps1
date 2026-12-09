# Run a line of JavaScript in the Panorama Debugger's "JavaScript Console" (Dota with -dev, F6 opened it).
# Usage: jsrun.ps1 "<js>"   The debugger window is found by its title; the input field is at the bottom.
param([Parameter(Mandatory=$true)][string]$Js, [string]$Submit = "vk", [string]$Out = "", [string]$Pick = "")
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Dbg {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static IntPtr GetFocus2(IntPtr h) { return h; }
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
  [StructLayout(LayoutKind.Explicit, Size = 40)] public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KEYBDINPUT ki; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] i, int s);
  static void Send(ushort scan, uint flags) { var i = new INPUT[1]; i[0].type = 1; i[0].ki.wScan = scan; i[0].ki.dwFlags = flags; SendInput(1, i, Marshal.SizeOf(typeof(INPUT))); }
  public static void Text(string s) { foreach (char c in s) { Send(c, 0x04); Send(c, 0x06); System.Threading.Thread.Sleep(4); } }
  public static void Key(ushort scan) { Send(scan, 0x08); System.Threading.Thread.Sleep(30); Send(scan, 0x0A); }
  public static IntPtr Find(string title) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { var sb = new StringBuilder(256); GetWindowText(h, sb, 256); if (IsWindowVisible(h) && sb.ToString() == title) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
}
"@
[Dbg]::SetProcessDPIAware() | Out-Null
$h = [Dbg]::Find('Panorama Debugger')
if ($h -eq [IntPtr]::Zero) { Write-Output 'no debugger window (F6 in Dota with -dev)'; exit 1 }
[Dbg]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero); [Dbg]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
[Dbg]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 200
if ([Dbg]::GetForegroundWindow() -ne $h) { Write-Output 'debugger is not in front'; exit 3 }
$r = New-Object Dbg+RECT; [Dbg]::GetWindowRect($h, [ref]$r) | Out-Null
# -Pick "x,y": click a row of the panel tree first (window-relative), which sets the script context
if ($Pick) { $xy = $Pick.Split(','); [Dbg]::SetCursorPos($r.L + [int]$xy[0], $r.T + [int]$xy[1]) | Out-Null; Start-Sleep -Milliseconds 80; [Dbg]::mouse_event(0x02, 0, 0, 0, [UIntPtr]::Zero); [Dbg]::mouse_event(0x04, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 300 }
# the input field: right of the "JavaScript Console:" label, 28 px above the bottom edge
[Dbg]::SetCursorPos($r.L + 600, $r.B - 28) | Out-Null
Start-Sleep -Milliseconds 80
[Dbg]::mouse_event(0x02, 0, 0, 0, [UIntPtr]::Zero); [Dbg]::mouse_event(0x04, 0, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 120
# clear what is left in the field: Ctrl+A, Delete
[Dbg]::keybd_event(0x11, 0x1D, 0, [UIntPtr]::Zero); [Dbg]::keybd_event(0x41, 0x1E, 0, [UIntPtr]::Zero); [Dbg]::keybd_event(0x41, 0x1E, 2, [UIntPtr]::Zero); [Dbg]::keybd_event(0x11, 0x1D, 2, [UIntPtr]::Zero)
[Dbg]::keybd_event(0x2E, 0x53, 1, [UIntPtr]::Zero); [Dbg]::keybd_event(0x2E, 0x53, 3, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 60
[Dbg]::Text($Js)
Start-Sleep -Milliseconds 60
switch ($Submit) {
  'vk'     { [Dbg]::keybd_event(0x0D, 0x1C, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30; [Dbg]::keybd_event(0x0D, 0x1C, 2, [UIntPtr]::Zero) }
  'numpad' { [Dbg]::keybd_event(0x0D, 0x1C, 1, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30; [Dbg]::keybd_event(0x0D, 0x1C, 3, [UIntPtr]::Zero) }
  'ctrl'   { [Dbg]::keybd_event(0x11, 0x1D, 0, [UIntPtr]::Zero); [Dbg]::keybd_event(0x0D, 0x1C, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30; [Dbg]::keybd_event(0x0D, 0x1C, 2, [UIntPtr]::Zero); [Dbg]::keybd_event(0x11, 0x1D, 2, [UIntPtr]::Zero) }
  'post'   { [Dbg]::PostMessage($h, 0x100, [IntPtr]0x0D, [IntPtr]0x001C0001) | Out-Null; [Dbg]::PostMessage($h, 0x102, [IntPtr]0x0D, [IntPtr]0x001C0001) | Out-Null; [Dbg]::PostMessage($h, 0x101, [IntPtr]0x0D, [IntPtr]0xC01C0001) | Out-Null }
  'long'   { [Dbg]::keybd_event(0x0D, 0x1C, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 250; [Dbg]::keybd_event(0x0D, 0x1C, 2, [UIntPtr]::Zero) }
  'cr'     { [Dbg]::Text("`r") }
  'lf'     { [Dbg]::Text("`n") }
  'vkonly' { [Dbg]::keybd_event(0x0D, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [Dbg]::keybd_event(0x0D, 0, 2, [UIntPtr]::Zero) }
  'sendmsg' { $f = [Dbg]::GetFocus2($h); [Dbg]::SendMessage($h, 0x100, [IntPtr]0x0D, [IntPtr]0x001C0001) | Out-Null; [Dbg]::SendMessage($h, 0x101, [IntPtr]0x0D, [IntPtr]0xC01C0001) | Out-Null }
  'none'   { }
}
if ($Out) {
  Start-Sleep -Milliseconds 500
  Add-Type -AssemblyName System.Drawing
  $w = $r.R - $r.L; $bh = 260
  $bmp = New-Object System.Drawing.Bitmap $w, $bh
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($r.L, $r.B - $bh, 0, 0, (New-Object System.Drawing.Size $w, $bh))
  $bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
}
Write-Output 'ok'
