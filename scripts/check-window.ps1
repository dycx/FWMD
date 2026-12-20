# For a dedicated Windows test desktop. Only capture the MoRead client area.
$ErrorActionPreference='Stop'
$here = (Get-Location).Path
$reader = (Resolve-Path 'kit/MoRead.exe').Path
New-Item -ItemType Directory -Path evidence | Out-Null
./kit/MoRead-Corpus.exe samples 1 --progressive
if ($LASTEXITCODE) { throw 'Fixture generation failed' }
Add-Type -AssemblyName System.Windows.Forms
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
public static class InspectReader {
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h,ref Point p);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out Rectangle r);
    [DllImport("user32.dll")] static extern void mouse_event(uint f,int x,int y,int data,UIntPtr extra);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr h);
    static Point Origin(IntPtr h) {
        Point p=Point.Empty;Rectangle r;
        SetThreadDpiAwarenessContext(new IntPtr(-4));
        if(h==IntPtr.Zero || GetForegroundWindow()!=h || !ClientToScreen(h,ref p) || !GetClientRect(h,out r)
            || r.Width!=1280 || r.Height!=800 || p.X<0 || p.Y<0 || p.X+1280>1920 || p.Y+800>1080)
            throw new Exception("Invalid test window");
        return p;
    }
    public static void Click(IntPtr h) {
        Point p=Origin(h);
        SetCursorPos(p.X+1273,p.Y+435);
        Thread.Sleep(120);
        Origin(h);
        mouse_event(2,0,0,0,UIntPtr.Zero);
        Thread.Sleep(80);
        mouse_event(4,0,0,0,UIntPtr.Zero);
    }
    public static void Wheel(IntPtr h) {
        Point p=Origin(h);
        SetCursorPos(p.X+730,p.Y+400);
        Thread.Sleep(100);
        for(int i=0;i<12;i++) {
            Origin(h);
            mouse_event(0x800,0,0,-120,UIntPtr.Zero);
            Thread.Sleep(8);
        }
    }
    public static Bitmap Grab(IntPtr h) {
        Point p=Origin(h);
        Bitmap b=new Bitmap(1280,800,PixelFormat.Format32bppRgb);
        using(Graphics g=Graphics.FromImage(b)) g.CopyFromScreen(p,Point.Empty,b.Size);
        return b;
    }
    public static void Write(Bitmap b, string dir, string name) {
        using(b) b.Save(Path.Combine(dir,"evidence",name+".png"),ImageFormat.Png);
    }
    public static void MakeFile(string dir,bool insert) {
        string path=Path.Combine(dir,"samples","rows.md");
        using(var w=new StreamWriter(path+".new",false,new System.Text.UTF8Encoding(false))) {
            string text=" "+new string('z',70)+"\n\n";
            for(int i=insert?-5000:0;i<250000;i++)
                w.Write((i<0?"ADD ":"ROW ")+Math.Abs(i).ToString("D6")+text);
        }
        if(insert) File.Replace(path+".new",path,null);
        else File.Move(path+".new",path);
    }
}
'@
function Stop-Reader($p) {
    if (!$p.HasExited) {
        [void]$p.CloseMainWindow()
        if (!$p.WaitForExit(5000)) { $p.Kill() }
    }
    $p.Dispose()
}
function Save-Client($p,[string]$Name) {
    $p.Refresh()
    [InspectReader]::Write([InspectReader]::Grab($p.MainWindowHandle),$here,$Name)
}
foreach ($n in 'small','large') {
    $p = [Diagnostics.Process]::Start($reader,"docs/evidence/v1-windows-audit/footnote-code-$n.md")
    try { Start-Sleep -Seconds 2; Save-Client $p "note-$n" } finally { Stop-Reader $p }
}
[InspectReader]::MakeFile($here,$false)
$p = [Diagnostics.Process]::Start($reader,'samples/small.md samples/rows.md')
try {
    Start-Sleep -Seconds 2
    Save-Client $p 'open'
    [InspectReader]::Click($p.MainWindowHandle)
    Start-Sleep -Milliseconds 800
    Save-Client $p 'middle'
    [Windows.Forms.SendKeys]::SendWait('^{TAB}')
    Start-Sleep -Milliseconds 800
    Save-Client $p 'other'
    [Windows.Forms.SendKeys]::SendWait('^{TAB}')
    Start-Sleep -Seconds 1
    Save-Client $p 'return'
    [InspectReader]::MakeFile($here,$true)
    Start-Sleep -Seconds 3
    Save-Client $p 'after'
    [Windows.Forms.SendKeys]::SendWait('^f')
    Start-Sleep -Milliseconds 200
    [Windows.Forms.SendKeys]::SendWait('ADD')
    Start-Sleep -Seconds 1
    Save-Client $p 'inserted'
} finally { Stop-Reader $p }
foreach ($i in 1..5) {
    $sw=[Diagnostics.Stopwatch]::StartNew()
    $p=[Diagnostics.Process]::Start($reader,'samples/late-256.md')
    try {
        while ($sw.ElapsedMilliseconds -lt 190) { Start-Sleep -Milliseconds 1 }
        $b=[InspectReader]::Grab($p.MainWindowHandle)
        Write-Host "round=$i capture_ms=$($sw.Elapsed.TotalMilliseconds)"
        [InspectReader]::Write($b,$here,"late-$i")
        Start-Sleep -Seconds 1
    } finally { Stop-Reader $p }
}
$p=[Diagnostics.Process]::Start($reader,'samples/mixed-01.md')
try {
    Start-Sleep -Seconds 2
    $p.Refresh()
    [InspectReader]::Wheel($p.MainWindowHandle)
    Start-Sleep -Seconds 1
    Save-Client $p 'media-resumed'
} finally { Stop-Reader $p }
