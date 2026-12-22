# Drives real input and replaces the clipboard. Use a dedicated test desktop.
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw "Use the Windows typography workflow on an isolated hosted runner" }
$here=(Get-Location).Path
$reader=(Resolve-Path 'kit/MoRead.exe').Path
New-Item -ItemType Directory -Path evidence | Out-Null
Add-Type -AssemblyName System.Windows.Forms
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
public static class CheckSelection {
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h,ref Point p);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out Rectangle r);
    [DllImport("user32.dll")] static extern void mouse_event(uint f,int x,int y,int data,UIntPtr extra);
    [DllImport("user32.dll")] static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr h);
    static Point Origin(IntPtr h) {
        Point p=Point.Empty;Rectangle r;
        SetThreadDpiAwarenessContext(new IntPtr(-4));
        if(h==IntPtr.Zero || GetForegroundWindow()!=h || !ClientToScreen(h,ref p) || !GetClientRect(h,out r)
            || r.Width!=1280 || r.Height!=800 || p.X<0 || p.Y<0 || p.X+1280>1920 || p.Y+800>1080)
            throw new Exception("Invalid test window");
        return p;
    }
    public static Point OriginForKeys(IntPtr h) {return Origin(h);}
    public static void ShiftClick(IntPtr h,int x,int y) {
        Origin(h);
        keybd_event(0x10,0,0,UIntPtr.Zero);
        try { Drag(h,x,y,x,y); }
        finally { keybd_event(0x10,0,2,UIntPtr.Zero); }
        Thread.Sleep(150);
    }
    public static void Drag(IntPtr h,int x,int y,int a,int b) {
        Point p=Origin(h);
        SetCursorPos(p.X+x,p.Y+y); Thread.Sleep(90);
        Origin(h);
        mouse_event(2,0,0,0,UIntPtr.Zero);
        try {
            for(int i=1;i<=8;i++) {
                Origin(h);
                SetCursorPos(p.X+x+(a-x)*i/8,p.Y+y+(b-y)*i/8);
                // Let the reader consume the last cursor position before
                // button-up, even when the hosted desktop is busy.
                Thread.Sleep(i==8 ? 150 : 20);
            }
        } finally {mouse_event(4,0,0,0,UIntPtr.Zero);}
        Thread.Sleep(150);
    }
    public static void WheelUp(IntPtr h) {
        Origin(h);
        mouse_event(0x800,0,0,120,UIntPtr.Zero);
        Thread.Sleep(150);
    }
    public static Bitmap Grab(IntPtr h) {
        Point p=Origin(h);
        Bitmap b=new Bitmap(1280,800,PixelFormat.Format32bppRgb);
        using(Graphics g=Graphics.FromImage(b)) g.CopyFromScreen(p,Point.Empty,b.Size);
        return b;
    }
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
    // First line contains only inline code. Count glyph pixels revealed
    // by selecting it, ignoring the two different background colours.
    public static int LostInk(IntPtr h, string dir, string version) {
        if(GetDpiForWindow(h)!=96) throw new Exception("Expected 100% display scaling");
        string path=Path.Combine(dir,"evidence",version);
        using(Bitmap plain=new Bitmap(path+"-plain.png"))
        using(Bitmap active=new Bitmap(path+"-selected.png")) {
            int lost=0, ink=0, selection=0, code=0;
            bool dark=(plain.GetPixel(750,84).ToArgb() & 0xffffff)==0x181e26;
            int paper=dark?0x181e26:0xffffff;
            int fill=dark?0x3d2937:0xf8eef1;
            int highlight=dark?0x345b83:0xb8def7;
            for(int y=70;y<100;y++) for(int x=310;x<700;x++) {
                int p=plain.GetPixel(x,y).ToArgb() & 0xffffff;
                int s=active.GetPixel(x,y).ToArgb() & 0xffffff;
                if(p==fill) code++;
                if(s==highlight) selection++;
                if(s==paper || s==fill || s==highlight) continue;
                ink++;
                if(p==paper || p==fill) lost++;
            }
            if(selection<1000 || code<1000 || ink<300) throw new Exception("Invalid code sample");
            File.AppendAllText(Path.Combine(dir,"evidence","inline-code.txt"),
                version+" dpi=96 selectedInk="+ink+" lost="+lost+Environment.NewLine);
            return lost;
        }
    }
    public static void Write(Bitmap b, string dir, string name) {
        using(b) {
            b.Save(Path.Combine(dir,"evidence",name+".png"),ImageFormat.Png);
            if(name=="selected" || name=="plain") {
                int highlighted=0;
                for(int x=310;x<420;x++) for(int y=70;y<130;y++) {
                    int rgb=b.GetPixel(x,y).ToArgb() & 0xffffff;
                    if(rgb==0xb8def7 || rgb==0x345b83) highlighted++;
                }
                if(name=="selected" ? highlighted<1500 : highlighted>0)
                    throw new Exception("Unexpected highlight coverage: "+highlighted);
            }
        }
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
    [CheckSelection]::Write([CheckSelection]::Grab($p.MainWindowHandle),$here,$Name)
}

