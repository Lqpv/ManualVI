// ManualVI in-game menu: drawn here from the state manual6.dll keeps in Larp\logs\manual6-menu.txt
// (open, selected row, the rows, drive layout, manual), with the gauge's settings from gauge.ini.
// The DLL takes the keys and the pad; this window never takes the focus or a click.
// Labels follow ManualVI.exe's language (%LOCALAPPDATA%\ManualVI\settings.txt). Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace Manual6
{
    public class MenuOverlay : Form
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

        // Logical sizes (pixels at 100%).
        const float W = 460, HEAD = 78, SECTION = 34, ROW = 46, FOOT = 64, PAD = 16;

        readonly string file;
        readonly Rectangle screen;
        readonly float dpi;
        Dictionary<string, string> state = new Dictionary<string, string>();
        string lastText = "";
        string lang = "ar";
        float fade, selY = -1;
        long lastRead, lastTop;

        public bool IsOpen { get { return Get("open") == "1"; } }
        // On the gauge's page: the gauge is shown there even on foot, to see the changes.
        public bool GaugePage { get { return IsOpen && Get("page") == "gauge"; } }
        public bool PerfPage { get { return IsOpen && Get("page") == "perf"; } }
        // The menu's language, for the performance panel too.
        public string Lang { get { return lang; } }

        protected override CreateParams CreateParams
        {
            get
            {
                var cp = base.CreateParams;
                cp.ExStyle |= 0x80000 | 0x20 | 0x80 | 0x8000000; // layered, click-through, tool window, no activate
                return cp;
            }
        }

        public MenuOverlay(string file, Rectangle screen, float dpi)
        {
            this.file = file;
            this.screen = screen;
            this.dpi = dpi;
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Bounds = new Rectangle(screen.X, screen.Y, 1, 1);
        }

        string Get(string k) { string v; return state.TryGetValue(k, out v) ? v : ""; }

        void Read()
        {
            string text = "";
            try { if (File.Exists(file)) text = File.ReadAllText(file); } catch { return; }
            if (text == lastText) return;
            bool wasOpen = IsOpen;
            lastText = text;
            var s = new Dictionary<string, string>();
            foreach (var line in text.Split('\n'))
            {
                int i = line.IndexOf('=');
                if (i > 0) s[line.Substring(0, i).Trim()] = line.Substring(i + 1).Trim();
            }
            state = s;
            // The menu's own language (its settings page), else the app's.
            string l = Get("lang");
            if (l == "ar" || l == "en") lang = l;
            else if (IsOpen && !wasOpen) lang = Language();
        }

        static string Language()
        {
            try
            {
                string f = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ManualVI", "settings.txt");
                if (File.Exists(f))
                    foreach (var line in File.ReadAllLines(f))
                        if (line.StartsWith("Lang=")) return line.Substring(5).Trim() == "en" ? "en" : "ar";
            }
            catch { }
            return "ar";
        }

        // Called by the gauge's timer: reads the state (20 times a second), fades, draws. Whether it is open.
        public bool Tick(long now, float dt, GaugeSettings set)
        {
            if (string.IsNullOrEmpty(file)) return false;
            if (now - lastRead >= 50) { lastRead = now; Read(); }
            bool open = IsOpen;
            fade += ((open ? 1f : 0f) - fade) * (1 - (float)Math.Exp(-dt * 16));
            if (!open && fade < 0.01f) { if (Visible && Width > 1) Present(null, 0); return false; }
            if (now - lastTop >= 250)
            {
                lastTop = now;
                SetWindowPos(Handle, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 | 0x0040);
            }
            using (var bmp = Draw(set, dt)) Present(bmp, fade);
            return open;
        }

        // ---- Text ---------------------------------------------------------------------------------------------
        bool Ar { get { return lang == "ar"; } }
        string L(string ar, string en) { return Ar ? ar : en; }

        string Label(string row)
        {
            switch (row)
            {
                case "drive": return L("نوع الدفع", "Drive layout");
                case "manual": return L("القير العادي", "Manual gearbox");
                case "quickshift": return L("التبديل السريع", "Quick shift");
                case "tc": return L("التحكم بالجر (TC)", "Traction control");
                case "bars": return L("الأشرطة السوداء", "Black bars");
                case "launch": return L("لانش كنترول", "Launch control");
                case "show": return L("إظهار العداد", "Show the gauge");
                case "style": return L("الشكل", "Style");
                case "theme": return L("اللون", "Colour");
                case "size": return L("الحجم", "Size");
                case "opacity": return L("الوضوح", "Opacity");
                case "place": return L("المكان", "Position");
                case "units": return L("وحدة السرعة", "Speed unit");
                case "gauge": return L("إعدادات العداد", "Gauge Settings");
                case "perf": return L("الأداء", "Performance");
                case "perfshow": return L("لوحة الأداء", "Performance panel");
                case "perfreset": return L("تصفير الأرقام", "Reset the figures");
                case "garage": return L("قائمة تعديل الكراج (تجريبي)", "Garage tuning menu (beta)");
                case "menu": return L("إعدادات المنيو", "Menu Settings");
                case "menulang": return L("لغة المنيو", "Menu language");
                case "menuplace": return L("المكان", "Position");
                case "gaugex":
                case "menux": return L("يمين / يسار", "Right / left");
                case "gaugey":
                case "menuy": return L("فوق / تحت", "Up / down");
                case "menusize": return L("حجم المنيو", "Menu size");
            }
            return row;
        }

        string Section(string row)
        {
            bool place = row == "place" || row == "gaugex" || row == "gaugey" || row == "menuplace" || row == "menux" || row == "menuy";
            if (Get("page") == "perf") return L("الأداء: 0-100، أعلى سرعة، G", "Performance: 0-100, top speed, G");
            if (Get("page") == "gauge") return place ? L("مكان العداد", "Gauge Position") : L("إعدادات العداد", "Gauge Settings");
            if (Get("page") == "menu") return place ? L("مكان المنيو", "Menu Position") : L("إعدادات المنيو", "Menu Settings");
            return row == "drive" || row == "manual" || row == "quickshift" || row == "tc" || row == "launch" || row == "perf" || row == "garage" ? L("القيادة", "Driving") : L("الإعدادات", "Settings");
        }

        string Value(string row, GaugeSettings set)
        {
            switch (row)
            {
                case "drive":
                    switch (Get("drive"))
                    {
                        case "1": return L("رباعي AWD", "AWD");
                        case "2": return L("خلفي RWD", "RWD");
                        case "3": return L("أمامي FWD", "FWD");
                    }
                    string car = Get("car");
                    return car != "" && car != "-" ? L("الأصلي", "Stock") + " · " + car : L("الأصلي", "Stock");
                case "manual": return Get("manual") == "1" ? L("شغّال", "On") : L("طافي", "Off");
                case "quickshift": return Get("quickshift") == "1" ? L("شغّال", "On") : L("طافي", "Off");
                case "launch": return Get("launch") == "0" || Get("launch") == "" ? L("طافي", "Off") : Get("launch") + L("٪ من أعلى لفة", "% of top revs");
                case "bars": return Get("bars") == "0" ? L("مشالة", "Removed") : L("ظاهرة", "Shown");
                case "tc":
                    switch (Get("tc"))
                    {
                        case "1": return L("خفيف", "Low");
                        case "2": return L("متوسط", "Medium");
                        case "3": return L("قوي", "High");
                        default: return L("طافي", "Off");
                    }
                case "show": return set.Show ? L("شغّال", "On") : L("طافي", "Off");
                case "style":
                    switch (set.Style)
                    {
                        case "round": return L("دائري", "Round");
                        case "digital": return L("رقمي", "Digital");
                        case "sport": return L("رياضي", "Sport");
                        case "minimal": return L("بسيط", "Minimal");
                    }
                    return L("عدادين", "Dual");
                case "theme":
                    switch (set.Theme)
                    {
                        case "blue": return L("أزرق", "Blue");
                        case "red": return L("أحمر", "Red");
                        case "green": return L("أخضر", "Green");
                        case "white": return L("أبيض", "White");
                        case "gold": return L("ذهبي", "Gold");
                    }
                    return L("بنفسجي", "Purple");
                case "size": return (int)Math.Round(set.Size * 100) + "%";
                case "opacity": return (int)Math.Round(set.Opacity * 100) + "%";
                case "place":
                    switch (Get("place"))
                    {
                        case "bl": return L("تحت يسار", "Bottom left");
                        case "tr": return L("فوق يمين", "Top right");
                        case "tl": return L("فوق يسار", "Top left");
                        case "bc": return L("تحت بالنص", "Bottom centre");
                        case "tc": return L("فوق بالنص", "Top centre");
                        case "custom": return L("من البرنامج", "From the app");
                    }
                    return L("تحت يمين", "Bottom right");
                case "units": return set.Units == "mph" ? L("ميل/س", "mph") : L("كم/س", "km/h");
                case "gauge":
                case "perf":
                case "menu": return Ar ? "‹" : "›";
                case "perfshow": return set.Perf ? L("شغّال", "On") : L("طافي", "Off");
                case "perfreset": return "✕";
                case "garage":
                    switch (Get("garage"))
                    {
                        case "1": return L("اضغط للفتح", "Press to open");
                        case "2": return L("تجهيز… انتظر شوي (اضغط للإلغاء)", "Getting ready… wait a little (press to cancel)");
                        case "3": return L("مفتوحة (اضغط للإلغاء)", "Open (press to cancel)");
                        case "4": return L("تتقفل…", "Closing…");
                        case "5": return L("الكراج ما يقبل هالسيارة (اضغط وجرّب مرة ثانية)", "The garage does not take this vehicle (press to try again)");
                        case "6": return L("ما تجهّز الكراج (اضغط وجرّب مرة ثانية)", "The garage could not be got ready (press to try again)");
                    }
                    return L("مقفلة: ادخل كراج واطلع أول", "Locked: enter and leave a garage first");
                case "menulang": return lang == "en" ? "English" : "العربية";
                case "menuplace":
                    switch (Get("menuplace"))
                    {
                        case "center": return L("بالنص", "Centre");
                        case "right": return L("يمين", "Right");
                    }
                    return L("يسار", "Left");
                case "menusize": return MenuSize() + "%";
                case "gaugex": return StepText(set.Dx, false);
                case "gaugey": return StepText(set.Dy, true);
                case "menux": return StepText(Steps("menudx"), false);
                case "menuy": return StepText(Steps("menudy"), true);
            }
            return "";
        }

        // A move in steps: an arrow its way and how many, or 0.
        static string StepText(int v, bool vertical)
        {
            if (v == 0) return "0";
            return (vertical ? (v > 0 ? "↑ " : "↓ ") : (v > 0 ? "→ " : "← ")) + Math.Abs(v);
        }

        int Steps(string key)
        {
            int v; return int.TryParse(Get(key), out v) ? Math.Max(-80, Math.Min(80, v)) : 0;
        }

        int MenuSize()
        {
            int v; return int.TryParse(Get("menusize"), out v) ? Math.Max(70, Math.Min(150, v)) : 100;
        }

        // ---- Drawing -------------------------------------------------------------------------------------------
        static Color A(int a, Color c) { return Color.FromArgb(a, c.R, c.G, c.B); }
        static Font Fnt(float px, bool bold) { return new Font("Segoe UI", px, bold ? FontStyle.Bold : FontStyle.Regular, GraphicsUnit.Pixel); }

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

        void Say(Graphics g, string s, Font f, Color c, RectangleF r, StringAlignment h)
        {
            using (var b = new SolidBrush(c))
            using (var sf = new StringFormat { Alignment = h, LineAlignment = StringAlignment.Center, Trimming = StringTrimming.EllipsisCharacter })
            {
                sf.FormatFlags |= StringFormatFlags.NoWrap;
                if (Ar)
                {
                    // Right to left turns Near and Far round: `h` stays the side on the screen.
                    sf.FormatFlags |= StringFormatFlags.DirectionRightToLeft;
                    if (h != StringAlignment.Center) sf.Alignment = h == StringAlignment.Near ? StringAlignment.Far : StringAlignment.Near;
                }
                g.DrawString(s, f, b, r, sf);
            }
        }

        Bitmap Draw(GaugeSettings set, float dt)
        {
            string[] rows = Get("rows").Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries);
            int sel; int.TryParse(Get("sel"), out sel);
            // Height: rows, a header for each section.
            float h = HEAD + FOOT + PAD;
            string lastSec = null;
            foreach (var r in rows) { string s = Section(r); if (s != lastSec) { h += SECTION; lastSec = s; } h += ROW; }
            // Its size and place: the menu's settings page (left by default, in the middle of the height).
            float k = dpi * MenuSize() / 100f;
            int pw = (int)Math.Ceiling((W + 24) * k), ph = (int)Math.Ceiling((h + 24) * k);
            int margin = (int)(36 * dpi), x;
            switch (Get("menuplace"))
            {
                case "center": x = screen.X + (screen.Width - pw) / 2; break;
                case "right": x = screen.Right - pw - margin; break;
                default: x = screen.X + margin; break;
            }
            // Its small moves (steps of half a percent of the screen), kept on the screen.
            x += (int)(Steps("menudx") * GaugeSettings.Nudge * screen.Width);
            x = Math.Max(screen.X, Math.Min(screen.Right - pw, x));
            int y = screen.Y + Math.Max(0, (screen.Height - ph) / 2) - (int)(Steps("menudy") * GaugeSettings.Nudge * screen.Height);
            y = Math.Max(screen.Y, Math.Min(Math.Max(screen.Y, screen.Bottom - ph), y));
            if (Left != x || Top != y || Width != pw || Height != ph) Bounds = new Rectangle(x, y, pw, ph);

            var bmp = new Bitmap(pw, ph, PixelFormat.Format32bppPArgb);
            using (var g = Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                g.ScaleTransform(k, k);
                g.TranslateTransform(12, 12);
                var panel = new RectangleF(0, 0, W, h);
                // Shadow, body, border.
                for (int i = 6; i >= 1; i--)
                    using (var p = Round(new RectangleF(panel.X - i, panel.Y - i + 4, panel.Width + 2 * i, panel.Height + 2 * i), 18 + i))
                    using (var b = new SolidBrush(Color.FromArgb(10, 0, 0, 0))) g.FillPath(b, p);
                using (var p = Round(panel, 18))
                {
                    using (var b = new LinearGradientBrush(panel, Color.FromArgb(242, 30, 22, 46), Color.FromArgb(242, 16, 13, 24), 90f)) g.FillPath(b, p);
                    using (var pen = new Pen(Color.FromArgb(60, 255, 255, 255), 1)) g.DrawPath(pen, p);
                }
                // Header: the logo and the name.
                var logo = Ar ? new RectangleF(W - PAD - 40, 20, 40, 40) : new RectangleF(PAD, 20, 40, 40);
                using (var p = Round(logo, 10))
                using (var b = new LinearGradientBrush(logo, Color.FromArgb(176, 120, 255), Color.FromArgb(255, 120, 190), 45f)) g.FillPath(b, p);
                using (var f = Fnt(20, true)) Say(g, "6", f, Color.White, logo, StringAlignment.Center);
                using (var b = new SolidBrush(Color.FromArgb(255, 210, 64))) g.FillEllipse(b, logo.Right - 11, logo.Bottom - 11, 8, 8);
                var name = Ar ? new RectangleF(PAD, 18, W - 2 * PAD - 52, 30) : new RectangleF(PAD + 52, 18, W - 2 * PAD - 52, 30);
                using (var f = Fnt(22, true)) Say(g, "ManualVI", f, Color.White, name, Ar ? StringAlignment.Far : StringAlignment.Near);
                var sub = new RectangleF(name.X, 46, name.Width, 18);
                using (var f = Fnt(12, false)) Say(g, Get("page") == "gauge" ? L("المنيو ‹ العداد", "Menu › Gauge") : Get("page") == "menu" ? L("المنيو ‹ الإعدادات", "Menu › Settings") : Get("page") == "perf" ? L("المنيو ‹ الأداء", "Menu › Performance") : L("المنيو", "Menu"), f, A(150, Color.White), sub, Ar ? StringAlignment.Far : StringAlignment.Near);

                // Rows.
                float yy = HEAD;
                lastSec = null;
                for (int i = 0; i < rows.Length; i++)
                {
                    string r = rows[i], s = Section(r);
                    if (s != lastSec)
                    {
                        lastSec = s;
                        using (var f = Fnt(12, true))
                            Say(g, s, f, Color.FromArgb(255, 200, 90), new RectangleF(PAD + 4, yy + 8, W - 2 * PAD - 8, 22), Ar ? StringAlignment.Far : StringAlignment.Near);
                        yy += SECTION;
                    }
                    var row = new RectangleF(PAD, yy + 3, W - 2 * PAD, ROW - 6);
                    if (i == sel)
                    {
                        // The highlight slides to the selected row.
                        selY = selY < 0 ? row.Y : selY + (row.Y - selY) * (1 - (float)Math.Exp(-dt * 22));
                        var hr = new RectangleF(row.X, selY, row.Width, row.Height);
                        using (var p = Round(hr, 10))
                        {
                            using (var b = new LinearGradientBrush(hr, Color.FromArgb(120, 150, 100, 255), Color.FromArgb(90, 255, 120, 160), Ar ? 180f : 0f)) g.FillPath(b, p);
                            using (var pen = new Pen(Color.FromArgb(110, 255, 255, 255), 1)) g.DrawPath(pen, p);
                        }
                    }
                    bool on = i == sel;
                    float half = row.Width * 0.5f;
                    var lab = Ar ? new RectangleF(row.Right - half - 8, row.Y, half - 6, row.Height) : new RectangleF(row.X + 14, row.Y, half - 6, row.Height);
                    var val = Ar ? new RectangleF(row.X + 8, row.Y, half - 8, row.Height) : new RectangleF(row.Right - half, row.Y, half - 14, row.Height);
                    using (var f = Fnt(15, on)) Say(g, Label(r), f, on ? Color.White : A(205, Color.White), lab, Ar ? StringAlignment.Far : StringAlignment.Near);
                    string v = Value(r, set);
                    if (r == "theme")
                    {
                        // A swatch of the colour beside its name.
                        var t = Theme.Get(set.Theme);
                        float sx = Ar ? val.X + 22 : val.Right - 40, sy = row.Y + row.Height / 2 - 8;
                        using (var b = new LinearGradientBrush(new RectangleF(sx, sy, 16, 16), t.Rim1, t.Rim2, 45f)) g.FillEllipse(b, sx, sy, 16, 16);
                        val = Ar ? new RectangleF(val.X + 40, val.Y, val.Width - 40, val.Height) : new RectangleF(val.X, val.Y, val.Width - 44, val.Height);
                    }
                    using (var f = Fnt(15, true)) Say(g, on && r != "gauge" && r != "menu" && r != "perf" && r != "perfreset" ? "‹  " + v + "  ›" : v, f, on ? Color.White : A(170, Color.White), val, Ar ? StringAlignment.Near : StringAlignment.Far);
                    yy += ROW;
                }

                // Footer: the keys.
                using (var pen = new Pen(Color.FromArgb(40, 255, 255, 255), 1)) g.DrawLine(pen, PAD, yy + 10, W - PAD, yy + 10);
                using (var f = Fnt(12, false))
                {
                    Say(g, L("Home إغلاق   ↑↓ اختيار   ←→ تغيير   Enter دخول   Esc رجوع", "Home close   ↑↓ pick   ←→ change   Enter open   Esc back"), f, A(160, Color.White),
                        new RectangleF(PAD, yy + 16, W - 2 * PAD, 20), StringAlignment.Center);
                    Say(g, L("يد التحكم: R1 + ← فتح وإغلاق، ✕ دخول وتغيير، ○ رجوع", "Pad: R1 + ← open/close, A (✕) open/change, B (○) back"), f, A(160, Color.White),
                        new RectangleF(PAD, yy + 38, W - 2 * PAD, 20), StringAlignment.Center);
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
