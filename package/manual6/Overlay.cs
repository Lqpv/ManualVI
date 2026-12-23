// Manual 6 in-game display: an always-on-top, click-through window drawn with per-pixel alpha, fed by the line
// manual6.dll keeps in Larp\logs\manual6-hud.txt:
//   <driving 0/1> <manual 0/1> <gear> <revs share> <rpm> <refused 0/1> <clutch 0/1> <AWD/RWD/FWD/-> <switched 0/1>
//   <km/h, -1 unknown> <top rpm> <throttle 0..1>
// Its look and place come from gauge.ini (Gauges.cs), read again whenever it changes. The in-game menu: Menu.cs. Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace Manual6
{
    public class Overlay : Form
    {
        [StructLayout(LayoutKind.Sequential)] struct PT { public int X, Y; public PT(int x, int y) { X = x; Y = y; } }
        [StructLayout(LayoutKind.Sequential)] struct SZ { public int W, H; public SZ(int w, int h) { W = w; H = h; } }
        [StructLayout(LayoutKind.Sequential, Pack = 1)] struct BLEND { public byte Op, Flags, Alpha, Format; }
        [DllImport("user32.dll")] static extern bool UpdateLayeredWindow(IntPtr h, IntPtr dst, ref PT pos, ref SZ size, IntPtr src, ref PT srcPos, int key, ref BLEND blend, int flags);
        [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
        [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr dc);
        [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
        [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
        [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr o);
        [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
        [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint flags);

        readonly string file;
        readonly Process game;
        readonly bool demo;
        readonly Rectangle screen;
        readonly Timer timer = new Timer { Interval = 16 };
        readonly Stopwatch clock = Stopwatch.StartNew();
        float dpi = 1;

        GaugeSettings set = GaugeSettings.Load();
        DateTime setTime = DateTime.MinValue;
        GaugeState target = new GaugeState(), shown = new GaugeState();
        string last = "";
        float fade;
        long lastTick, lastTop, lastSettings;
        MenuOverlay menu;
        PerfOverlay perf;
        UpdateOverlay update;
        HeightOverlay height;
        bool menuOpen;

        protected override CreateParams CreateParams
        {
            get
            {
                var cp = base.CreateParams;
                cp.ExStyle |= 0x80000 | 0x20 | 0x80 | 0x8000000; // layered, click-through, tool window, no activate
                return cp;
            }
        }

        public Overlay(string file, int gamePid, int screenNo, bool demo) : this(file, gamePid, screenNo, demo, "") { }

        // `version`: the mod's own, for the update note (empty: no check).
        public Overlay(string file, int gamePid, int screenNo, bool demo, string version)
        {
            this.file = file;
            this.demo = demo;
            try { if (gamePid > 0) game = Process.GetProcessById(gamePid); } catch { }
            screen = Screen.PrimaryScreen.Bounds;
            if (screenNo >= 1)
                foreach (var s in Screen.AllScreens)
                    if (s.DeviceName.EndsWith("DISPLAY" + screenNo)) screen = s.Bounds;
            using (var g = CreateGraphics()) dpi = g.DpiX / 96f;
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Fit();
            timer.Tick += delegate { Tick(); };
            Shown += delegate
            {
                // The menu's state beside the readings (Larp\logs\manual6-menu.txt).
                string menuFile = string.IsNullOrEmpty(file) ? "" : Path.Combine(Path.GetDirectoryName(Path.GetFullPath(file)), "manual6-menu.txt");
                menu = new MenuOverlay(menuFile, screen, dpi);
                menu.Show();
                // The performance panel's figures beside them too (manual6-perf.txt).
                string perfFile = string.IsNullOrEmpty(file) ? "" : Path.Combine(Path.GetDirectoryName(Path.GetFullPath(file)), "manual6-perf.txt");
                perf = new PerfOverlay(perfFile, screen);
                perf.Show();
                // The ride height's figures while its entry is shown in the garage (manual6-height.txt).
                string heightFile = string.IsNullOrEmpty(file) ? "" : Path.Combine(Path.GetDirectoryName(Path.GetFullPath(file)), "manual6-height.txt");
                height = new HeightOverlay(heightFile, screen, dpi);
                height.Show();
                // The custom window stickers: the user's files made ready for the mod (Stickers.cs).
                if (!demo) Stickers.Start();
                // The update note: asks GitHub once for the latest release (Update.cs).
                if (!string.IsNullOrEmpty(version))
                {
                    string noteFile = string.IsNullOrEmpty(file) ? "" : Path.Combine(Path.GetDirectoryName(Path.GetFullPath(file)), "manual6-update.txt");
                    update = new UpdateOverlay(version, noteFile, screen, dpi);
                    update.Show();
                }
                timer.Start();
                Tick();
            };
            FormClosed += delegate { if (menu != null) menu.Close(); if (perf != null) perf.Close(); if (update != null) update.Close(); if (height != null) height.Close(); };
        }

        float GaugeScale { get { return dpi * set.Size; } }

        // Window size and place from the settings.
        void Fit()
        {
            var ls = GaugeRenderer.LogicalSize(set.Style);
            int w = (int)Math.Ceiling(ls.Width * GaugeScale), h = (int)Math.Ceiling(ls.Height * GaugeScale);
            Bounds = new Rectangle(set.Place(screen, w, h), new Size(w, h));
        }

        void CheckSettings()
        {
            try
            {
                var t = File.Exists(GaugeSettings.FilePath) ? File.GetLastWriteTimeUtc(GaugeSettings.FilePath) : DateTime.MinValue;
                if (t == setTime) return;
                setTime = t;
                set = GaugeSettings.Load();
                Fit();
            }
            catch { }
        }

        static float F(string s) { float v; return float.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out v) ? v : 0; }

        void Read()
        {
            if (demo)
            {
                var d = GaugeState.Demo(clock.Elapsed.TotalSeconds);
                d.Trip = target.Trip;
                target = d;
                return;
            }
            string line = null;
            try { line = File.ReadAllText(file).Trim(); } catch { }
            if (string.IsNullOrEmpty(line) || line == last) return;
            last = line;
            var f = line.Split(' ');
            if (f.Length < 6) return;
            target.Driving = f[0] == "1"; target.Manual = f[1] == "1"; target.Gear = f[2];
            target.Rpm = F(f[4]); target.Refused = f[5] == "1";
            target.Clutch = f.Length >= 7 && f[6] == "1";
            target.Drive = f.Length >= 8 ? f[7] : "-";
            target.Switched = f.Length >= 9 && f[8] == "1";
            target.Speed = f.Length >= 10 ? F(f[9]) : -1;
            if (f.Length >= 11 && F(f[10]) > 1000) target.Top = F(f[10]);
            target.Throttle = f.Length >= 12 ? F(f[11]) : 0;
            target.Tc = f.Length >= 13 ? (int)F(f[12]) : 0;
            target.Launch = f.Length >= 14 ? (int)F(f[13]) : 0;
        }

        void Tick()
        {
            if (!demo && (game == null || game.HasExited)) { timer.Stop(); Close(); return; }
            long now = clock.ElapsedMilliseconds;
            // Quicker while the menu changes them.
            if (now - lastSettings >= (menuOpen ? 100 : 500)) { lastSettings = now; CheckSettings(); }
            Read();
            float dt = lastTick == 0 ? 0.016f : Math.Min(0.1f, (now - lastTick) / 1000f);
            lastTick = now;
            if (menu != null)
            {
                // The menu keeps off the gauge while it is shown, and off its panel too on the gauge's page.
                menu.Avoid = menu.GaugePage ? (perf != null ? Rectangle.Union(Bounds, perf.Area(Bounds, GaugeScale, set)) : Bounds)
                    : (target.Driving && set.Show) || demo ? Bounds : Rectangle.Empty;
                menuOpen = menu.Tick(now, dt, set);
            }
            float k = 1 - (float)Math.Exp(-dt * 14);
            shown.Driving = target.Driving; shown.Manual = target.Manual; shown.Gear = target.Gear; shown.Refused = target.Refused;
            shown.Clutch = target.Clutch; shown.Drive = target.Drive; shown.Switched = target.Switched; shown.Top = target.Top; shown.Ms = now; shown.Tc = target.Tc; shown.Launch = target.Launch;
            shown.Rpm += (target.Rpm - shown.Rpm) * k;
            shown.Speed = target.Speed < 0 ? -1 : (shown.Speed < 0 ? target.Speed : shown.Speed + (target.Speed - shown.Speed) * k);
            shown.Throttle += (target.Throttle - shown.Throttle) * k;
            if (target.Driving && target.Speed > 0) target.Trip += target.Speed * dt / 3600.0;
            shown.Trip = target.Trip;
            // Shown while driving (unless turned off) with the menu shut, and on the menu's gauge page, to see its changes.
            bool gaugePage = menu != null && menu.GaugePage;
            bool want = (target.Driving && set.Show && !menuOpen) || gaugePage;
            fade += ((want ? 1f : 0f) - fade) * (1 - (float)Math.Exp(-dt * 8));
            // The performance panel: with the gauge while driving (when it or its power row is on) unless the menu is
            // open over it, and on the performance rows of the menu's gauge page.
            bool perfPage = menu != null && menu.PerfPage;
            if (perf != null)
                perf.Tick(now, dt, (target.Driving && set.Show && (set.Perf || set.Power) && !menuOpen) || perfPage, Bounds, GaugeScale, set, menu != null ? menu.Lang : "ar");
            if (update != null) update.Tick(now, dt, target.Driving && set.Show, set, menu != null ? menu.Lang : "ar");
            if (height != null) height.Tick(now, dt, set, menu != null ? menu.Lang : "ar");
            if (fade < 0.01f && !want) { Present(null); return; }
            // Back on top of the game four times a second: a borderless full-screen game puts itself above us.
            if (now - lastTop >= 250)
            {
                lastTop = now;
                SetWindowPos(Handle, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 | 0x0040);
            }
            // On foot on the gauge page: made-up readings, to see the gauge move.
            var s = gaugePage && !target.Driving ? GaugeState.Demo(clock.Elapsed.TotalSeconds) : shown;
            using (var bmp = Render(set, s, Width, Height, GaugeScale, false)) Present(bmp);
        }

        public static Bitmap Render(GaugeSettings set, GaugeState s, int w, int h, float scale, bool backdrop)
        {
            var bmp = new Bitmap(w, h, PixelFormat.Format32bppPArgb);
            using (var g = Graphics.FromImage(bmp))
            {
                if (backdrop) g.Clear(Color.FromArgb(60, 70, 60));
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                g.ScaleTransform(scale, scale);
                GaugeRenderer.Draw(g, set, s);
            }
            return bmp;
        }

        // A picture of a style (for checking the drawing): made-up readings on a grey backdrop.
        public static void Shot(string style, string theme, string path)
        {
            var set = new GaugeSettings { Style = style, Theme = theme };
            var ls = GaugeRenderer.LogicalSize(style);
            var s = GaugeState.Demo(7.9);
            using (var bmp = Render(set, s, (int)ls.Width, (int)ls.Height, 1, true)) bmp.Save(path, ImageFormat.Png);
        }

        void Present(Bitmap bmp)
        {
            IntPtr screenDc = GetDC(IntPtr.Zero), memDc = CreateCompatibleDC(screenDc), hbmp = IntPtr.Zero, old = IntPtr.Zero;
            try
            {
                Bitmap b = bmp ?? new Bitmap(Math.Max(1, Width), Math.Max(1, Height), PixelFormat.Format32bppPArgb);
                hbmp = b.GetHbitmap(Color.FromArgb(0));
                old = SelectObject(memDc, hbmp);
                var size = new SZ(b.Width, b.Height); var src = new PT(0, 0); var pos = new PT(Left, Top);
                float alpha = Math.Max(0, Math.Min(1, fade)) * set.Opacity;
                var blend = new BLEND { Op = 0, Flags = 0, Alpha = (byte)(255 * alpha), Format = 1 };
                UpdateLayeredWindow(Handle, screenDc, ref pos, ref size, memDc, ref src, 0, ref blend, 2);
                if (bmp == null) b.Dispose();
            }
            finally
            {
                if (old != IntPtr.Zero) SelectObject(memDc, old);
                if (hbmp != IntPtr.Zero) DeleteObject(hbmp);
                DeleteDC(memDc);
                ReleaseDC(IntPtr.Zero, screenDc);
            }
        }
    }
}
