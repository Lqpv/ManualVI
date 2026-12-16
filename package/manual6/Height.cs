// ManualVI ride height: while one of the three entries of the garage's "Suspensions" row is shown (front,
// rear, both), three squares above its name say the heights, drawn as the garage draws its paint samples:
// the entry shown has the white frame. Up and down are a preview: a height not set yet (buy button or
// Enter) is written in amber, with the keys that set it beside the squares. manual6.dll keeps
// Larp\logs\manual6-height.txt:
// `shown=<0/1> front=<cm> rear=<cm> end=<0 front, 1 rear, 2 both; 3 front, 4 rear wheel position> car=<0/1>
// set_front=<cm> set_rear=<cm> axle_front=<cm> axle_rear=<cm> set_axle_front=<cm> set_axle_rear=<cm>`.
// The "Wheel Position" row's two entries (end 3 and 4) get two squares: how far each axle is moved
// forward (more) or back. So do the "Camber" row's (end 5 and 6; `camber_front=`, `camber_rear=` and their
// `set_` twins, tenths of a degree, less than nothing leans the tops in) and the "Wheel Spacing" row's
// (end 7 and 8; `space_front=`, `space_rear=`, centimetres out).
// Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace Manual6
{
    public class HeightState
    {
        public bool Shown, Car;
        public int Front, Rear, End, SetFront, SetRear, AxleFront, AxleRear, SetAxleFront, SetAxleRear;
        public int CamberFront, CamberRear, SetCamberFront, SetCamberRear, SpaceFront, SpaceRear, SetSpaceFront, SetSpaceRear;

        // The file's line: `key=value` words; what is missing or unreadable stays 0.
        public static HeightState Parse(string line)
        {
            var s = new HeightState();
            foreach (var w in (line ?? "").Split(new[] { ' ', '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries))
            {
                int i = w.IndexOf('=');
                int v;
                if (i <= 0 || !int.TryParse(w.Substring(i + 1), out v)) continue;
                switch (w.Substring(0, i))
                {
                    case "shown": s.Shown = v == 1; break;
                    case "front": s.Front = v; break;
                    case "rear": s.Rear = v; break;
                    case "end": s.End = v; break;
                    case "car": s.Car = v == 1; break;
                    case "set_front": s.SetFront = v; break;
                    case "set_rear": s.SetRear = v; break;
                    case "axle_front": s.AxleFront = v; break;
                    case "axle_rear": s.AxleRear = v; break;
                    case "set_axle_front": s.SetAxleFront = v; break;
                    case "set_axle_rear": s.SetAxleRear = v; break;
                    case "camber_front": s.CamberFront = v; break;
                    case "camber_rear": s.CamberRear = v; break;
                    case "set_camber_front": s.SetCamberFront = v; break;
                    case "set_camber_rear": s.SetCamberRear = v; break;
                    case "space_front": s.SpaceFront = v; break;
                    case "space_rear": s.SpaceRear = v; break;
                    case "set_space_front": s.SetSpaceFront = v; break;
                    case "set_space_rear": s.SetSpaceRear = v; break;
                }
            }
            return s;
        }

        // "+5", "-4", "0".
        public static string Cm(int v) { return v > 0 ? "+" + v : v.ToString(); }

        // Tenths of a degree: "+5.5", "-10", "0".
        public static string Deg(int tenths)
        {
            int a = Math.Abs(tenths);
            string s = (a / 10) + (a % 10 != 0 ? "." + (a % 10) : "");
            return tenths > 0 ? "+" + s : tenths < 0 ? "-" + s : "0";
        }
    }

    public class HeightOverlay : Form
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

        // The garage's screen is laid out for 1080 lines: these are its pixels there. A square and the gap
        // to the next, as its paint samples; the strip's left edge is the menu's; its top leaves the price
        // and the name under it.
        const float Side = 110, Gap = 10, StripLeft = 33, StripTop = 708, Pad = 6, Bar = 16, Hint = 190;
        // The lowest and the highest a car is set, centimetres (as manual6.dll keeps them).
        const int Lowest = -25, Highest = 25, AxleMost = 50, CamberMost = 150, SpaceMost = 30;

        readonly string file;
        readonly Rectangle screen;
        HeightState state = new HeightState();
        string last, drawn;
        long lastRead = -1000, lastTop;
        float fade;

        protected override CreateParams CreateParams
        {
            get
            {
                var cp = base.CreateParams;
                cp.ExStyle |= 0x80000 | 0x20 | 0x80 | 0x8000000; // layered, click-through, tool window, no activate
                return cp;
            }
        }

        public HeightOverlay(string file, Rectangle screen, float dpi)
        {
            this.file = file;
            this.screen = screen;
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Bounds = new Rectangle(screen.X, screen.Y, 1, 1);
        }

        // Each tick of the gauge.
        public void Tick(long now, float dt, GaugeSettings set, string lang)
        {
            if (now - lastRead >= 40 && !string.IsNullOrEmpty(file))
            {
                lastRead = now;
                string line = null;
                try { line = File.ReadAllText(file).Trim(); } catch { }
                if (line != null && line != last) { last = line; state = HeightState.Parse(line); }
            }
            bool want = state.Shown;
            fade += ((want ? 1f : 0f) - fade) * (1 - (float)Math.Exp(-dt * 14));
            if (!want && fade < 0.01f)
            {
                if (Width > 1) { Present(null, 0); Bounds = new Rectangle(screen.X, screen.Y, 1, 1); drawn = null; }
                return;
            }
            if (now - lastTop >= 250)
            {
                lastTop = now;
                SetWindowPos(Handle, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 | 0x0040);
            }
            // The garage scales with the screen's height.
            float k = screen.Height / 1080f;
            int pw = (int)Math.Ceiling((3 * Side + 2 * Gap + 2 * Pad + Hint) * k), ph = (int)Math.Ceiling((Side + Bar + 2 * Pad) * k);
            int x = screen.X + (int)Math.Round((StripLeft - Pad) * k), y = screen.Y + (int)Math.Round((StripTop - Pad) * k);
            if (Left != x || Top != y || Width != pw || Height != ph) { Bounds = new Rectangle(x, y, pw, ph); drawn = null; }
            string key = last + "|" + fade.ToString("0.00");
            if (key == drawn) return;
            drawn = key;
            using (var bmp = Draw(k)) Present(bmp, fade);
        }

        // The garage's letters are narrow capitals: the nearest face this computer has.
        static FontFamily narrow;
        static FontFamily Narrow()
        {
            if (narrow != null) return narrow;
            foreach (var name in new[] { "Bahnschrift SemiBold Condensed", "Bahnschrift Condensed", "Bahnschrift SemiCondensed", "Arial Narrow", "Segoe UI" })
            {
                try { narrow = new FontFamily(name); return narrow; } catch { }
            }
            return narrow = FontFamily.GenericSansSerif;
        }

        static Font Fnt(float px, bool bold)
        {
            var f = Narrow();
            var style = bold && f.IsStyleAvailable(FontStyle.Bold) ? FontStyle.Bold : FontStyle.Regular;
            if (!f.IsStyleAvailable(style)) style = FontStyle.Bold;
            return new Font(f, px, style, GraphicsUnit.Pixel);
        }

        static void Say(Graphics g, string s, Font f, Color c, RectangleF r, StringAlignment across, StringAlignment down)
        {
            using (var b = new SolidBrush(c))
            using (var sf = new StringFormat(StringFormat.GenericTypographic) { Alignment = across, LineAlignment = down })
            {
                sf.FormatFlags |= StringFormatFlags.NoWrap | StringFormatFlags.NoClip;
                g.DrawString(s, f, b, r, sf);
            }
        }

        // The squares' names, as the garage writes its own (in the game's language).
        public static readonly string[] Names = { "FRONT", "REAR", "BOTH" };

        Bitmap Draw(float k)
        {
            var bmp = new Bitmap(Width, Height, PixelFormat.Format32bppPArgb);
            using (var g = Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                g.ScaleTransform(k, k);
                g.TranslateTransform(Pad, Pad);
                var white = Color.FromArgb(255, 255, 255, 255);
                // The heights' three entries (kind 0), or the two of the wheel position (1), the camber (2) or
                // the wheel spacing (3).
                int kind = state.End >= 7 ? 3 : state.End >= 5 ? 2 : state.End >= 3 ? 1 : 0;
                int count = kind == 0 ? 3 : 2, shown = kind == 0 ? state.End : state.End - (1 + 2 * kind);
                int front = new[] { state.Front, state.AxleFront, state.CamberFront, state.SpaceFront }[kind];
                int rear = new[] { state.Rear, state.AxleRear, state.CamberRear, state.SpaceRear }[kind];
                int setFront = new[] { state.SetFront, state.SetAxleFront, state.SetCamberFront, state.SetSpaceFront }[kind];
                int setRear = new[] { state.SetRear, state.SetAxleRear, state.SetCamberRear, state.SetSpaceRear }[kind];
                int high = new[] { Highest, AxleMost, CamberMost, SpaceMost }[kind], low = kind == 0 ? Lowest : -high;
                string unit = kind == 2 ? "DEG" : "CM";
                Func<int, string> figure = v => kind == 2 ? HeightState.Deg(v) : HeightState.Cm(v);
                // A figure shown but not set yet.
                bool frontNew = state.Car && front != setFront, rearNew = state.Car && rear != setRear;
                for (int i = 0; i < count; i++)
                {
                    bool chosen = shown == i;
                    var r = new RectangleF(i * (Side + Gap), 0, Side, Side);
                    // A dark sample; the one shown is lighter, and framed in white as the garage frames its own.
                    using (var b = new LinearGradientBrush(r, Color.FromArgb(chosen ? 235 : 205, 58, 60, 70), Color.FromArgb(chosen ? 235 : 205, 24, 25, 31), 90f)) g.FillRectangle(b, r);
                    if (chosen)
                    {
                        using (var pen = new Pen(white, 4f) { Alignment = PenAlignment.Inset }) g.DrawRectangle(pen, r.X, r.Y, r.Width, r.Height);
                    }
                    else
                    {
                        using (var pen = new Pen(Color.FromArgb(46, 255, 255, 255), 1f) { Alignment = PenAlignment.Inset }) g.DrawRectangle(pen, r.X, r.Y, r.Width - 1, r.Height - 1);
                    }
                    var ink = Color.FromArgb(chosen ? 255 : 165, 255, 255, 255);
                    var amber = Color.FromArgb(chosen ? 255 : 175, 255, 196, 64);
                    Color inkFront = frontNew ? amber : ink, inkRear = rearNew ? amber : ink;
                    var soft = Color.FromArgb(chosen ? 190 : 120, 255, 255, 255);
                    using (var f = Fnt(17, true)) Say(g, Names[i], f, soft, new RectangleF(r.X + 10, r.Y + 8, Side - 20, 20), StringAlignment.Near, StringAlignment.Near);
                    if (!state.Car)
                    {
                        using (var f = Fnt(44, true)) Say(g, "--", f, ink, new RectangleF(r.X, r.Y + 28, Side, 52), StringAlignment.Center, StringAlignment.Center);
                    }
                    else if (i == 2 && front != rear)
                    {
                        // Both, when they differ: the front's over the rear's.
                        using (var f = Fnt(27, true))
                        {
                            Say(g, "F " + HeightState.Cm(front), f, inkFront, new RectangleF(r.X, r.Y + 30, Side, 30), StringAlignment.Center, StringAlignment.Center);
                            Say(g, "R " + HeightState.Cm(rear), f, inkRear, new RectangleF(r.X, r.Y + 58, Side, 30), StringAlignment.Center, StringAlignment.Center);
                        }
                    }
                    else
                    {
                        // (A long figure, as "-12.5", in smaller letters.)
                        string text = figure(i == 1 ? rear : front);
                        using (var f = Fnt(text.Length > 4 ? 36 : text.Length > 3 ? 42 : 46, true)) Say(g, text, f, i == 1 ? inkRear : i == 0 ? inkFront : (frontNew || rearNew ? amber : ink), new RectangleF(r.X, r.Y + 28, Side, 52), StringAlignment.Center, StringAlignment.Center);
                    }
                    using (var f = Fnt(15, true)) Say(g, unit, f, soft, new RectangleF(r.X, r.Y + Side - 26, Side - 10, 18), StringAlignment.Far, StringAlignment.Near);
                    if (chosen)
                    {
                        // The garage's mark on the sample that takes up and down: two small arrows.
                        float ax = r.X + 12, ay = r.Y + Side - 27;
                        using (var b = new SolidBrush(white))
                        {
                            g.FillPolygon(b, new[] { new PointF(ax, ay + 7), new PointF(ax + 6, ay), new PointF(ax + 12, ay + 7) });
                            g.FillPolygon(b, new[] { new PointF(ax, ay + 11), new PointF(ax + 6, ay + 18), new PointF(ax + 12, ay + 11) });
                        }
                    }
                }
                // Under the strip, the garage's thin line: here the height of the entry shown between the
                // lowest and the highest, with a notch where the car's own height is.
                float w = count * Side + (count - 1) * Gap, by = Side + 9;
                using (var b = new SolidBrush(Color.FromArgb(70, 255, 255, 255))) g.FillRectangle(b, 0, by, w, 3);
                if (state.Car)
                {
                    Func<int, float> at = cm => w * (Math.Max(low, Math.Min(high, cm)) - low) / (float)(high - low);
                    int cmNow = shown == 1 ? rear : front;
                    float zero = at(0), now = at(cmNow);
                    using (var b = new SolidBrush(white)) g.FillRectangle(b, Math.Min(zero, now), by, Math.Max(3, Math.Abs(now - zero)), 3);
                    using (var b = new SolidBrush(white)) g.FillRectangle(b, zero - 1, by - 3, 2, 9);
                }
                if (frontNew || rearNew)
                {
                    // Beside the squares, as the garage names a button and what it does.
                    float hx = w + 12, hy = Side - 52;
                    using (var b = new SolidBrush(Color.FromArgb(215, 26, 27, 38))) g.FillRectangle(b, hx, hy, Hint - 14, 52);
                    using (var b = new SolidBrush(Color.FromArgb(255, 255, 196, 64))) g.FillRectangle(b, hx, hy, 3, 52);
                    using (var f = Fnt(14, true)) Say(g, "NOT SET", f, Color.FromArgb(255, 255, 196, 64), new RectangleF(hx + 12, hy + 6, Hint - 30, 18), StringAlignment.Near, StringAlignment.Near);
                    using (var f = Fnt(17, true)) Say(g, "X / ENTER  APPLY", f, Color.FromArgb(240, 255, 255, 255), new RectangleF(hx + 12, hy + 25, Hint - 30, 22), StringAlignment.Near, StringAlignment.Near);
                }
            }
            return bmp;
        }

        void Present(Bitmap bmp, float alpha)
        {
            IntPtr screenDc = GetDC(IntPtr.Zero), memDc = CreateCompatibleDC(screenDc), hbmp = IntPtr.Zero, old = IntPtr.Zero;
            try
            {
                Bitmap b = bmp ?? new Bitmap(Math.Max(1, Width), Math.Max(1, Height), PixelFormat.Format32bppPArgb);
                hbmp = b.GetHbitmap(Color.FromArgb(0));
                old = SelectObject(memDc, hbmp);
                var size = new SZ(b.Width, b.Height); var src = new PT(0, 0); var pos = new PT(Left, Top);
                var blend = new BLEND { Op = 0, Flags = 0, Alpha = (byte)(255 * Math.Max(0, Math.Min(1, alpha))), Format = 1 };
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
