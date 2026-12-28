using System;
using System.IO;

partial class Clock
{
    static void Require(bool value, string label)
    {
        if (!value) throw new InvalidOperationException(label);
    }

    static void CheckSyncState()
    {
        var now = new DateTime(2026, 1, 15, 3, 0, 0, DateTimeKind.Utc);
        var state = new SyncState();
        var first = state.Begin().Value;
        Require(state.Busy && !state.Begin().HasValue, "Concurrent sync");
        state.Complete(first, -1234567, now);
        Require(!state.Busy && state.OffsetTicks == -1234567 && state.Last == now &&
            state.Next == now.AddMinutes(30), "Signed offset and success schedule");

        foreach (long delayed in new[] { 12345L, RustCore.Unavailable })
        {
            int stale = state.Begin().Value;
            state.Reset();
            Require(!state.Begin().HasValue && state.OffsetTicks == 0, "Resume while pending");
            state.Complete(stale, delayed, now);
            Require(state.OffsetTicks == 0 && state.Last == DateTime.MinValue &&
                state.Next == DateTime.MinValue && !state.Busy, "Stale network result");
        }
        state.Complete(state.Begin().Value, 0, now);
        Require(state.Last == now && state.Next == now.AddMinutes(30), "Zero is a successful sample");
        state.Complete(state.Begin().Value, 9876543, now);
        state.Complete(state.Begin().Value, RustCore.Unavailable, now);
        Require(state.OffsetTicks == 0 && state.Last == DateTime.MinValue &&
            state.Next == now.AddMinutes(5), "Offline fallback");
    }

    static void CheckCore()
    {
        TestCities();
        var zones = TimeZoneInfo.GetSystemTimeZones();
        var utc = new DateTimeOffset(2026, 1, 15, 3, 0, 0, TimeSpan.Zero).AddTicks(1234567);
        foreach (var zone in zones)
        {
            for (int month = 0; month < 12; month++)
            {
                var instant = utc.AddMonths(month);
                RustCore.Project(instant, zone, instant.ToLocalTime());
                var wall = DateTime.SpecifyKind(instant.DateTime, DateTimeKind.Unspecified);
                WorldClockFlyout.Resolve(wall, zone, false);
                WorldClockFlyout.Resolve(wall, zone, true);
            }
        }
        var la = City.Defaults()[1].Zone;
        foreach (var date in new[] { new DateTime(2026, 3, 8), new DateTime(2026, 11, 1) })
            for (int m = 0; m < 240; m++)
                foreach (bool second in new[] { false, true })
                    WorldClockFlyout.Resolve(date.AddMinutes(m), la, second);

        foreach (int mins in new[] { 0, 359, 360, 1079, 1080, 1439 })
        {
            var t = new DateTimeOffset(2026, 1, 1, 0, 0, 0, TimeSpan.Zero).AddMinutes(mins);
            RustCore.Project(t, TimeZoneInfo.Utc, t);
        }
        foreach (int offset in new[] { -720, 345, 840 })
        {
            var t = utc.Date.AddHours(11);
            var instant = new DateTimeOffset(t, TimeSpan.Zero);
            var zone = TimeZoneInfo.CreateCustomTimeZone("Test", TimeSpan.FromMinutes(offset), "Test", "Test");
            RustCore.Project(instant, zone, instant.ToOffset(TimeSpan.FromMinutes(offset == 840 ? -720 : 840)));
        }
        var rows = City.Defaults();
        rows[0].Name = "ABC";
        rows[1].Name = "abc";
        try { City.Validate(rows); throw new Exception("Accepted a duplicate city"); }
        catch (ArgumentException) { }
        try { City.Validate(new City[0]); throw new Exception("Accepted empty list"); }
        catch (ArgumentException) { }
        CheckSyncState();
        Require(RustCore.Differences == 0 && RustCore.Comparisons >= zones.Count * 36 + 960, "Shadow comparisons");
        CheckPrimaryEngine();
        File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "core-test.txt"),
            "PASS: Rust ABI 3; Windows zones=" + zones.Count + "; comparisons=" + RustCore.Comparisons +
            "; differences=" + RustCore.Differences + "; DST, cities, NTP state, stale replies, offline recovery");
    }

    static void CheckPrimaryEngine()
    {
        int before = RustCore.Comparisons;
        RustCore.Strict = false;
        try
        {
            TestCities();
            int days, x; bool sun, edge;
            var instant = new DateTimeOffset(2026, 1, 15, 3, 0, 0, TimeSpan.Zero);
            var t = RustCore.Project(instant, City.Defaults()[1].Zone, instant, out days, out sun);
            Require(days == -1 && !sun && t.Hour == 19 && t.UtcTicks == instant.Ticks, "Direct clock");
            var region = new System.Drawing.Rectangle(0, 0, 1000, 48);
            var icons = new System.Collections.Generic.List<System.Drawing.Rectangle> {
                new System.Drawing.Rectangle(700, 0, 100, 48)
            };
            var anchor = new SnapAnchor();
            Require(anchor.Resolve(610, 80, region, icons) == 612 &&
                anchor.Resolve(0, 140, region, icons) == 552, "Direct anchor");
            Require(PairFit(region, icons, 180, 640, false, out x, out edge) &&
                x == 512 && !edge, "Direct pair");
            Require(RustCore.Comparisons == before, "Reference path executed in live mode");
        }
        finally { RustCore.Strict = true; }
    }

    // Explicit diagnostic only. Do not persist the offset or modify the system.
    static void ProbeNtp()
    {
        var state = new SyncState();
        state.Complete(state.Begin().Value, RustCore.QueryNtp(), DateTime.UtcNow);
        var status = state.Last == DateTime.MinValue ? "OFFLINE: retry in 300 seconds" :
            "PASS: offset ms=" + TimeSpan.FromTicks(state.OffsetTicks).TotalMilliseconds.ToString("0.000") +
            ", retry in 1800 seconds";
        File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "ntp-probe.txt"), status);
        if (state.Last == DateTime.MinValue) Environment.ExitCode = 2;
    }
}