function Send($Keys) {
    [void][CheckSelection]::OriginForKeys($p.MainWindowHandle)
    [Windows.Forms.SendKeys]::SendWait($Keys)
    Start-Sleep -Milliseconds 160
}
function Read-ClipboardText {
    # Another Windows process can briefly own the clipboard. Retry access
    # only, never replay the mouse or keyboard event under test.
    for ($attempt=0; $attempt -lt 10; $attempt++) {
        try { return [Windows.Forms.Clipboard]::GetText() }
        catch {
            if ($_.Exception.GetBaseException() -isnot [Runtime.InteropServices.ExternalException] -or $attempt -eq 9) { throw }
            Start-Sleep -Milliseconds 100
        }
    }
}
function Verify($Name,$Expected) {
    # GetText can return an empty string while the other process still owns
    # the clipboard lock. Wait for publication, never repeat the input.
    for ($i=0; $i -lt 20; $i++) {
        $t=(Read-ClipboardText).Replace("`r`n","`n")
        if ($t -ceq $Expected -or $Expected -ceq 'untouched') { break }
        Start-Sleep -Milliseconds 50
    }
    if ($t -cne $Expected) { throw "Failed $Name. Expected $($Expected.Length) characters, observed $($t.Length)" }
    Add-Content -Path evidence/verified.txt -Value "$Name OK"
}
function Copy-Selection($Name,$Expected) {
    [Windows.Forms.Clipboard]::SetText('untouched')
    # Let the sentinel finish publishing and the preceding drag settle before
    # sending the next keystroke; otherwise the read may race the reader.
    Start-Sleep -Milliseconds 250
    Send '^c'
    Verify $Name $Expected
}
function Verify-Cleared($Name) {
    [Windows.Forms.Clipboard]::SetText('untouched')
    Start-Sleep -Milliseconds 250
    Send '^c'
    if (!(Read-ClipboardText).StartsWith("[$ch AV office]")) {throw "$Name did not clear selection"}
    Add-Content -Path evidence/verified.txt -Value "$Name OK"
}
function Drag($x,$y,$a,$b) {
    [CheckSelection]::Drag($p.MainWindowHandle,$x,$y,$a,$b)
}

foreach ($version in @('baseline','fixed')) {
    $exe=if ($version -eq 'baseline') { (Resolve-Path 'dist/preview/MoRead.exe').Path } else { $reader }
    $p=[Diagnostics.Process]::Start($exe,'kit/inline-code.md')
    try {
        Start-Sleep -Seconds 2
        Save-Client $p "$version-plain"
        Drag 310 84 720 84
        Save-Client $p "$version-selected"
        $loss=[CheckSelection]::LostInk($p.MainWindowHandle,$here,$version)
        if ($version -eq 'fixed' -and $loss -ne 0) { throw "Clipped inline code pixels: $loss" }
    } finally { Stop-Reader $p }
}

$p=[Diagnostics.Process]::Start($reader,'kit/fonts.md')
try {
    Start-Sleep -Seconds 2
    Save-Client $p 'fonts'
    Drag 309 84 1025 150
    Save-Client $p 'metrics-selected'
    $av='AV'*18
    $ch=[char]0x4E2D
    Copy-Selection 'kerning' "$av`n$ch$av`n$ch$ch$av"
} finally { Stop-Reader $p }

