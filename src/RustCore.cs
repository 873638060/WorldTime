using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;

// Load application-specific DLLs from this assembly's directory, never the CWD.
[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.AssemblyDirectory | DllImportSearchPath.System32)]

internal static partial class RustCore
{
    const string Native = "worldtime_core.dll";
    internal const long Unavailable = long.MinValue;
    internal static readonly string Profile = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "WorldTime-Dev", "0.8");

    [StructLayout(LayoutKind.Sequential)]
    struct Projection
    {
        public long Wall;
        public int Days, Daytime;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct SyncResult
    {
        internal long Ticks;
        internal int RetrySeconds, Synced;
    }

    [DllImport(Native, CallingConvention = CallingConvention.Cdecl)]
    static extern int wt_abi();
    [DllImport(Native, CallingConvention = CallingConvention.Cdecl)]
    static extern Projection wt_project(long utc, int offset, int local);
    [DllImport(Native, CallingConvention = CallingConvention.Cdecl)]
    static extern long wt_resolve(long wall, int count, int first, int last, int second);
    [DllImport(Native, CallingConvention = CallingConvention.Cdecl)]
    static extern int wt_validate([In] int[] rows, int count);
    [DllImport(Native, CallingConvention = CallingConvention.Cdecl, EntryPoint = "wt_query_ntp")]
    internal static extern long QueryNtp();
    [DllImport(Native, CallingConvention = CallingConvention.Cdecl, EntryPoint = "wt_apply_ntp")]
    internal static extern SyncResult ApplyNtp(int request, int current, long correction);

    internal static void EnsureReady()
    {
        // Validate the network entry point without sending a packet.
        Marshal.PrelinkAll(typeof(RustCore));
        if (IntPtr.Size != 8 || wt_abi() != 3 || !PlacementReady() || wt_project(0, 0, 0).Wall != 0 ||
            wt_resolve(0, 1, 0, 0, 0) != 0 || wt_validate(new int[0], 0) != 1 ||
            ApplyNtp(1, 1, Unavailable).RetrySeconds != 300)
            throw new InvalidOperationException("worldtime_core.dll 接口版本不匹配。");
    }

    // In R5 the reference paths are restricted to comparison tests.
    internal static bool Strict;
    internal static int Comparisons, Differences;
    static void Compare(bool equal, string operation)
    {
        Comparisons++;
        if (equal) return;
        Differences++;
        if (Strict) throw new InvalidOperationException("Rust comparison failed: " + operation);
        if (Differences != 1) return;
        try
        {
            Directory.CreateDirectory(Profile);
            File.AppendAllText(Path.Combine(Profile, "comparison.log"),
                DateTime.UtcNow.ToString("o") + " " + operation + Environment.NewLine);
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }

    internal static DateTimeOffset Project(DateTimeOffset instant, TimeZoneInfo zone, DateTimeOffset local)
    {
        int days; bool sun;
        return Project(instant, zone, local, out days, out sun);
    }

    internal static DateTimeOffset Project(DateTimeOffset instant, TimeZoneInfo zone, DateTimeOffset local,
        out int days, out bool sun)
    {
        var offset = zone.GetUtcOffset(instant);
        var projected = wt_project(instant.UtcTicks, (int)offset.TotalMinutes,
            (int)local.Offset.TotalMinutes);
        days = projected.Days;
        sun = projected.Daytime == 1;
        if (Strict || projected.Wall < 0)
        {
            var displayed = TimeZoneInfo.ConvertTime(instant, zone);
            Compare(projected.Wall == displayed.Ticks && days == (displayed.Date - local.Date).Days &&
                sun == (displayed.Hour >= 6 && displayed.Hour < 18), "project");
            if (projected.Wall < 0)
            {
                days = (displayed.Date - local.Date).Days;
                sun = displayed.Hour >= 6 && displayed.Hour < 18;
                return displayed;
            }
        }
        return new DateTimeOffset(projected.Wall, offset);
    }

    internal static DateTimeOffset? CheckWallTime(DateTime wall, TimeSpan[] offsets, bool second, DateTimeOffset? displayed)
    {
        long actual = wt_resolve(wall.Ticks, offsets.Length,
            offsets.Length == 0 ? 0 : (int)offsets[0].TotalMinutes,
            offsets.Length < 2 ? 0 : (int)offsets[1].TotalMinutes, second ? 1 : 0);
        if (Strict) Compare(actual == (displayed.HasValue ? displayed.Value.UtcTicks : -1), "resolve");
        if (actual < 0) return null;
        return new DateTimeOffset(wall, TimeSpan.FromTicks(wall.Ticks - actual));
    }

    internal static int CheckCities(City[] rows, int expected)
    {
        // Preserve .NET OrdinalIgnoreCase semantics for non-ASCII names.
        var groups = new Dictionary<string, int>(StringComparer.OrdinalIgnoreCase);
        int[] data = new int[checked(rows.Length * 2)];
        for (int i = 0; i < rows.Length; ++i)
        {
            int id;
            if (!groups.TryGetValue(rows[i].Name, out id))
                groups.Add(rows[i].Name, id = groups.Count);
            data[2 * i] = id;
            data[2 * i + 1] = rows[i].Pinned ? 1 : 0;
        }
        int result = wt_validate(data, rows.Length);
        if (Strict) Compare(result == expected, "cities");
        return result;
    }
}
