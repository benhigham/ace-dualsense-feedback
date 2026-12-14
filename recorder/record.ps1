<#
Throwaway ACE telemetry recorder (wayfinder ticket #7).

  powershell -ExecutionPolicy Bypass -File record.ps1

Opens ACE's three telemetry pages read-only. It never creates a page, never writes to ACE and never
touches the controller. The driver's first name and surname are blanked before anything is saved.

Keep this file ASCII and the C# at version 5: Windows PowerShell 5.1 needs both.
#>
param(
  [string]$Label,
  [int]$Seconds = 0,
  [string]$OutDir = (Join-Path $PSScriptRoot 'recordings'),
  [string]$GameProcess = 'AssettoCorsaEVO'
)

$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Collections.Concurrent;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public class AceRecorder {
  const uint FILE_MAP_READ = 4;

  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern IntPtr OpenFileMappingW(uint access, bool inherit, string name);
  [DllImport("kernel32", SetLastError = true)]
  static extern IntPtr MapViewOfFile(IntPtr map, uint access, uint hi, uint lo, UIntPtr bytes);
  [DllImport("kernel32")] static extern bool UnmapViewOfFile(IntPtr view);
  [DllImport("kernel32")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32")]
  static extern UIntPtr VirtualQuery(IntPtr addr, out MemInfo info, UIntPtr len);
  [DllImport("kernel32", EntryPoint = "RtlMoveMemory")]
  static extern void CopyMemory(IntPtr dst, IntPtr src, UIntPtr len);
  [DllImport("msvcrt", CallingConvention = CallingConvention.Cdecl)]
  static extern int memcmp(IntPtr a, IntPtr b, UIntPtr len);
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern IntPtr CreateWaitableTimerExW(IntPtr sec, string name, uint flags, uint access);
  [DllImport("kernel32")]
  static extern bool SetWaitableTimer(
    IntPtr h, ref long due, int period, IntPtr cb, IntPtr arg, bool resume);
  [DllImport("kernel32")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("winmm")] static extern uint timeBeginPeriod(uint ms);
  [DllImport("winmm")] static extern uint timeEndPeriod(uint ms);
  [DllImport("kernel32")] static extern IntPtr GetCurrentProcess();
  [DllImport("kernel32")]
  static extern bool SetProcessInformation(IntPtr p, int cls, ref Throttle info, int size);

  [StructLayout(LayoutKind.Sequential)]
  struct MemInfo {
    public IntPtr BaseAddress, AllocationBase;
    public uint AllocationProtect, Partition;
    public UIntPtr RegionSize;
    public uint State, Protect, Type, Pad;
  }

  [StructLayout(LayoutKind.Sequential)]
  struct Throttle { public uint Version, ControlMask, StateMask; }

  class Frame {
    public byte Type; public long Ticks; public int IdBefore, IdAfter, Length; public byte[] Data;
  }

  class Page {
    public byte Type; public string Name; public int Every;
    public IntPtr Map, View, Scratch, Last; public int Size; public bool HasLast;
    public int LastError = -1; public bool SeenWithoutGame;
    public ConcurrentBag<byte[]> Pool = new ConcurrentBag<byte[]>();
  }

  // Page types 0 to 2, then 3 for text events.
  readonly Page[] pages = {
    new Page { Type = 0, Name = "Local\\acevo_pmf_physics", Every = 1 },
    new Page { Type = 1, Name = "Local\\acevo_pmf_graphics", Every = 1 },
    new Page { Type = 2, Name = "Local\\acevo_pmf_static", Every = 100 }
  };

  // Graphics page: driver_name[33] and driver_surname[33], directly before car_model[33].
  const int NameOffset = 3020, NameLength = 66, CarModelOffset = 3086;

  readonly string gameProcess;
  readonly BlockingCollection<Frame> queue = new BlockingCollection<Frame>();
  readonly Stopwatch clock = Stopwatch.StartNew();
  readonly Stream output;
  Thread poller, writer, watcher;
  volatile bool stopping, gameRunning;
  volatile int gamePid;

  public long Polls, PhysicsFrames, GraphicsFrames, Missed, MidCopy, MaxGapTicks;
  public volatile int Status = -1, Gear, Rpm, AbsLevel, TcLevel, EscLevel;
  public volatile float Speed;
  public volatile string CarModel = "", LastEvent = "", Failure;
  public bool GameRunning { get { return gameRunning; } }
  public bool PagesOpen { get { return pages[0].View != IntPtr.Zero; } }
  public double Elapsed { get { return clock.Elapsed.TotalSeconds; } }
  public double MaxGapMs { get { return MaxGapTicks * 1000.0 / Stopwatch.Frequency; } }

  public AceRecorder(string path, string headerJson, string gameProcess) {
    this.gameProcess = gameProcess;
    output = new BufferedStream(
      new GZipStream(new FileStream(path, FileMode.CreateNew), CompressionLevel.Fastest), 1 << 16);
    byte[] header = Encoding.UTF8.GetBytes(headerJson);
    output.Write(Encoding.ASCII.GetBytes("ACETREC1"), 0, 8);
    output.Write(BitConverter.GetBytes(header.Length), 0, 4);
    output.Write(header, 0, header.Length);
  }

  public void Start() {
    CheckGame();
    writer = new Thread(Write); writer.Start();
    watcher = new Thread(Watch); watcher.IsBackground = true; watcher.Start();
    poller = new Thread(Poll); poller.Priority = ThreadPriority.Highest; poller.Start();
  }

  public void Stop() {
    stopping = true;
    poller.Join();
    Event("recorder stopped");
    queue.CompleteAdding();
    writer.Join();
    output.Dispose();
  }

  void Event(string text) {
    LastEvent = text;
    byte[] b = Encoding.UTF8.GetBytes(text);
    queue.Add(new Frame { Type = 3, Ticks = clock.ElapsedTicks, Length = b.Length, Data = b });
  }

  void Write() {
    try {
      foreach (Frame f in queue.GetConsumingEnumerable()) {
        output.WriteByte(f.Type);
        output.Write(BitConverter.GetBytes(f.Ticks), 0, 8);
        output.Write(BitConverter.GetBytes(f.IdBefore), 0, 4);
        output.Write(BitConverter.GetBytes(f.IdAfter), 0, 4);
        output.Write(BitConverter.GetBytes(f.Length), 0, 4);
        output.Write(f.Data, 0, f.Length);
        if (f.Type < 3) pages[f.Type].Pool.Add(f.Data);
      }
    } catch (Exception e) { Failure = "Could not save: " + e.Message; }
  }

  void CheckGame() {
    Process[] found = Process.GetProcessesByName(gameProcess);
    int pid = found.Length > 0 ? found[0].Id : 0;
    foreach (Process p in found) p.Dispose();
    if (pid == gamePid) return;
    gamePid = pid;
    gameRunning = pid != 0;
    Event(gameRunning ? "game process started or found" : "game process exited");
  }

  void Watch() {
    while (!stopping) {
      // A process can exit while we look at it. The next check sorts it out.
      try { CheckGame(); } catch (InvalidOperationException) { }
      Thread.Sleep(200);
    }
  }

  // Holding a page open keeps it alive after ACE exits, so only hold pages while ACE is running.
  void TryOpen(Page p) {
    IntPtr map = OpenFileMappingW(FILE_MAP_READ, false, p.Name);
    if (map == IntPtr.Zero) {
      int err = Marshal.GetLastWin32Error();
      if (err != p.LastError) Event(p.Name + " not available, error " + err);
      p.LastError = err;
      p.SeenWithoutGame = false;
      return;
    }
    p.LastError = -1;
    if (!gameRunning) {
      CloseHandle(map);
      if (!p.SeenWithoutGame) Event(p.Name + " exists although the game is not running");
      p.SeenWithoutGame = true;
      return;
    }
    IntPtr view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, UIntPtr.Zero);
    if (view == IntPtr.Zero) {
      Event(p.Name + " could not be mapped, error " + Marshal.GetLastWin32Error());
      CloseHandle(map);
      return;
    }
    MemInfo info;
    VirtualQuery(view, out info, (UIntPtr)(uint)Marshal.SizeOf(typeof(MemInfo)));
    p.Size = (int)Math.Min(info.RegionSize.ToUInt64(), 65536UL);
    p.Scratch = Marshal.AllocHGlobal(p.Size);
    p.Last = Marshal.AllocHGlobal(p.Size);
    p.HasLast = false;
    p.Pool = new ConcurrentBag<byte[]>();
    p.Map = map;
    p.View = view;
    Event(p.Name + " opened, size " + info.RegionSize.ToUInt64());
  }

  void ClosePage(Page p) {
    if (p.View == IntPtr.Zero) return;
    UnmapViewOfFile(p.View);
    CloseHandle(p.Map);
    Marshal.FreeHGlobal(p.Scratch);
    Marshal.FreeHGlobal(p.Last);
    p.View = p.Map = IntPtr.Zero;
    Event(p.Name + " closed by recorder");
  }

  static float Float(IntPtr p, int offset) {
    return BitConverter.ToSingle(BitConverter.GetBytes(Marshal.ReadInt32(p, offset)), 0);
  }

  int lastPhysicsId;

  void Sample(Page p) {
    int before = Marshal.ReadInt32(p.View);
    CopyMemory(p.Scratch, p.View, (UIntPtr)(uint)p.Size);
    Thread.MemoryBarrier();
    int after = Marshal.ReadInt32(p.View);
    long now = clock.ElapsedTicks;

    if (p.Type == 1 && p.Size >= NameOffset + NameLength)
      for (int i = 0; i < NameLength; i++) Marshal.WriteByte(p.Scratch, NameOffset + i, 0);

    // Compare whole pages: ACE changes values while the counter is frozen during a pause.
    if (p.HasLast && memcmp(p.Scratch, p.Last, (UIntPtr)(uint)p.Size) == 0) return;

    if (p.Type == 0) {
      int id = Marshal.ReadInt32(p.Scratch);
      int step = id - lastPhysicsId;
      if (p.HasLast && step > 1 && step < 10000) Missed += step - 1;
      lastPhysicsId = id;
      if (before != after) MidCopy++;
      PhysicsFrames++;
      Gear = Marshal.ReadInt32(p.Scratch, 16);
      Rpm = Marshal.ReadInt32(p.Scratch, 20);
      Speed = Float(p.Scratch, 28);
    } else if (p.Type == 1) {
      GraphicsFrames++;
      int status = Marshal.ReadInt32(p.Scratch, 4);
      if (status != Status) { Status = status; Event("status " + status); }
      if (p.Size >= CarModelOffset + 33) {
        TcLevel = (sbyte)Marshal.ReadByte(p.Scratch, 1872);
        AbsLevel = (sbyte)Marshal.ReadByte(p.Scratch, 1874);
        EscLevel = (sbyte)Marshal.ReadByte(p.Scratch, 1875);
        if (GraphicsFrames % 60 == 1) {
          byte[] name = new byte[33];
          Marshal.Copy(new IntPtr(p.Scratch.ToInt64() + CarModelOffset), name, 0, 33);
          int end = Array.IndexOf(name, (byte)0);
          CarModel = Encoding.ASCII.GetString(name, 0, end < 0 ? 33 : end);
        }
      }
    }

    byte[] data;
    if (!p.Pool.TryTake(out data) || data.Length != p.Size) data = new byte[p.Size];
    Marshal.Copy(p.Scratch, data, 0, p.Size);
    queue.Add(new Frame {
      Type = p.Type, Ticks = now, IdBefore = before, IdAfter = after, Length = p.Size, Data = data
    });
    IntPtr swap = p.Last; p.Last = p.Scratch; p.Scratch = swap;
    p.HasLast = true;
  }

  void Poll() {
    // 4 is ProcessPowerThrottling. Ask Windows not to slow us down behind a full-screen game:
    // flag 1 is execution speed, flag 4 (Windows 11) is ignoring our timer resolution.
    Throttle t = new Throttle { Version = 1, ControlMask = 5, StateMask = 0 };
    if (!SetProcessInformation(GetCurrentProcess(), 4, ref t, Marshal.SizeOf(typeof(Throttle)))) {
      t.ControlMask = 1;
      SetProcessInformation(GetCurrentProcess(), 4, ref t, Marshal.SizeOf(typeof(Throttle)));
    }
    timeBeginPeriod(1);
    IntPtr timer = CreateWaitableTimerExW(IntPtr.Zero, null, 2, 0x1F0003);
    Event(timer == IntPtr.Zero ? "timer: sleep" : "timer: high resolution");
    try {
      long period = Stopwatch.Frequency / 1000, next = clock.ElapsedTicks, previous = next;
      long nextOpen = 0, goneSince = -1;
      int openPid = 0;
      while (!stopping) {
        long now = clock.ElapsedTicks;
        if (PagesOpen && now - previous > MaxGapTicks) MaxGapTicks = now - previous;
        previous = now;

        bool lost = gamePid != openPid;
        if (lost && goneSince < 0) goneSince = now;
        if (lost && (openPid == 0 || now - goneSince > 3 * Stopwatch.Frequency)) {
          foreach (Page p in pages) { ClosePage(p); p.LastError = -1; }
          openPid = gamePid;
          goneSince = -1;
          nextOpen = 0;
        }
        if (now >= nextOpen) {
          foreach (Page p in pages)
            if (p.View == IntPtr.Zero && (!lost || openPid == gamePid)) TryOpen(p);
          nextOpen = now + Stopwatch.Frequency / 10;
        }

        foreach (Page p in pages)
          if (p.View != IntPtr.Zero && Polls % p.Every == 0) Sample(p);
        Polls++;

        next += period;
        long wait = next - clock.ElapsedTicks;
        if (wait <= 0) {
          if (wait < -20 * period) next = clock.ElapsedTicks;
        } else if (timer != IntPtr.Zero) {
          long due = -(wait * 10000000L / Stopwatch.Frequency);
          SetWaitableTimer(timer, ref due, 0, IntPtr.Zero, IntPtr.Zero, false);
          WaitForSingleObject(timer, 100);
        } else {
          Thread.Sleep(1);
        }
      }
    } catch (Exception e) {
      Failure = "Recording stopped: " + e.Message;
    } finally {
      foreach (Page p in pages) ClosePage(p);
      if (timer != IntPtr.Zero) CloseHandle(timer);
      timeEndPeriod(1);
    }
  }
}
'@

$drives = @(
  , @('pilot', 'Any car. Sit 10 s, drive about 2 min with one hard stop and one kerb, pause 5 s, resume, leave to the menu.')
  , @('amg-idle', 'AMG GT2, parked, engine on. 30 s: steer fully left then right, press each pedal fully, rev the engine.')
  , @('amg-lap', 'AMG GT2. One clean lap with your normal settings.')
  , @('amg-abs-on', 'AMG GT2, ABS on. Three full stops from about 150 km/h in a straight line.')
  , @('amg-abs-off', 'AMG GT2, ABS 0. Three full stops from about 150 km/h, locking the wheels.')
  , @('amg-tc-on', 'AMG GT2, TC on, stability control off. Five full-throttle launches or slow corner exits.')
  , @('amg-tc-off', 'AMG GT2, TC 0, stability control off. Five full-throttle launches or slow corner exits.')
  , @('amg-kerbs-left', 'AMG GT2, vibration on. Left wheels only: flat, raised and sausage kerbs if there are any.')
  , @('amg-kerbs-right', 'AMG GT2, vibration on. Right wheels only, same kerbs as before if you can.')
  , @('amg-kerbs-no-vibration', 'AMG GT2, Vibrations and Rumble Effects at 0. Left then right kerbs. Turn them back on after.')
  , @('amg-slide', 'AMG GT2, TC 0, stability control off. Several slides, held as long as you can.')
  , @('amg-gears', 'AMG GT2, manual gears. Hold every gear on the limiter for 3 s, including third. Then downshift through them all.')
  , @('amg-collision-light', 'AMG GT2, damage 100%. Stop, then touch a wall gently.')
  , @('amg-collision-heavy', 'AMG GT2, damage 100%. Hit a wall hard.')
  , @('amg-collision-no-damage', 'AMG GT2, damage 0%. Touch a wall gently, then hit one hard.')
  , @('amg-pause', 'AMG GT2. While driving: pause 10 s, resume 10 s, alt-tab 10 s, back 10 s. Then open the setup page for 10 s, then the main menu for 10 s.')
  , @('amg-replay', 'AMG GT2. Watch a replay for 30 s, including a pause and a rewind.')
  , @('amg-quit', 'Close ACE first. Start this, start ACE, drive 30 s, quit ACE normally, wait 10 s.')
  , @('amg-kill', 'Close ACE first. Start this, start ACE, drive 30 s, end ACE in Task Manager, wait 10 s.')
  , @('i30n', 'Hyundai i30 N manual. One lap, two hard stops, two launches with TC off, every gear to the limiter.')
  , @('rs3', 'Audi RS 3, manual gears. One lap, two hard stops, two launches with TC off, every gear to the limiter.')
  , @('junior', 'Alfa Romeo Junior Elettrica. One lap, two hard stops, two full-throttle launches, top speed.')
  , @('caterham', 'Caterham Academy. One lap, two stops locking the wheels, two launches, every gear to the limiter.')
)

$statusNames = @{ -1 = 'no data'; 0 = 'off'; 1 = 'replay'; 2 = 'live'; 3 = 'paused' }

function Invoke-Recording([string]$Name, [int]$Limit) {
  $safe = $Name -replace '[^A-Za-z0-9-]', '-'
  $path = Join-Path $OutDir ('{0}-{1:yyyyMMdd-HHmmss}.acetrec' -f $safe, (Get-Date))
  $header = @{
    label = $safe
    startedUtc = (Get-Date).ToUniversalTime().ToString('o')
    ticksPerSecond = [Diagnostics.Stopwatch]::Frequency
    windows = [Environment]::OSVersion.Version.ToString()
    blanked = 'graphics bytes 3020 to 3085 (driver name and surname)'
  } | ConvertTo-Json -Compress

  $r = New-Object AceRecorder $path, $header, $GameProcess
  $r.Start()
  try {
    while ($true) {
      Start-Sleep -Milliseconds 250
      if ($r.Failure) { break }
      $line = if (-not $r.GameRunning) { 'waiting for ACE to start' }
      elseif (-not $r.PagesOpen) { "ACE is running, no telemetry yet ($($r.LastEvent))" }
      else {
        '{0} | {1} | gear {2} | {3:0} km/h | ABS {4} TC {5} ESC {6} | missed {7}' -f `
          $statusNames[$r.Status], $r.CarModel, ($r.Gear - 1), $r.Speed, $r.AbsLevel, `
          $r.TcLevel, $r.EscLevel, $r.Missed
      }
      $line = '{0,5:0}s  {1}' -f $r.Elapsed, $line
      if ($Limit -gt 0) {
        Write-Host $line
        if ($r.Elapsed -ge $Limit) { break }
        Start-Sleep -Seconds 2
      } else {
        $width = [Math]::Max(20, [Console]::WindowWidth - 1)
        Write-Host ("`r" + $line.PadRight($width).Substring(0, $width)) -NoNewline
        if ([Console]::KeyAvailable -and [Console]::ReadKey($true).Key -eq 'Enter') { break }
      }
    }
  } finally {
    $r.Stop()
    Write-Host ''
  }
  if ($r.Failure) { Write-Host $r.Failure -ForegroundColor Red }
  Write-Host ('Saved {0} ({1:0.0} MB)' -f $path, ((Get-Item $path).Length / 1MB))
  Write-Host ('{0} physics and {1} graphics frames, {2} missed, longest gap {3:0.0} ms, {4:0} polls/s' -f `
      $r.PhysicsFrames, $r.GraphicsFrames, $r.Missed, $r.MaxGapMs, ($r.Polls / $r.Elapsed))
  if ($r.PhysicsFrames -eq 0) {
    Write-Host 'No telemetry was recorded. Keep this file and send me the last message shown.' -ForegroundColor Yellow
    Write-Host "Last message: $($r.LastEvent)"
  }
}

New-Item -ItemType Directory -Force $OutDir | Out-Null

if ($Label) {
  Invoke-Recording $Label $Seconds
  return
}

while ($true) {
  Write-Host ''
  for ($i = 0; $i -lt $drives.Count; $i++) {
    $stamp = '-????????-??????.acetrec'
    $done = if (Test-Path (Join-Path $OutDir ($drives[$i][0] + $stamp))) { 'x' } else { ' ' }
    Write-Host ('[{0}] {1,2}  {2}' -f $done, ($i + 1), $drives[$i][0])
  }
  Write-Host 'Set damage to 0% unless the drive says otherwise.'
  $choice = Read-Host 'Number to record, or q to quit'
  if ($choice -eq 'q') { return }
  $n = 0
  if (-not [int]::TryParse($choice, [ref]$n) -or $n -lt 1 -or $n -gt $drives.Count) { continue }
  $drive = $drives[$n - 1]
  Write-Host ''
  Write-Host $drive[1] -ForegroundColor Cyan
  Read-Host 'Press Enter to start recording' | Out-Null
  Write-Host 'Recording. Switch to ACE and drive, then come back here and press Enter to stop.'
  Invoke-Recording $drive[0] 0
}
