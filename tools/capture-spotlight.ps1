param([Parameter(Mandatory=$true)][int]$ProcessId, [string]$Output = "docs/live-spotlight.png", [switch]$FullScreen)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class ShellCapture {
    public delegate bool EnumProc(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("user32.dll", EntryPoint="GetWindowLongPtrW")] static extern IntPtr Long(IntPtr h,int i);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    public struct Rect { public int Left,Top,Right,Bottom; }
    public static IntPtr Find(uint pid, int kind) {
        IntPtr found=IntPtr.Zero;
        EnumWindows((h,p)=>{uint owner;GetWindowThreadProcessId(h,out owner);
            if(owner==pid && IsWindowVisible(h) && Long(h,-21).ToInt64()==kind){found=h;return false;}return true;},IntPtr.Zero);
        return found;
    }
}
'@
$bar = [ShellCapture]::Find($ProcessId,0)
$existing = [ShellCapture]::Find($ProcessId,14)
if ($existing -eq [IntPtr]::Zero) { throw 'Spotlight paneli bulunamadı. Önce --spotlight-demo çalıştırın.' }
$panel = [IntPtr]::Zero
try {
    for ($i=0; $i -lt 40 -and $panel -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 100
        $panel = [ShellCapture]::Find($ProcessId,14)
    }
    if ($panel -eq [IntPtr]::Zero) { throw 'Spotlight açılmadı.' }
    Start-Sleep -Milliseconds 400
    $rect = New-Object ShellCapture+Rect
    $captureWindow = if ($FullScreen) { [ShellCapture]::Find($ProcessId,15) } else { $panel }
    if ($captureWindow -eq [IntPtr]::Zero) { throw 'Tanıtım arka planı bulunamadı.' }
    [ShellCapture]::GetWindowRect($captureWindow,[ref]$rect) | Out-Null
    $width = $rect.Right-$rect.Left; $height = $rect.Bottom-$rect.Top
    $bitmap = New-Object Drawing.Bitmap($width,$height)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen($rect.Left,$rect.Top,0,0,$bitmap.Size)
        $bitmap.Save([IO.Path]::GetFullPath($Output),[Drawing.Imaging.ImageFormat]::Png)
    } finally { $graphics.Dispose(); $bitmap.Dispose() }
} finally {
    if ($panel -ne [IntPtr]::Zero) { [ShellCapture]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero) | Out-Null }
}
