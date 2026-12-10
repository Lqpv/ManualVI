// Manual 6 gauges: the settings (%LOCALAPPDATA%\ManualVI\gauge.ini), the readings and the drawing of each style.
// Shared by the in-game display (Overlay.cs, through Gear-Overlay.ps1) and ManualVI.exe (its preview).
// C# 5 (the compilers that come with Windows). Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.IO;
using System.Text;

namespace Manual6
{
    public class GaugeSettings
    {
        public static readonly string[] Styles = { "dual", "round", "digital", "sport", "minimal" };
        public static readonly string[] Themes = { "purple", "blue", "red", "green", "white", "gold" };
        // Where on the screen: a corner or edge (br bottom right, bl, tr, tl, bc bottom centre, tc), or custom
        // (X, Y: dragged on ManualVI.exe's gauge page).
        public static readonly string[] Anchors = { "br", "bl", "tr", "tl", "bc", "tc" };
        public static readonly string[] UnitNames = { "kmh", "mph" };

        public string Style = "dual", Theme = "purple", Anchor = "br", Units = "kmh";
        public float X = -1, Y = -1;      // the gauge's centre as a share of the screen (Anchor custom)
        public float Size = 1, Opacity = 1;
        // Small moves from the place, in steps of half a percent of the screen: right (+) / left, up (+) / down.
        public int Dx, Dy;
        public const float Nudge = 0.005f;
        public bool Show = true;
        // The performance panel beside the gauge (Perf.cs).
        public bool Perf = true;

        public static string FilePath
        {
            get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ManualVI", "gauge.ini"); }
        }

        static float Num(string s, float d)
        {
            float v;
            return float.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out v) && !float.IsNaN(v) ? v : d;
        }

        public static GaugeSettings Load()
        {
            var g = new GaugeSettings();
            bool seenPlace = false, seenXY = false;
            try
            {
                if (!File.Exists(FilePath)) return g;
                foreach (var raw in File.ReadAllLines(FilePath))
                {
                    int i = raw.IndexOf('=');
                    if (i < 0) continue;
                    string k = raw.Substring(0, i).Trim().ToLowerInvariant(), v = raw.Substring(i + 1).Trim();
                    if (k == "place") seenPlace = true;
                    if (k == "style" && Array.IndexOf(Styles, v) >= 0) g.Style = v;
                    else if (k == "theme" && Array.IndexOf(Themes, v) >= 0) g.Theme = v;
                    else if (k == "x") { g.X = Num(v, -1); seenXY = true; }
                    else if (k == "y") { g.Y = Num(v, -1); seenXY = true; }
                    else if (k == "dx") g.Dx = (int)Math.Max(-80, Math.Min(80, Num(v, 0)));
                    else if (k == "dy") g.Dy = (int)Math.Max(-80, Math.Min(80, Num(v, 0)));
                    else if (k == "size") g.Size = Math.Max(0.5f, Math.Min(1.6f, Num(v, 1)));
                    else if (k == "opacity") g.Opacity = Math.Max(0.3f, Math.Min(1f, Num(v, 1)));
                    else if (k == "place" && (Array.IndexOf(Anchors, v) >= 0 || v == "custom")) g.Anchor = v;
                    else if (k == "units" && Array.IndexOf(UnitNames, v) >= 0) g.Units = v;
                    else if (k == "show") g.Show = v != "0";
                    else if (k == "perf") g.Perf = v != "0";
                }
                // Files from before "place": a dragged gauge kept its X and Y.
                if (!seenPlace && seenXY && g.X >= 0 && g.Y >= 0) g.Anchor = "custom";
            }
            catch { }
            return g;
        }

