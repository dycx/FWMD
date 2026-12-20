# Run only on a dedicated interactive Windows test desktop. Drives the mouse.
[CmdletBinding()]
param([ValidateRange(5,120)][int]$Seconds=60,
      [string]$Reader="kit/MoRead.exe",
      [string]$OutDir="evidence",
      [switch]$Baseline)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path $Reader).Path
$root=(Resolve-Path .).Path
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
if (!(Test-Path samples/mixed-01.md)) {
    ./kit/MoRead-Corpus.exe samples 1
    if ($LASTEXITCODE) { throw 'Fixture generation failed' }
}
Get-FileHash $exe | Select-Object -ExpandProperty Hash | Set-Content "$OutDir/build.txt"
if (-not ("MoReadTurns" -as [type])) {
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Drawing;
using System.Threading;
using System.Globalization;
using System.Runtime.InteropServices;
using System.IO;

public static class MoReadTurns {
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h,IntPtr dc);
    [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr dst,int x,int y,int w,int height,IntPtr src,int sx,int sy,uint op);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr dc,int[] bmi,int usage,out IntPtr pixels,IntPtr file,int offset);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc,IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern bool GdiFlush();
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h,ref Point p);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern void mouse_event(uint f,int x,int y,int data,UIntPtr extra);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out Rectangle r);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr h);
    [DllImport("winmm.dll")] static extern int timeBeginPeriod(int ms);
    [DllImport("winmm.dll")] static extern int timeEndPeriod(int ms);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int n);
    static void MouseMove(int x,int y) {
        int w=GetSystemMetrics(0), h=GetSystemMetrics(1);
        mouse_event(0xA001,(x*65536+w/2)/w,(y*65536+h/2)/h,0,UIntPtr.Zero);
    }
    static void Mouse(uint f,int data) {mouse_event(f,0,0,data,UIntPtr.Zero);}
    static void Wait(Stopwatch clock,double t) {
        while(clock.Elapsed.TotalMilliseconds<t) {
            if(t-clock.Elapsed.TotalMilliseconds>2) Thread.Sleep(1);
            else Thread.SpinWait(30);
        }
    }
    static void Check(IntPtr h) {
        if(GetForegroundWindow()!=h) throw new Exception("Reader lost focus");
    }
    public static void Run(IntPtr h,string mode,int seconds,string dir,bool baseline) {
        IntPtr old=SetThreadDpiAwarenessContext(new IntPtr(-4));
        timeBeginPeriod(1);
        try {
            Point p=Point.Empty; Rectangle r;
            if(!ClientToScreen(h,ref p)||!GetClientRect(h,out r)||r.Width!=1280||r.Height!=800)
                throw new Exception("Invalid client rectangle");
            double scale=GetDpiForWindow(h)/96.0;
            bool drag=mode=="drag";
            int x=p.X+(drag?1280-(int)(7*scale):730);
            int y=p.Y+(drag?(int)(79*scale):400);
            SetForegroundWindow(h);
            Thread.Sleep(150);
            Check(h);
            SetCursorPos(x,y);
            Thread.Sleep(100);
            // Read pixels from the visible client DC, before the virtual
            // desktop compositor. No hooks, application timers or redraw messages.
            // Include the varying line numbers at the start of each code
            // and table row. The remainder of the corpus repeats verbatim.
            int left=285,top=85;
            const int width=760,height=500;
            {
                int[] buf=new int[width*height];
                double[] samples=new double[seconds*180+10];
                double[] changes=new double[samples.Length];
                double[] events=new double[seconds*125];
                int[] values=new int[events.Length];
                int count=0,frames=0; uint last=0;
                Exception failure=null;
                bool finished=false;
                var sw=new Stopwatch();
                var sender=new Thread(delegate() {
                    try {
                        if(drag) Mouse(2,0);
                        sw.Start();
                        for(int i=0;i<events.Length;i++) {
                            Wait(sw,8*i);
                            Check(h);
                            events[i]=sw.Elapsed.TotalMilliseconds;
                            if(drag) {
                                // 1.2 s per leg. Sweep through both old half-thumb dead zones.
                                int j=Math.Abs(i%300-150);
                                int bottom=p.Y+790;
                                values[i]=bottom-((bottom-y)*j+75)/150;
                                // Absolute Win32 input, without coalescing by the virtual display driver.
                                MouseMove(x,values[i]);
                            } else {
                                values[i]=((i*8/250)%2==0)?-120:120;
                                Mouse(0x800,values[i]);
                            }
                        }
                    } catch(Exception e) {failure=e;}
                    finally {if(drag) Mouse(4,0); Volatile.Write(ref finished,true);}
                });
                IntPtr src=GetDC(h);
                if(src==IntPtr.Zero)throw new Exception("No client DC");
                // Allocate once. Flush the GDI batch before reading the DIB.
                IntPtr dc=CreateCompatibleDC(src),dib=IntPtr.Zero,oldBitmap=IntPtr.Zero,pixels;
                try {
                    int[] header={40,width,-height,(32<<16)|1,0,0,0,0,0,0};
                    dib=CreateDIBSection(src,header,0,out pixels,IntPtr.Zero,0);
                    if(dc==IntPtr.Zero||dib==IntPtr.Zero)throw new Exception("Probe allocation failed");
                    oldBitmap=SelectObject(dc,dib);
                    if(oldBitmap==IntPtr.Zero)throw new Exception("Probe selection failed");
                    sender.Start();
                    while(!Volatile.Read(ref finished) && count<samples.Length) {
                        if(!sw.IsRunning) { Thread.Yield(); continue; }
                        if(!BitBlt(dc,0,0,width,height,src,left,top,0x00cc0020)||!GdiFlush())
                            throw new Exception("Client capture failed");
                        double now=sw.Elapsed.TotalMilliseconds;
                        Marshal.Copy(pixels,buf,0,buf.Length);
                        uint sum=2166136261;
                        unchecked {for(int k=0;k<buf.Length;k+=7) sum=(sum^(uint)buf[k])*16777619;}
                        if(count>0 && last!=sum) changes[frames++]=now;
                        last=sum; samples[count++]=now;
                        Wait(sw, Math.Max(count*6.25,now+1));
                    }
                } finally {
                    if(oldBitmap!=IntPtr.Zero)SelectObject(dc,oldBitmap);
                    if(dib!=IntPtr.Zero)DeleteObject(dib);
                    if(dc!=IntPtr.Zero)DeleteDC(dc);
                    ReleaseDC(h,src);
                    if(sender.IsAlive)sender.Join();
                }
                if(failure!=null)throw failure;
                if(frames==0)throw new Exception("No screen changes");
                using(var w=new StreamWriter(Path.Combine(dir,mode+".csv"))) {
                    w.WriteLine("input_ms,value,sample_ms,change_ms");
                    for(int i=0;i<Math.Max(events.Length,count);i++) {
                        w.WriteLine("{0},{1},{2},{3}",i<events.Length?Fmt(events[i]):"",i<events.Length?values[i].ToString():"",
                            i<count?Fmt(samples[i]):"",i<frames?Fmt(changes[i]):"");
                    }
                }
                Console.WriteLine("{0} DPI={1} events={2} samples={3} changes={4}",mode,scale*96,events.Length,count,frames);
                Gaps("input",events,events.Length);
                Gaps("samples",samples,count);
                int gaps=Gaps("changes",changes,frames);
                if(!baseline && gaps!=0)throw new Exception("Update gap >25 ms. Inspect the input and sampling timestamps.");
                if(count<seconds*150 || frames<seconds*60) throw new Exception("Insufficient sample or change rate");
            }
        } finally {timeEndPeriod(1); SetThreadDpiAwarenessContext(old);}
    }
    static string Fmt(double n){return n.ToString("F3",CultureInfo.InvariantCulture);}
    static int Gaps(string name,double[] t,int n) {
        if(n<2)return 0;
        double[] gap=new double[n-1];int longCount=0;
        double max=0,at=0;
        for(int i=1;i<n;i++){
            double d=t[i]-t[i-1]; gap[i-1]=d;
            if(d>25)longCount++;
            if(d>max){max=d;at=t[i];}
        }
        Array.Sort(gap);
        Console.WriteLine("{0} p95={1} p99={2} max={3} at={4} gt25={5}",name,Fmt(gap[(n-1)*95/100]),Fmt(gap[(n-1)*99/100]),Fmt(max),Fmt(at),longCount);
        return longCount;
    }
}
'@
}
$problems=@()
foreach ($mode in 'reverse') {
    $p=Start-Process $exe -ArgumentList 'samples/mixed-01.md' -PassThru -RedirectStandardError "$OutDir/trace.log"
    try {
        Start-Sleep -Seconds 2
        $p.Refresh()
        $cpu=$p.CPU
        [MoReadTurns]::Run($p.MainWindowHandle,$mode,$Seconds,(Join-Path $root $OutDir),[bool]$Baseline)
        $p.Refresh()
        Write-Host "CPU seconds $($p.CPU-$cpu)"
    } catch {
        $problems += "$mode - $_"
        Write-Warning $problems[-1]
    } finally {
        if (!$p.HasExited) {
            [void]$p.CloseMainWindow()
            if (!$p.WaitForExit(5000)) { $p.Kill() }
        }
        $p.Dispose()
    }
}
if ($problems.Count) { throw ($problems -join [Environment]::NewLine) }
