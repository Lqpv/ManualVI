// ManualVI update notice: once, when the game starts, asks GitHub for the latest release of the mod; when it
// is newer than this one, a small note at the top of the screen says so (for a few seconds at the start, and
// once more the first time the gauge shows). Nothing is downloaded: ManualVI.exe does the update.
// MANUAL6_UPDATE_CHECK=0 turns it off. Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.IO;
using System.Net;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;

namespace Manual6
{
    public class UpdateOverlay : Form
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

        const string LatestUrl = "https://api.github.com/repos/Lqpv/ManualVI/releases/latest";
        // Logical size (pixels at 100%), and how long the note stays: at the start, and with the first drive.
        const float W = 440, H = 66;
        const long FirstMs = 15000, SecondMs = 10000;

        readonly Rectangle screen;
        readonly float dpi;
        readonly string mine, noteFile;
        volatile string latest;
        int stage;
        long until, lastTop;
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

        // `version`: this mod's own (empty: no check). `noteFile`: where the answer is written, for the log folder.
        public UpdateOverlay(string version, string noteFile, Rectangle screen, float dpi)
        {
            this.screen = screen;
            this.dpi = dpi;
            this.noteFile = noteFile;
            mine = (version ?? "").Trim().TrimStart('v', 'V');
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Bounds = new Rectangle(screen.X, screen.Y, 1, 1);
            if (Parse(mine) != null) new Thread(Check) { IsBackground = true }.Start();
        }

        static Version Parse(string s)
        {
            Version v;
            return Version.TryParse((s ?? "").Trim().TrimStart('v', 'V'), out v) ? v : null;
        }

        // True when `theirs` is a later version than `ours`.
        public static bool Newer(string theirs, string ours)
        {
            Version a = Parse(theirs), b = Parse(ours);
            return a != null && b != null && a > b;
        }

        // The tag of the latest release in GitHub's answer ("tag_name": "v1.2.3"), without the v.
        public static string TagIn(string json)
        {
            var m = Regex.Match(json ?? "", "\"tag_name\"\\s*:\\s*\"v?([0-9]+(?:\\.[0-9]+){1,3})\"");
            return m.Success ? m.Groups[1].Value : null;
        }

        void Check()
        {
            string found = null, error = "";
            try
            {
                try { ServicePointManager.SecurityProtocol |= (SecurityProtocolType)3072; } catch { }
                var req = (HttpWebRequest)WebRequest.Create(LatestUrl);
                req.UserAgent = "ManualVI";
                req.Accept = "application/vnd.github+json";
                req.Timeout = 10000;
                req.ReadWriteTimeout = 10000;
                using (var res = req.GetResponse())
                using (var rd = new StreamReader(res.GetResponseStream()))
                    found = TagIn(rd.ReadToEnd());
            }
            catch (Exception e) { error = e.Message; }
            bool newer = found != null && Newer(found, mine);
            try
            {
                if (!string.IsNullOrEmpty(noteFile))
                    File.WriteAllText(noteFile, "mine=" + mine + "\nlatest=" + (found ?? "?") + "\nupdate=" + (newer ? "1" : "0") + (error == "" ? "" : "\nerror=" + error) + "\n");
            }
            catch { }
            if (newer) latest = found;
        }

        // Each tick of the gauge. `driving`: the gauge is on the screen.
        public void Tick(long now, float dt, bool driving, GaugeSettings set, string lang)
        {
            string v = latest;
            if (v == null) return;
            if (stage == 0) { stage = 1; until = now + FirstMs; }
            else if (stage == 1 && now >= until) stage = 2;
            else if (stage == 2 && driving) { stage = 3; until = now + SecondMs; }
            else if (stage == 3 && now >= until) stage = 4;
            bool want = (stage == 1 || stage == 3) && now < until;
            fade += ((want ? 1f : 0f) - fade) * (1 - (float)Math.Exp(-dt * 8));
            if (!want && fade < 0.01f) { if (Width > 1) { Present(null, 0); Bounds = new Rectangle(screen.X, screen.Y, 1, 1); } return; }
            if (now - lastTop >= 250)
            {
                lastTop = now;
                SetWindowPos(Handle, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 | 0x0040);
            }
            float k = Math.Max(0.8f, 1.2f * dpi * Math.Max(1f, screen.Height / 1080f));
            int pw = (int)Math.Ceiling((W + 16) * k), ph = (int)Math.Ceiling((H + 16) * k);
            int x = screen.X + (screen.Width - pw) / 2, y = screen.Y + (int)(screen.Height * 0.04f);
            if (Left != x || Top != y || Width != pw || Height != ph) Bounds = new Rectangle(x, y, pw, ph);
            using (var bmp = Draw(k, set, lang, v)) Present(bmp, fade);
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

        static void Say(Graphics g, string s, Font f, Color c, RectangleF r, bool rtl)
        {
            using (var b = new SolidBrush(c))
            using (var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center })
            {
                sf.FormatFlags |= StringFormatFlags.NoWrap;
                if (rtl) sf.FormatFlags |= StringFormatFlags.DirectionRightToLeft;
                g.DrawString(s, f, b, r, sf);
            }
        }

        // The note's two lines, in the menu's language.
        public static string[] Lines(string lang, string latest, string mine)
        {
            return lang == "en"
                ? new[] { "ManualVI update available: v" + latest, "You have v" + mine + ". Update it with ManualVI.exe." }
                : new[] { "يوجد تحديث لمود ManualVI: الإصدار " + latest, "عندك الإصدار " + mine + ". حدّثه من برنامج ManualVI.exe" };
        }

        Bitmap Draw(float k, GaugeSettings set, string lang, string v)
        {
            bool ar = lang != "en";
            var t = Theme.Get(set.Theme);
            var lines = Lines(lang, v, mine);
            var bmp = new Bitmap(Width, Height, PixelFormat.Format32bppPArgb);
            using (var g = Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                g.ScaleTransform(k, k);
                g.TranslateTransform(8, 8);
                using (var p = Round(new RectangleF(0, 0, W, H), 14))
                {
                    using (var b = new SolidBrush(Color.FromArgb(225, 14, 12, 22))) g.FillPath(b, p);
                    using (var pen = new Pen(Color.FromArgb(190, t.Rim1), 1.6f)) g.DrawPath(pen, p);
                }
                using (var f = Fnt(17, true)) Say(g, lines[0], f, t.Rim1, new RectangleF(10, 8, W - 20, 26), ar);
                using (var f = Fnt(13, false)) Say(g, lines[1], f, Color.FromArgb(215, 255, 255, 255), new RectangleF(10, 35, W - 20, 22), ar);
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