$p=[Diagnostics.Process]::Start($reader,'kit/selection.md')
try {
    Start-Sleep -Seconds 2
    Save-Client $p 'plain'
    [Windows.Forms.Clipboard]::SetText('untouched')
    Drag 315 84 740 118
    Save-Client $p 'selected'
    Verify 'drag link without activating' 'untouched'
    $both="$ch AV office`nTail   42 & end"
    Copy-Selection 'paragraphs' $both
    [CheckSelection]::WheelUp($p.MainWindowHandle)
    Copy-Selection 'wheel at top' $both
    Drag 740 118 315 84
    Copy-Selection 'reverse' $both
    Send '{ESC}'
    Verify-Cleared 'Escape'
    Drag 315 84 740 118
    Drag 650 600 650 600
    Verify-Cleared 'blank click'
    Drag 315 84 400 84
    Save-Client $p 'one-line'
    Copy-Selection 'one line' "$ch AV office"
    [CheckSelection]::ShiftClick($p.MainWindowHandle,340,84)
    Verify 'shift-click HTTPS' 'https://example.invalid/'
    Drag 310 150 1150 184
    Save-Client $p 'table'
    Copy-Selection 'table' "A`tB`n$([char]0x7532)`ta b"
    Drag 313 251 1000 276
    Save-Client $p 'code'
    Copy-Selection 'indented code' "  let a = 42;`n    foo();"
    [Windows.Forms.Clipboard]::SetText('untouched')
    Drag 1173 211 315 242
    Verify 'drag code button' 'untouched'
    Drag 381 330 315 295
    Verify 'drag footnote and task' 'untouched'
    Save-Client $p 'footnote-drag'
    Drag 1173 219 1173 219
    Save-Client $p 'after-button'
    Verify 'code button' "  let a = 42;`n    foo();`n"
} finally { Stop-Reader $p }

Copy-Item kit/selection.md for-reload.md
$p=[Diagnostics.Process]::Start($reader,'for-reload.md kit/fonts.md')
try {
    Start-Sleep -Seconds 2
    Drag 180 25 180 25
    Drag 315 84 740 118
    Copy-Selection 'first tab' $both
    Send '^{TAB}'
    Send '^{TAB}'
    Start-Sleep -Milliseconds 500
    Verify-Cleared 'tab switch'
    Drag 315 84 740 118
    Copy-Selection 'before reload' $both
    [IO.File]::WriteAllText((Join-Path $here 'for-reload.md'),'Updated sample')
    Start-Sleep -Seconds 3
    Copy-Selection 'reload' 'Updated sample'
} finally { Stop-Reader $p }

# Only the isolated test harness listens, on an ephemeral loopback port.
# A browser must actually visit the unique path after an unmodified click.
$listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
$listener.Start()
try {
    $root="http://127.0.0.1:$($listener.LocalEndpoint.Port)"
    $path="/read-$([Guid]::NewGuid().ToString('N'))?q=moread&n=2"
    $url="$root$path#part"
    $href=$url.Replace('&','&amp;')
    @"
[Open webpage]($url)

<a href="$href">HTML link</a>

$url

[Email](mailto:reader@example.org)
"@ | Set-Content -Encoding ASCII -Path browser-check.md
    $p=[Diagnostics.Process]::Start($reader,'browser-check.md')
    try {
        Start-Sleep -Seconds 2
        Save-Client $p 'web-links'
        [Windows.Forms.Clipboard]::SetText('untouched')
        Drag 325 84 650 84
        Verify 'link drag' 'untouched'
        foreach ($y in @(84,118,152)) {
            [Windows.Forms.Clipboard]::SetText('untouched')
            Start-Sleep -Milliseconds 250
            [CheckSelection]::ShiftClick($p.MainWindowHandle,339,$y)
            Verify "copy target at y=$y" $url
        }
        Drag 340 186 340 186
        Verify 'email is copy-only' 'mailto:reader@example.org'
        if ($listener.Pending()) { throw 'Browser opened before explicit click' }
        [Windows.Forms.Clipboard]::SetText('untouched')
        Drag 339 84 339 84
        $end=[DateTime]::UtcNow.AddSeconds(25)
        $received=$false
        while (!$received -and [DateTime]::UtcNow -lt $end) {
            if (!$listener.Pending()) { Start-Sleep -Milliseconds 100; continue }
            $client=$listener.AcceptTcpClient()
            try {
                $client.ReceiveTimeout=3000
                $stream=$client.GetStream()
                $inputStream=[IO.StreamReader]::new($stream)
                $line=$inputStream.ReadLine()
                while ($inputStream.ReadLine()) {}
                $response=[Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: text/plain`r`nConnection: close`r`nContent-Length: 2`r`n`r`nOK")
                $stream.Write($response,0,$response.Length)
                $received=$line -ceq "GET $path HTTP/1.1"
            } catch [IO.IOException] { continue }
            finally { $client.Dispose() }
        }
        if (!$received) { throw 'No matching request from the default browser' }
        Verify 'default browser GET path and query, clipboard unchanged' 'untouched'
    } finally { Stop-Reader $p }
} finally { $listener.Stop() }