        public void Save()
        {
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(FilePath));
                var c = CultureInfo.InvariantCulture;
                File.WriteAllLines(FilePath, new[] {
                    "; ManualVI gauge (ManualVI.exe and the in-game menu write this; the game's display reads it while it runs)",
                    "style=" + Style, "theme=" + Theme, "place=" + Anchor,
                    "x=" + X.ToString("0.####", c), "y=" + Y.ToString("0.####", c),
                    "size=" + Size.ToString("0.##", c), "opacity=" + Opacity.ToString("0.##", c),
                    "units=" + Units, "show=" + (Show ? "1" : "0"), "dx=" + Dx, "dy=" + Dy, "perf=" + (Perf ? "1" : "0") });
            }
            catch { }
        }

        public GaugeSettings Copy() { return (GaugeSettings)MemberwiseClone(); }

        // The window's top left on a screen, for a gauge of `w` x `h` pixels.
        public Point Place(Rectangle screen, int w, int h)
        {
            float cx, cy;
            if (Anchor == "custom" && X >= 0 && Y >= 0) { cx = X * screen.Width; cy = Y * screen.Height; }
            else
            {
                string a = Anchor == "custom" ? "br" : Anchor;
                cx = a[1] == 'l' ? w / 2f + 24 : a[1] == 'c' ? screen.Width / 2f : screen.Width - w / 2f - 24;
                cy = a[0] == 't' ? h / 2f + 24 : screen.Height - h / 2f - 110;
            }
            cx += Dx * Nudge * screen.Width;
            cy -= Dy * Nudge * screen.Height;
            int x = (int)Math.Round(cx - w / 2f), y = (int)Math.Round(cy - h / 2f);
            x = Math.Max(0, Math.Min(screen.Width - w, x));
            y = Math.Max(0, Math.Min(screen.Height - h, y));
            return new Point(screen.X + x, screen.Y + y);
        }
    }

    public class GaugeState
    {
        public bool Driving, Manual, Refused, Clutch, Switched;
        // Traction control: 0 off, 1 on, 2 holding the throttle back (its lamp flashes).
        public int Tc;
        // Launch control: 0 off, 1 ready, 2 holding the revs (its lamp shows then, in the TC lamp's place).
        public int Launch;
        public string Gear = "N", Drive = "-";
        public float Rpm, Top = 7000, Speed = -1, Throttle;
        public double Trip;
        public long Ms;

        public GaugeState Copy() { return (GaugeState)MemberwiseClone(); }

        // Made-up readings that drive through the gears, for previews.
        public static GaugeState Demo(double t)
        {
            var s = new GaugeState { Driving = true, Manual = true, Drive = "RWD", Switched = true, Top = 7000, Tc = 1 };
            int gi = (int)(t / 3) % 6;
            float up = (float)((t % 3) / 3);
            s.Gear = (gi + 1).ToString();
            s.Rpm = 1500 + up * 5700;
            s.Throttle = 0.4f + 0.6f * up;
            s.Clutch = up < 0.08f;
            s.Speed = 20 + gi * 38 + up * 40;
            s.Trip = 12.4 + t / 60;
            s.Ms = (long)(t * 1000);
            return s;
        }
    }

    public class Theme
    {
        public Color Rim1, Rim2, Face1, Face2, Accent, Needle, Digits;

        public static Theme Get(string name)
        {
            switch (name)
            {
                case "blue": return Make(60, 210, 255, 40, 90, 255, 22, 44, 78, 5, 10, 22, 90, 220, 255, 255, 80, 90, 90, 220, 255);
                case "red": return Make(255, 80, 80, 150, 16, 36, 56, 18, 24, 12, 5, 8, 255, 100, 100, 255, 240, 240, 255, 120, 100);
                case "green": return Make(150, 255, 90, 30, 170, 100, 22, 46, 30, 5, 14, 8, 150, 255, 110, 255, 150, 50, 170, 255, 110);
                case "white": return Make(240, 240, 245, 140, 140, 152, 36, 36, 42, 8, 8, 10, 235, 235, 245, 255, 90, 40, 255, 175, 70);
                case "gold": return Make(255, 218, 120, 200, 128, 40, 44, 34, 18, 10, 8, 4, 255, 206, 96, 255, 90, 60, 255, 196, 90);
                default: return Make(176, 140, 255, 255, 150, 96, 48, 38, 74, 14, 12, 22, 176, 140, 255, 255, 110, 70, 255, 150, 96);
            }
        }

        static Theme Make(params int[] v)
        {
            return new Theme
            {
                Rim1 = Color.FromArgb(v[0], v[1], v[2]), Rim2 = Color.FromArgb(v[3], v[4], v[5]),
                Face1 = Color.FromArgb(v[6], v[7], v[8]), Face2 = Color.FromArgb(v[9], v[10], v[11]),
                Accent = Color.FromArgb(v[12], v[13], v[14]), Needle = Color.FromArgb(v[15], v[16], v[17]),
                Digits = Color.FromArgb(v[18], v[19], v[20])
            };
        }
    }

    public static class GaugeRenderer
    {
        static readonly Color Yellow = Color.FromArgb(255, 204, 64), Red = Color.FromArgb(255, 72, 72), Green = Color.FromArgb(110, 230, 140),
            Blue = Color.FromArgb(110, 200, 255), Ink = Color.FromArgb(14, 12, 22), Lamp = Color.FromArgb(70, 70, 80);

        // Logical size of each style (pixels at 100 %, before the size setting).
        public static SizeF LogicalSize(string style)
        {
            switch (style)
            {
                case "round": return new SizeF(280, 300);
                case "digital": return new SizeF(320, 160);
                case "sport": return new SizeF(430, 150);
                case "minimal": return new SizeF(230, 92);
                default: return new SizeF(520, 296);
            }
        }

        [ThreadStatic] static string unit;

        public static void Draw(Graphics g, GaugeSettings set, GaugeState s)
        {
            var t = Theme.Get(set.Theme);
            unit = set.Units == "mph" ? "mph" : "km/h";
            if (set.Units == "mph" && s.Speed > 0)
            {
                var m = s.Copy();
                m.Speed = s.Speed * 0.621371f;
                s = m;
            }
            switch (set.Style)
            {
                case "round": Round(g, t, s); break;
                case "digital": Digital(g, t, s); break;
                case "sport": Sport(g, t, s); break;
                case "minimal": Minimal(g, t, s); break;
                default: Dual(g, t, s); break;
            }
            TcLamp(g, set.Style, s);
        }

        // Where the LAUNCH lamp goes: ending where the TC lamp ends, but after the MANUAL lamp on the sport
        // gauge and above the speed on the digital one (beside the rpm it would cover it).
        static RectangleF LaunchPlace(string style, float x, float y, float w, float lw, float h)
        {
            if (style == "sport") return new RectangleF(x, y, lw, h);
            if (style == "digital") return new RectangleF(120, 8, lw, h);
            return new RectangleF(x + w - lw, y, lw, h);
        }

        // The traction control lamp in the gauge's top corner: dim while on, amber and flashing while it
        // holds the throttle back; none while off.
        static void TcLamp(Graphics g, string style, GaugeState s)
        {
            if (s.Tc <= 0 && s.Launch < 2) return;
            var size = LogicalSize(style);
            float w = style == "minimal" ? 26 : 30, h = style == "minimal" ? 13 : 15, x, y;
            switch (style)
            {
                case "digital": x = 276; y = 76; break;    // beside the rpm, under the lamps
                case "sport": x = 82; y = 54; break;       // after the MANUAL lamp
                case "minimal": x = 98; y = 64; break;     // under the speed
                case "round": x = size.Width - w - 16; y = 16; break;
                default: x = size.Width - w - 14; y = 10; break;
            }
            bool on = s.Tc >= 2 && (s.Ms / 120) % 2 == 0;
            if (s.Launch >= 2)
            {
                // Holding the revs: a green LAUNCH lamp, wider, ending where the TC lamp ends.
                float lw = w * 2.2f;
                bool lit = (s.Ms / 250) % 2 == 0;
                using (var f = Fnt(h * 0.62f, true))
                    Pill(g, LaunchPlace(style, x, y, w, lw, h), "LAUNCH", lit ? Color.FromArgb(110, 230, 140) : Color.FromArgb(150, 40, 120, 70), Ink, f);
                return;
            }
            using (var f = Fnt(h * 0.68f, true))
                Pill(g, new RectangleF(x, y, w, h), "TC", on ? Color.FromArgb(255, 170, 40) : Color.FromArgb(150, 70, 70, 80), on ? Ink : Color.FromArgb(200, 255, 255, 255), f);
        }

        // ---- Pieces ---------------------------------------------------------------------------------------
        static Color A(int a, Color c) { return Color.FromArgb(a, c); }
        static Font Fnt(float px, bool bold) { return new Font("Segoe UI", px, bold ? FontStyle.Bold : FontStyle.Regular, GraphicsUnit.Pixel); }
        static Font Mono(float px) { return new Font("Consolas", px, FontStyle.Bold, GraphicsUnit.Pixel); }

        static void Centre(Graphics g, string s, Font f, Color c, float x, float y)
        {
            using (var b = new SolidBrush(c))
            using (var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center })
                g.DrawString(s, f, b, x, y, sf);
        }

        static void Text(Graphics g, string s, Font f, Color c, RectangleF r, StringAlignment align)
        {
            using (var b = new SolidBrush(c))
            using (var sf = new StringFormat { Alignment = align, LineAlignment = StringAlignment.Center, FormatFlags = StringFormatFlags.NoWrap })
                g.DrawString(s, f, b, r, sf);
        }

        static PointF At(float cx, float cy, float r, float deg)
        {
            double a = deg * Math.PI / 180;
            return new PointF(cx + (float)(Math.Cos(a) * r), cy + (float)(Math.Sin(a) * r));
        }

        static GraphicsPath Rounded(RectangleF r, float rad)
        {
            var p = new GraphicsPath();
            float d = Math.Min(rad * 2, Math.Min(r.Width, r.Height));
            p.AddArc(r.X, r.Y, d, d, 180, 90);
            p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
            p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
            p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
            p.CloseFigure();
            return p;
        }

        // A dark panel with a rim in the theme's colours.
        static void Panel(Graphics g, Theme t, RectangleF r, float rad)
        {
            using (var sh = Rounded(new RectangleF(r.X + 2, r.Y + 5, r.Width, r.Height), rad))
            using (var b = new SolidBrush(Color.FromArgb(90, 0, 0, 0))) g.FillPath(b, sh);
            using (var p = Rounded(r, rad))
            using (var b = new LinearGradientBrush(r, t.Rim1, t.Rim2, 20f)) g.FillPath(b, p);
            var inner = new RectangleF(r.X + 3, r.Y + 3, r.Width - 6, r.Height - 6);
            using (var p = Rounded(inner, rad - 2))
            using (var b = new LinearGradientBrush(inner, t.Face1, t.Face2, 90f)) g.FillPath(b, p);
        }

        static void Pill(Graphics g, RectangleF r, string text, Color fill, Color fg, Font f)
        {
            using (var p = new GraphicsPath())
            {
                float d = r.Height;
                p.AddArc(r.X, r.Y, d, d, 90, 180); p.AddArc(r.Right - d, r.Y, d, d, 270, 180); p.CloseFigure();
                using (var b = new SolidBrush(fill)) g.FillPath(b, p);
            }
            Centre(g, text, f, fg, r.X + r.Width / 2, r.Y + r.Height / 2 + 0.5f);
        }

        static Color GearColour(GaugeState s, Theme t)
        {
            return s.Refused ? Red : s.Clutch ? Yellow : s.Gear == "R" ? Color.FromArgb(255, 150, 96) : s.Gear == "N" ? Color.FromArgb(200, 200, 210) : Green;
        }

        static string Unit { get { return unit ?? "km/h"; } }

        static string SpeedText(GaugeState s) { return s.Speed < 0 ? "--" : ((int)Math.Round(s.Speed)).ToString(); }
        static bool ShiftNow(GaugeState s) { return s.Top > 0 && s.Rpm >= s.Top * 0.9f; }
        static bool Blink(GaugeState s) { return (s.Ms / 90) % 2 == 0; }

        static void Lamps(Graphics g, GaugeState s, float cx, float y, float scale)
        {
            using (var f = Fnt(11 * scale, true))
            {
                float w = 64 * scale, cw = 72 * scale, h = 18 * scale, gap = 8 * scale;
                float total = w + gap + cw + (s.Drive != "-" ? gap + w : 0), x = cx - total / 2;
                Pill(g, new RectangleF(x, y, w, h), s.Manual ? "MANUAL" : "AUTO", s.Manual ? Yellow : Lamp, s.Manual ? Ink : Color.White, f);
                x += w + gap;
                Pill(g, new RectangleF(x, y, cw, h), "CLUTCH", s.Clutch ? Yellow : Color.FromArgb(55, 255, 255, 255), s.Clutch ? Ink : Color.FromArgb(140, 255, 255, 255), f);
                x += cw + gap;
                if (s.Drive != "-") Pill(g, new RectangleF(x, y, w, h), s.Drive, s.Switched ? Blue : Lamp, s.Switched ? Ink : Color.White, f);
            }
        }

        // A round dial: face, rim in the theme's colours, ticks and numbers over a 240 degree sweep.
        static void Dial(Graphics g, Theme t, float cx, float cy, float r, float max, float major, int minorPerMajor, float labelDiv, float redFrom, float value)
        {
            const float start = 150, sweep = 240;
            using (var sh = new GraphicsPath())
            {
                sh.AddEllipse(cx - r - 10, cy - r - 6, 2 * r + 20, 2 * r + 20);
                using (var pb = new PathGradientBrush(sh) { CenterColor = Color.FromArgb(150, 0, 0, 0), SurroundColors = new[] { Color.FromArgb(0, 0, 0, 0) } })
                    g.FillPath(pb, sh);
            }
            var rim = new RectangleF(cx - r, cy - r, 2 * r, 2 * r);
            using (var b = new LinearGradientBrush(rim, t.Rim1, t.Rim2, 45f)) g.FillEllipse(b, rim);
            var face = new RectangleF(cx - r + 5, cy - r + 5, 2 * r - 10, 2 * r - 10);
            using (var path = new GraphicsPath())
            {
                path.AddEllipse(face);
                using (var pb = new PathGradientBrush(path) { CenterPoint = new PointF(cx, cy - r * 0.35f), CenterColor = t.Face1, SurroundColors = new[] { t.Face2 } })
                    g.FillPath(pb, path);
            }
            if (redFrom < max)
            {
                float a0 = start + sweep * redFrom / max;
                using (var pen = new Pen(Color.FromArgb(220, 230, 50, 60), 7f)) g.DrawArc(pen, cx - r + 15, cy - r + 15, 2 * r - 30, 2 * r - 30, a0, start + sweep - a0);
            }
            float lit = Math.Max(0, Math.Min(1, value / max));
            if (lit > 0.002f)
                using (var pen = new Pen(A(160, value >= redFrom ? Red : t.Accent), 3f))
                    g.DrawArc(pen, cx - r + 11, cy - r + 11, 2 * r - 22, 2 * r - 22, start, sweep * lit);
            int minors = (int)Math.Round(max / major) * minorPerMajor;
            using (var fn = Fnt(r * 0.15f, true))
                for (int i = 0; i <= minors; i++)
                {
                    float v = max * i / minors, deg = start + sweep * i / minors;
                    bool big = i % minorPerMajor == 0, red = v >= redFrom - 0.001f;
                    Color c = red ? Red : Color.FromArgb(235, 235, 245);
                    using (var pen = new Pen(c, big ? 2.6f : 1.2f))
                        g.DrawLine(pen, At(cx, cy, r - 12, deg), At(cx, cy, r - (big ? 26 : 19), deg));
                    if (big)
                    {
                        var p = At(cx, cy, r - 40, deg);
                        Centre(g, ((int)Math.Round(v / labelDiv)).ToString(), fn, red ? Red : Color.White, p.X, p.Y);
                    }
                }
            float nd = start + sweep * Math.Max(0, Math.Min(1.04f, value / max));
            var tip = At(cx, cy, r - 16, nd);
            var tail = At(cx, cy, -r * 0.16f, nd);
            using (var glow = new Pen(A(70, t.Needle), 9f) { StartCap = LineCap.Round, EndCap = LineCap.Round }) g.DrawLine(glow, tail, tip);
            using (var pen = new Pen(t.Needle, 3.2f) { StartCap = LineCap.Round, EndCap = LineCap.Triangle }) g.DrawLine(pen, tail, tip);
            float hub = r * 0.11f;
            using (var b = new LinearGradientBrush(new RectangleF(cx - hub, cy - hub, 2 * hub, 2 * hub), Color.FromArgb(90, 80, 110), Color.FromArgb(20, 18, 30), 90f))
                g.FillEllipse(b, cx - hub, cy - hub, 2 * hub, 2 * hub);
            using (var pen = new Pen(A(160, t.Accent), 1.5f)) g.DrawEllipse(pen, cx - hub, cy - hub, 2 * hub, 2 * hub);
        }

        static void DigitBox(Graphics g, string text, Color c, float cx, float y, float w, float h, float px)
        {
            var box = new RectangleF(cx - w / 2, y, w, h);
            using (var b = new SolidBrush(Color.FromArgb(230, 8, 6, 14))) g.FillRectangle(b, box);
            using (var pen = new Pen(A(120, c), 1f)) g.DrawRectangle(pen, box.X, box.Y, box.Width, box.Height);
            using (var f = Mono(px)) Centre(g, text, f, c, cx, y + h / 2 + 0.5f);
        }

        static void ShiftLights(Graphics g, GaugeState s, float cx, float y, float step, float d)
        {
            bool shift = ShiftNow(s), blink = Blink(s);
            for (int i = -2; i <= 2; i++)
            {
                Color c = shift ? (blink ? Red : Color.FromArgb(60, 255, 255, 255))
                    : s.Rpm >= s.Top * (0.6f + 0.06f * (i + 2)) ? (i < 1 ? Green : i < 2 ? Yellow : Red) : Color.FromArgb(45, 255, 255, 255);
                using (var b = new SolidBrush(c)) g.FillEllipse(b, cx + i * step - d / 2, y - d / 2, d, d);
            }
        }

        static void BigGear(Graphics g, GaugeState s, Theme t, float cx, float cy, float px)
        {
            Color gc = GearColour(s, t);
            using (var f = Fnt(px, true))
            {
                Centre(g, s.Gear, f, A(60, gc), cx + px * 0.025f, cy + px * 0.05f);
                Centre(g, s.Gear, f, gc, cx, cy);
            }
        }

        static void Tach(Graphics g, Theme t, GaugeState s, float tx, float ty, float tr, bool speedInside)
        {
            float max = (float)Math.Ceiling(s.Top / 1000f) + 1, redFrom = s.Top * 0.88f;
            if (max < 6) max = 6;
            Dial(g, t, tx, ty, tr, max * 1000, 1000, 4, 1000, redFrom, s.Rpm);
            using (var f = Fnt(10, true)) Centre(g, "x1000 rpm", f, A(170, Color.White), tx, ty - 44);
            ShiftLights(g, s, tx, ty - 72, 13, 8);
            BigGear(g, s, t, tx, ty + 2, 64);
            if (speedInside)
            {
                DigitBox(g, SpeedText(s) + " " + Unit, t.Digits, tx, ty + 44, 100, 20, 13);
            }
            else DigitBox(g, ((int)s.Rpm).ToString("0000"), t.Accent, tx, ty + 44, 80, 20, 13);
            using (var pen = new Pen(Color.FromArgb(50, 255, 255, 255), 5f) { StartCap = LineCap.Round, EndCap = LineCap.Round }) g.DrawArc(pen, tx - 92, ty - 92, 184, 184, 58, 64);
            if (s.Throttle > 0.01f)
                using (var pen = new Pen(Green, 5f) { StartCap = LineCap.Round, EndCap = LineCap.Round }) g.DrawArc(pen, tx - 92, ty - 92, 184, 184, 122, -64 * Math.Min(1, s.Throttle));
            using (var f = Fnt(9, true)) Centre(g, "THR", f, A(150, Color.White), tx, ty + 80);
        }

        // ---- Styles -----------------------------------------------------------------------------------------
        // Speedometer and rev counter side by side.
        static void Dual(Graphics g, Theme t, GaugeState s)
        {
            float sx = 132, sy = 138, sr = 112;
            Dial(g, t, sx, sy, sr, 280, 40, 4, 1, 1000, Math.Max(0, s.Speed));
            using (var f = Fnt(11, true)) Centre(g, Unit, f, A(170, Color.White), sx, sy - 40);
            using (var f = Fnt(30, true)) Centre(g, SpeedText(s), f, Color.White, sx, sy + 46);
            DigitBox(g, s.Trip.ToString("0000.0", CultureInfo.InvariantCulture), t.Digits, sx, sy + 66, 88, 20, 13);
            Tach(g, t, s, 388, 136, 124, false);
            Lamps(g, s, 260, 274, 1);
        }

        // One rev counter, the speed in it.
        static void Round(Graphics g, Theme t, GaugeState s)
        {
            Tach(g, t, s, 140, 136, 124, true);
            Lamps(g, s, 140, 276, 0.92f);
        }

        // A dark panel: the gear large, the speed, rpm in digits and a segmented rev bar.
        static void Digital(Graphics g, Theme t, GaugeState s)
        {
            var r = new RectangleF(6, 4, 308, 150);
            Panel(g, t, r, 18);
            // Gear in its own box.
            var gb = new RectangleF(18, 16, 88, 96);
            using (var p = Rounded(gb, 12)) using (var b = new SolidBrush(Color.FromArgb(150, 0, 0, 0))) g.FillPath(b, p);
            BigGear(g, s, t, gb.X + gb.Width / 2, gb.Y + gb.Height / 2 + 2, 72);
            using (var f = Fnt(10, true)) Centre(g, "GEAR", f, A(150, Color.White), gb.X + gb.Width / 2, gb.Y + 9);
            // Speed and rpm.
            using (var f = Fnt(50, true)) Text(g, SpeedText(s), f, Color.White, new RectangleF(112, 10, 130, 64), StringAlignment.Far);
            using (var f = Fnt(13, true)) Text(g, Unit, f, A(170, Color.White), new RectangleF(246, 44, 60, 22), StringAlignment.Near);
            using (var f = Mono(18)) Text(g, ((int)s.Rpm).ToString("0000"), f, t.Digits, new RectangleF(118, 74, 124, 26), StringAlignment.Far);
            using (var f = Fnt(12, true)) Text(g, "rpm", f, A(170, Color.White), new RectangleF(246, 76, 60, 22), StringAlignment.Near);
            // Rev bar: 24 segments.
            bool shift = ShiftNow(s), blink = Blink(s);
            int n = 24;
            float x0 = 18, y0 = 120, w = 284, seg = w / n;
            float share = s.Top > 0 ? s.Rpm / (s.Top * 1.05f) : 0;
            for (int i = 0; i < n; i++)
            {
                float at = (i + 1f) / n;
                Color on = at > 0.84f ? Red : at > 0.64f ? Yellow : t.Accent;
                Color c = shift ? (blink ? Red : Color.FromArgb(40, 255, 255, 255)) : at <= share + 0.001f ? on : Color.FromArgb(38, 255, 255, 255);
                using (var b = new SolidBrush(c)) g.FillRectangle(b, x0 + i * seg + 1, y0, seg - 3, 14);
            }
            // Lamps top right.
            using (var f = Fnt(9, true))
            {
                Pill(g, new RectangleF(250, 14, 52, 14), s.Manual ? "MANUAL" : "AUTO", s.Manual ? Yellow : Lamp, s.Manual ? Ink : Color.White, f);
                if (s.Clutch) Pill(g, new RectangleF(250, 30, 52, 14), "CLUTCH", Yellow, Ink, f);
                else if (s.Drive != "-") Pill(g, new RectangleF(250, 30, 52, 14), s.Drive, s.Switched ? Blue : Lamp, s.Switched ? Ink : Color.White, f);
            }
            // Throttle: a thin bar under the rev bar.
            using (var b = new SolidBrush(Color.FromArgb(40, 255, 255, 255))) g.FillRectangle(b, x0, 138, w - 2, 4);
            using (var b = new SolidBrush(Green)) g.FillRectangle(b, x0, 138, (w - 2) * Math.Max(0, Math.Min(1, s.Throttle)), 4);
        }

        // A row of shift lights over a strip: speed, gear, rpm (a racing wheel's display).
        static void Sport(Graphics g, Theme t, GaugeState s)
        {
            // Lights.
            bool shift = ShiftNow(s), blink = Blink(s);
            int n = 15;
            float lx0 = 40, lw = 350, step = lw / (n - 1);
            float share = s.Top > 0 ? s.Rpm / s.Top : 0;
            var bar = new RectangleF(20, 6, 390, 34);
            using (var p = Rounded(bar, 17)) using (var b = new SolidBrush(Color.FromArgb(220, 8, 6, 14))) g.FillPath(b, p);
            for (int i = 0; i < n; i++)
            {
                float at = 0.55f + 0.45f * i / (n - 1);
                Color on = i < 5 ? Green : i < 10 ? Yellow : Red;
                Color c = shift ? (blink ? Blue : Color.FromArgb(40, 255, 255, 255)) : share >= at ? on : Color.FromArgb(40, 255, 255, 255);
                float x = lx0 + i * step;
                if (c.A > 200)
                    using (var gl = new SolidBrush(A(70, c))) g.FillEllipse(gl, x - 11, 23 - 11, 22, 22);
                using (var b = new SolidBrush(c)) g.FillEllipse(b, x - 7, 23 - 7, 14, 14);
            }
            // Strip.
            var r = new RectangleF(10, 46, 410, 98);
            Panel(g, t, r, 16);
            var gb = new RectangleF(170, 52, 90, 86);
            using (var p = Rounded(gb, 12)) using (var b = new SolidBrush(Color.FromArgb(160, 0, 0, 0))) g.FillPath(b, p);
            BigGear(g, s, t, 215, 97, 70);
            using (var f = Fnt(40, true)) Centre(g, SpeedText(s), f, Color.White, 92, 88);
            using (var f = Fnt(11, true)) Centre(g, Unit, f, A(160, Color.White), 92, 120);
            using (var f = Mono(30)) Centre(g, ((int)s.Rpm).ToString(), f, t.Digits, 338, 88);
            using (var f = Fnt(11, true)) Centre(g, "rpm", f, A(160, Color.White), 338, 120);
            using (var f = Fnt(9, true))
            {
                Pill(g, new RectangleF(22, 54, 54, 14), s.Manual ? "MANUAL" : "AUTO", s.Manual ? Yellow : Lamp, s.Manual ? Ink : Color.White, f);
                if (s.Clutch) Pill(g, new RectangleF(354, 54, 54, 14), "CLUTCH", Yellow, Ink, f);
                else if (s.Drive != "-") Pill(g, new RectangleF(354, 54, 54, 14), s.Drive, s.Switched ? Blue : Lamp, s.Switched ? Ink : Color.White, f);
            }
        }

        // Small: the gear in a ring, the speed, a thin rev bar.
        static void Minimal(Graphics g, Theme t, GaugeState s)
        {
            var r = new RectangleF(4, 6, 222, 80);
            Panel(g, t, r, 40);
            float cx = 46, cy = 46, rr = 32;
            using (var b = new LinearGradientBrush(new RectangleF(cx - rr, cy - rr, 2 * rr, 2 * rr), t.Rim1, t.Rim2, 45f)) g.FillEllipse(b, cx - rr, cy - rr, 2 * rr, 2 * rr);
            using (var b = new SolidBrush(t.Face2)) g.FillEllipse(b, cx - rr + 4, cy - rr + 4, 2 * rr - 8, 2 * rr - 8);
            float share = s.Top > 0 ? Math.Max(0, Math.Min(1, s.Rpm / s.Top)) : 0;
            Color rc = ShiftNow(s) ? (Blink(s) ? Red : Yellow) : share > 0.84f ? Red : t.Accent;
            using (var pen = new Pen(rc, 4f) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                if (share > 0.01f) g.DrawArc(pen, cx - rr + 2, cy - rr + 2, 2 * rr - 4, 2 * rr - 4, 135, 270 * share);
            BigGear(g, s, t, cx, cy + 1, 36);
            using (var f = Fnt(38, true)) Text(g, SpeedText(s), f, Color.White, new RectangleF(84, 14, 90, 48), StringAlignment.Far);
            using (var f = Fnt(12, true)) Text(g, Unit, f, A(170, Color.White), new RectangleF(176, 34, 46, 20), StringAlignment.Near);
            using (var f = Mono(12)) Text(g, ((int)s.Rpm) + " rpm", f, t.Digits, new RectangleF(84, 58, 134, 18), StringAlignment.Far);
            if (s.Clutch)
                using (var f = Fnt(9, true)) Pill(g, new RectangleF(88, 62, 46, 13), "CLUTCH", Yellow, Ink, f);
        }
    }
}
