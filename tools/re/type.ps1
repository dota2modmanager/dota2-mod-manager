# Type text into the Dota window as Unicode key events (Dota must be the main window of dota2.exe).
param([Parameter(Mandatory=$true)][string]$Text)
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Ty {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
  [StructLayout(LayoutKind.Explicit, Size = 40)] public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KEYBDINPUT ki; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] i, int s);
  static void Send(ushort scan, uint flags) { var i = new INPUT[1]; i[0].type = 1; i[0].ki.wScan = scan; i[0].ki.dwFlags = flags; SendInput(1, i, Marshal.SizeOf(typeof(INPUT))); }
  public static void Text(string s) { foreach (char c in s) { Send(c, 0x04); Send(c, 0x06); System.Threading.Thread.Sleep(25); } }
}
"@
$p = Get-Process dota2 -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $p) { Write-Output 'no dota'; exit 1 }
if ([Ty]::GetForegroundWindow() -ne $p.MainWindowHandle) { [Ty]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero); [Ty]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero) }
[Ty]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
Start-Sleep -Milliseconds 150
if ([Ty]::GetForegroundWindow() -ne $p.MainWindowHandle) { Write-Output 'dota is not in front'; exit 3 }
[Ty]::Text($Text)
Write-Output 'ok'
