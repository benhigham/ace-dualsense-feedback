# Stands in for ACE in the recorder's test: creates the three pages and writes known values to them.
param([double]$Drive = 8, [double]$Pause = 3)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.IO.MemoryMappedFiles;
using System.Text;
using System.Threading;

public static class FakeAce {
  static void Text(MemoryMappedViewAccessor v, int at, string s) {
    byte[] b = Encoding.ASCII.GetBytes(s);
    v.WriteArray(at, b, 0, b.Length);
  }

  public static int Run(double drive, double pause) {
    using (var pm = MemoryMappedFile.CreateNew("Local\\acevo_pmf_physics", 800))
    using (var gm = MemoryMappedFile.CreateNew("Local\\acevo_pmf_graphics", 4900))
    using (var sm = MemoryMappedFile.CreateNew("Local\\acevo_pmf_static", 208))
    using (var p = pm.CreateViewAccessor())
    using (var g = gm.CreateViewAccessor())
    using (var s = sm.CreateViewAccessor()) {
      Text(s, 0, "1.0"); Text(s, 15, "0.0.0-fake");
      Text(g, 3020, "SECRETFIRST"); Text(g, 3053, "SECRETLAST"); Text(g, 3086, "fake_car");
      g.Write(1872, (sbyte)3); g.Write(1874, (sbyte)5); g.Write(4, 2);
      var clock = Stopwatch.StartNew();
      int id = 0, gid = 0;
      while (clock.Elapsed.TotalSeconds < drive) {
        double t = clock.Elapsed.TotalSeconds;
        if (t * 333.0 < id) { Thread.SpinWait(50); continue; }
        id++;
        p.Write(8, 0.5f); p.Write(16, 3); p.Write(20, 5000 + id); p.Write(28, 100f);
        p.Write(640, -0.05f); p.Write(252, (id / 20) % 2 == 0 ? 1f : 0f);
        p.Write(0, id);
        if (t * 60.0 > gid) { gid++; g.Write(40, (ushort)5000); g.Write(0, gid); }
      }
      // A pause: status 3 at once, and values fade while the counter stays frozen.
      g.Write(4, 3);
      for (int i = 1; i <= 50; i++) { p.Write(28, 100f - 2 * i); Thread.Sleep(10); }
      Thread.Sleep((int)(pause * 1000));
      g.Write(4, 0);
      Thread.Sleep(300);
      return id;
    }
  }
}
'@
"frames written: $([FakeAce]::Run($Drive, $Pause))"
