// ManualVI performance panel: 0-100 km/h (0-60 mph), top speed and G force, beside the gear gauge.
// The figures come from manual6.dll (Larp\logs\manual6-perf.txt); the menu's Performance page turns it
// on and off (gauge.ini perf=). Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Collections.Generic;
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
    public class PerfOverlay : Form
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

        // Logical size (pixels at 100%, before the gauge's own size).
        const float W = 300, H = 104;

        readonly string file;
        readonly Rectangle screen;
        Dictionary<string, string> fig = new Dictionary<string, string>();
        string lastText = "";
        float fade;
        long lastRead, lastTop;

        protected override CreateParams CreateParams
        {
            get
            {
                var cp = base.CreateParams;
                cp.ExStyle |= 0x80000 | 0x20 | 0x80 | 0x8000000; // layered, click-through, tool window, no activate
                return cp;
            }
        }

        public PerfOverlay(string file, Rectangle screen)
        {
            this.file = file;
            this.screen = screen;
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Bounds = new Rectangle(screen.X, screen.Y, 1, 1);
        }

        void Read()
        {
            string text = "";
            try { if (File.Exists(file)) text = File.ReadAllText(file); } catch { return; }
            if (text == lastText) return;
            lastText = text;
            var f = new Dictionary<string, string>();
            foreach (var line in text.Split('\n'))
            {
                int i = line.IndexOf('=');
                if (i > 0) f[line.Substring(0, i).Trim()] = line.Substring(i + 1).Trim();
            }
            fig = f;
        }

        double Num(string k)
        {
            string v; double d;
            return fig.TryGetValue(k, out v) && double.TryParse(v, NumberStyles.Float, CultureInfo.InvariantCulture, out d) ? d : -1;
        }

        // Each tick of the gauge: `want` shown or not, `gauge` the gauge's window (the panel goes above it, or
        // below when the gauge is in the screen's top half), `scale` the gauge's (dpi times its size).
        public void Tick(long now, float dt, bool want, Rectangle gauge, float scale, GaugeSettings set, string lang)
        {
            if (string.IsNullOrEmpty(file)) return;
            if (now - lastRead >= 100) { lastRead = now; Read(); }
            fade += ((want ? 1f : 0f) - fade) * (1 - (float)Math.Exp(-dt * 8));
            if (!want && fade < 0.01f) { if (Width > 1) Present(null, 0); return; }
            if (now - lastTop >= 250)
            {
                lastTop = now;
                SetWindowPos(Handle, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 | 0x0040);
            }
            float k = Math.Max(0.6f, scale);
            int pw = (int)Math.Ceiling((W + 16) * k), ph = (int)Math.Ceiling((H + 16) * k);
            int gap = (int)(6 * k);
            int x = gauge.X + (gauge.Width - pw) / 2;
            bool top = gauge.Y + gauge.Height / 2 < screen.Y + screen.Height / 2;
            int y = top ? gauge.Bottom + gap : gauge.Y - ph - gap;
            x = Math.Max(screen.X, Math.Min(screen.Right - pw, x));
            y = Math.Max(screen.Y, Math.Min(screen.Bottom - ph, y));
            if (Left != x || Top != y || Width != pw || Height != ph) Bounds = new Rectangle(x, y, pw, ph);
            using (var bmp = Draw(k, set, lang)) Present(bmp, fade * set.Opacity);
        }

        static GraphicsPath Round(RectangleF r, float rad)
        {
            var p = new GraphicsPath();
            float d = rad * 2;
            p.AddArc(r.X, r.Y, d, d, 180, 90);
            p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
            p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
            p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
            p.CloseFigure();
            return p;
        }

        static Font Fnt(float px, bool bold) { return new Font("Segoe UI", px, bold ? FontStyle.Bold : FontStyle.Regular, GraphicsUnit.Pixel); }

        static void Say(Graphics g, string s, Font f, Color c, RectangleF r, StringAlignment h, bool rtl)
        {
            using (var b = new SolidBrush(c))
            using (var sf = new StringFormat { Alignment = h, LineAlignment = StringAlignment.Center })
            {
                sf.FormatFlags |= StringFormatFlags.NoWrap;
                if (rtl)
                {
                    sf.FormatFlags |= StringFormatFlags.DirectionRightToLeft;
                    if (h != StringAlignment.Center) sf.Alignment = h == StringAlignment.Near ? StringAlignment.Far : StringAlignment.Near;
                }
                g.DrawString(s, f, b, r, sf);
            }
        }

        static string Secs(double v) { return v < 0 ? "--.--" : v.ToString("0.00", CultureInfo.InvariantCulture); }

        Bitmap Draw(float k, GaugeSettings set, string lang)
        {
            bool ar = lang != "en", mph = set.Units == "mph";
            Func<string, string, string> L = (a, e) => ar ? a : e;
            var t = Theme.Get(set.Theme);
            var bmp = new Bitmap(Width, Height, PixelFormat.Format32bppPArgb);
            using (var g = Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                g.ScaleTransform(k, k);
                g.TranslateTransform(8, 8);
                var panel = new RectangleF(0, 0, W, H);
                using (var p = Round(panel, 14))
                {
                    using (var b = new SolidBrush(Color.FromArgb(215, 14, 12, 22))) g.FillPath(b, p);
                    using (var pen = new Pen(Color.FromArgb(150, t.Rim1), 1.4f)) g.DrawPath(pen, p);
                }
                // The run: live (white) or the last (the theme's colour), and the best.
                double live = Num("live"), last = Num(mph ? "last60" : "last100"), best = Num(mph ? "best60" : "best100");
                string title = mph ? "0-60 mph" : "0-100 " + L("كم/س", "km/h");
                Say(g, title, Fnt(12, true), Color.FromArgb(200, 255, 255, 255), new RectangleF(14, 8, 150, 18), StringAlignment.Near, false);
                bool running = live >= 0;
                Say(g, Secs(running ? live : last) + L(" ث", " s"), Fnt(30, true), running ? Color.White : t.Rim1,
                    new RectangleF(10, 24, 160, 40), StringAlignment.Near, false);
                Say(g, L("الأفضل ", "Best ") + Secs(best), Fnt(12, false), Color.FromArgb(170, 255, 255, 255),
                    new RectangleF(14, 64, 150, 18), StringAlignment.Near, ar);
                // Top speed, and G (now · peak).
                double top = Num("top");
                if (top >= 0 && mph) top *= 0.621371;
                using (var pen = new Pen(Color.FromArgb(40, 255, 255, 255), 1)) g.DrawLine(pen, 176, 12, 176, H - 12);
                Say(g, L("أعلى سرعة", "Top speed"), Fnt(11, false), Color.FromArgb(170, 255, 255, 255), new RectangleF(186, 8, 104, 16), StringAlignment.Near, ar);
                Say(g, (top < 0 ? "-" : ((int)Math.Round(top)).ToString()) + (mph ? " mph" : L(" كم/س", " km/h")), Fnt(17, true), Color.White,
                    new RectangleF(186, 24, 110, 24), StringAlignment.Near, false);
                double gNow = Math.Max(0, Num("g")), gPeak = Math.Max(0, Num("gpeak"));
                Say(g, "G", Fnt(11, false), Color.FromArgb(170, 255, 255, 255), new RectangleF(186, 52, 104, 16), StringAlignment.Near, false);
                Say(g, gNow.ToString("0.00", CultureInfo.InvariantCulture) + "  ·  " + L("أعلى ", "peak ") + gPeak.ToString("0.00", CultureInfo.InvariantCulture),
                    Fnt(13, true), Color.White, new RectangleF(186, 68, 112, 22), StringAlignment.Near, false);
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
