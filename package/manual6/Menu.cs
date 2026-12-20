// ManualVI in-game menu: drawn here from the state manual6.dll keeps in Larp\logs\manual6-menu.txt
// (open, selected row, the rows, drive layout, manual), with the gauge's settings from gauge.ini.
// The DLL takes the keys and the pad; this window never takes the focus or a click.
// Labels follow the menu's own language (its last row), else ManualVI.exe's
// (%LOCALAPPDATA%\ManualVI\settings.txt). Its accent is the gauge's colour. Copyright (c) 2026 Lqpv, see LICENSE.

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
        const float W = 480, HEAD = 84, SECTION = 30, ROW = 44, HINT = 52, FOOT = 62, PAD = 14, TILE = 30;

        readonly string file;
        readonly Rectangle screen;
        readonly float dpi;
        Dictionary<string, string> state = new Dictionary<string, string>();
        string lastText = "";
        string lang = "ar";
        string lastPage = "";
        float fade, selY = -1;
        long lastRead, lastTop;

        public bool IsOpen { get { return Get("open") == "1"; } }
        // On the gauge's page: the gauge is shown there even on foot, to see the changes.
        public bool GaugePage { get { return IsOpen && Get("page") == "gauge"; } }
        // On one of that page's performance rows: the panel is shown too.
        public bool PerfPage { get { return GaugePage && Selected().StartsWith("perf"); } }
        // The menu's language, for the performance panel too.
        public string Lang { get { return lang; } }
        // What is shown of the gauge (and of its panel, on the gauge's page): the menu keeps off it. Empty: nothing.
        public Rectangle Avoid;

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

        string[] Rows() { return Get("rows").Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries); }

        string Selected()
        {
            string[] rows = Rows();
            int sel; int.TryParse(Get("sel"), out sel);
            return sel >= 0 && sel < rows.Length ? rows[sel] : "";
        }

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
            // The menu's own language (its last row), else the app's.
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
                case "launch": return L("لانش كنترول", "Launch control");
                case "slideaid": return L("مساعد التفحيط للخلف", "Reverse slide assist");
                case "garage": return L("قائمة تعديل الكراج", "Garage tuning menu");
                case "kits": return L("كل تعديلات الكراج", "All garage options");
                case "free": return L("تعديلات الكراج مجانية", "Free garage");
                case "anycar": return L("أي سيارة تدخل الكراج", "Any vehicle in garages");
                case "height": return L("ارتفاع السيارة", "Ride height");
                case "wheelpos": return L("مكان الكفرات", "Wheel position");
                case "gauge": return L("العداد ولوحة الأداء", "Gauge and performance");
                case "menu": return L("إعدادات المنيو", "Menu settings");
                case "menulang": return L("اللغة", "Language");
                case "show": return L("إظهار العداد", "Show the gauge");
                case "style": return L("الشكل", "Style");
                case "theme": return L("اللون", "Colour");
                case "size": return L("الحجم", "Size");
                case "opacity": return L("الوضوح", "Opacity");
                case "units": return L("وحدة السرعة", "Speed unit");
                case "perfshow": return L("الأوقات والسرعة و G", "Times, speed and G");
                case "perfpower": return L("الحصان والعزم", "Power and torque");
                case "perfreset": return L("تصفير الأرقام", "Reset the figures");
                case "place":
                case "menuplace": return L("المكان", "Position");
                case "gaugex":
                case "menux": return L("يمين / يسار", "Right / left");
                case "gaugey":
                case "menuy": return L("فوق / تحت", "Up / down");
                case "menusize": return L("حجم المنيو", "Menu size");
                case "garagear": return L("الكراج بالعربي", "Garage in Arabic");
            }
            return row;
        }

        string Section(string row)
        {
            switch (row)
            {
                case "drive": case "manual": case "quickshift": case "tc": case "launch": case "slideaid": return L("القيادة", "DRIVING");
                case "garage": case "kits": case "free": case "anycar": case "height": case "wheelpos": return L("الكراج", "GARAGE");
                case "gauge": case "menu": case "menulang": return L("الإعدادات", "SETTINGS");
                case "show": case "style": case "theme": case "size": case "opacity": case "units": return L("العداد", "GAUGE");
                case "perfshow": case "perfpower": case "perfreset": return L("لوحة الأداء", "PERFORMANCE PANEL");
                case "place": case "gaugex": case "gaugey": return L("مكان العداد", "GAUGE POSITION");
                case "garagear": return L("الكراج", "GARAGE");
                case "menusize": return L("المنيو", "MENU");
                case "menuplace": case "menux": case "menuy": return L("مكان المنيو", "MENU POSITION");
            }
            return "";
        }

        // One line about the selected row, under the rows.
        string Hint(string row)
        {
            switch (row)
            {
                case "drive": return L("دفع السيارة: الأصلي أو رباعي أو خلفي أو أمامي.", "Which wheels drive the car: stock, all, rear or front.");
                case "manual": return L("أنت تبدّل القير بنفسك: ○ يرفع، □ ينزل، L1 كلتش.", "You change gear yourself: B up, X down, LB clutch.");
                case "quickshift": return L("القير يدخل على طول مع الضغطة وبأي سرعة.", "The gear goes in at once on the press, at any speed.");
                case "tc": return L("يخفف البنزين إذا دارت الكفرات في مكانها.", "Eases the throttle while the driven wheels spin.");
                case "launch": return L("وقّف، دوس بريك وبنزين مع بعض، وفك البريك وانطلق.", "Stand still, hold brake and gas together, let the brake go.");
                case "slideaid": return L("شغّال: البنزين يبقى بنزين والكفرات تدور وأنت راجع عكس القير. طافي: طريقة اللعبة (بريك تلقائي).", "On: the gas stays the gas and the tyres keep spinning while you travel against the gear. Off: the game's own way (it brakes).");
                case "garage":
                    switch (Get("garage"))
                    {
                        case "1": return L("تفتح قائمة Vice Auto Customs وين ما كنت واقف.", "Opens the menu of Vice Auto Customs wherever you stand.");
                        case "2": return L("الكراج يتجهّز، انتظر شوي. اضغط للإلغاء.", "Getting the garage ready, wait a little. Press to cancel.");
                        case "3": return L("القائمة مفتوحة. اضغط للإلغاء.", "The menu is open. Press to cancel.");
                        case "4": return L("القائمة تتقفل…", "The menu is closing…");
                        case "5": return L("الكراج ما يقبل هالسيارة. اضغط وجرّب مرة ثانية.", "The garage does not take this vehicle. Press to try again.");
                        case "6": return L("ما تجهّز الكراج. اضغط وجرّب مرة ثانية.", "The garage could not be got ready. Press to try again.");
                    }
                    return L("اللعبة ما جهزت للحين. اركب سيارة وجرّب.", "The game is not ready yet. Get in a car and try.");
                case "kits": return L("مفتوحة: كل ستايلات التعديل والدرفت في أي كراج. مقفلة: مثل اللعبة الأصلية. يمشي من فتحة الكراج الجاية.", "Unlocked: every tuning style and the drift setup in any garage. Locked: as the game has it. From the next time a garage opens.");
                case "free": return L("شغّال: كل تعديل في الكراج ينكتب عليه «مجاني» وما ينخصم من فلوسك شي. طافي: أسعار اللعبة.", "On: every garage item reads FREE and nothing is taken from your money. Off: the game's prices.");
                case "anycar": return L("شغّال: الكراج يقبل أي سيارة، حتى سيارات الشرطة والجيش. طافي: مثل اللعبة الأصلية.", "On: garages take any vehicle, police and army ones too. Off: as in the game.");
                case "height": return L("شغّال: خانة Suspensions في الكراج والارتفاع اللي ثبّته. طافي: تختفي الخانة والسيارة ترجع لارتفاعها الأصلي.", "On: the garage's Suspensions row and the heights you set. Off: the row is gone and cars are back at their own height.");
                case "wheelpos": return L("شغّال: خانات Wheel Position و Camber و Wheel Spacing في الكراج واللي ثبّته فيها. طافي: تختفي الخانات والكفرات ترجع لمكانها وميلانها الأصلي.", "On: the garage's Wheel Position, Camber and Wheel Spacing rows and what you set in them. Off: the rows are gone and wheels are back in their own place and tilt.");
                case "gauge": return L("شكل العداد ولونه ومكانه، ولوحة الأداء.", "The gauge's style, colour and place, and the performance panel.");
                case "menu": return L("حجم هالمنيو ومكانه على الشاشة.", "This menu's size and place on the screen.");
                case "menulang": return L("لغة المنيو ولوحة الأداء.", "The language of the menu and the performance panel.");
                case "show": return L("يطلع العداد وأنت تسوق.", "The gauge shows while you drive.");
                case "style": return L("خمسة أشكال للعداد.", "Five gauge styles.");
                case "theme": return L("لون العداد، والمنيو يتبعه.", "The gauge's colour; the menu follows it.");
                case "perfshow": return L("0-100، أعلى سرعة، و G جنب العداد.", "0-100, top speed and G beside the gauge.");
                case "perfpower": return L("حصان المكينة وعزمها الحين وأعلى قيمة.", "The engine's horsepower and torque, now and at their peaks.");
                case "perfreset": return L("يصفّر الأوقات وأعلى الأرقام.", "Clears the times and the peaks.");
                case "size": return L("حجم العداد على الشاشة.", "The gauge's size on the screen.");
                case "opacity": return L("وضوح العداد: أقل = شفاف أكثر.", "How solid the gauge is: less is more see-through.");
                case "units": return L("كم/س أو ميل/س.", "km/h or mph.");
                case "place": return L("زاوية العداد على الشاشة.", "The gauge's corner of the screen.");
                case "menusize": return L("حجم هالمنيو.", "This menu's size.");
                case "garagear": return L("خيارات ManualVI في الكراج بالعربي. يحتاج مود التعريب، ويمشي من فتحة الكراج الجاية.", "ManualVI's garage rows in Arabic. Needs an Arabic translation mod; from the next time a garage opens.");
                case "menuplace": return L("جهة المنيو على الشاشة.", "The menu's side of the screen.");
                case "gaugex": case "gaugey": case "menux": case "menuy": return L("تحريك خفيف. Enter يرجّعه للصفر.", "A small move. Enter puts it back to 0.");
            }
            return "";
        }

        static bool IsToggle(string row)
        {
            return row == "manual" || row == "quickshift" || row == "slideaid" || row == "kits" || row == "free" || row == "anycar" || row == "height" || row == "wheelpos" || row == "show" || row == "perfshow" || row == "perfpower" || row == "garagear";
        }

        static bool IsPage(string row) { return row == "gauge" || row == "menu"; }

        bool IsOn(string row, GaugeSettings set)
        {
            switch (row)
            {
                case "show": return set.Show;
                case "perfshow": return set.Perf;
                case "perfpower": return set.Power;
            }
            return Get(row == "slideaid" ? "slide" : row) == "1";
        }

        string Value(string row, GaugeSettings set)
        {
            if (IsToggle(row))
            {
                bool on = IsOn(row, set);
                if (row == "kits") return on ? L("مفتوحة", "Unlocked") : L("مقفلة", "Locked");
                return on ? L("شغّال", "On") : L("طافي", "Off");
            }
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
                case "launch": return Get("launch") == "0" || Get("launch") == "" ? L("طافي", "Off") : Get("launch") + L("٪ من أعلى لفة", "% of top revs");
                case "tc":
                    switch (Get("tc"))
                    {
                        case "1": return L("خفيف", "Low");
                        case "2": return L("متوسط", "Medium");
                        case "3": return L("قوي", "High");
                        default: return L("طافي", "Off");
                    }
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
                case "perfreset": return L("اضغط", "Press");
                case "garage":
                    switch (Get("garage"))
                    {
                        case "1": return L("اضغط للفتح", "Press to open");
                        case "2": return L("تجهيز…", "Getting ready…");
                        case "3": return L("مفتوحة", "Open");
                        case "4": return L("تتقفل…", "Closing…");
                        case "5": return L("ما يقبل السيارة", "Vehicle not taken");
                        case "6": return L("ما تجهّز", "Not ready");
                    }
                    return L("مقفلة", "Locked");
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
        static Color A(int a, Color c) { return Color.FromArgb(Math.Max(0, Math.Min(255, a)), c.R, c.G, c.B); }
        static Font Fnt(float px, bool bold) { return new Font("Segoe UI", px, bold ? FontStyle.Bold : FontStyle.Regular, GraphicsUnit.Pixel); }

        // A colour brought towards white (t 0 to 1): the accent on the dark panel.
        static Color Light(Color c, float t)
        {
            return Color.FromArgb((int)(c.R + (255 - c.R) * t), (int)(c.G + (255 - c.G) * t), (int)(c.B + (255 - c.B) * t));
        }

        // A light colour: what is drawn on it is dark.
        static bool Bright(Color c) { return 0.299 * c.R + 0.587 * c.G + 0.114 * c.B > 165; }
        static readonly Color Ink = Color.FromArgb(22, 20, 28);

        static GraphicsPath Round(RectangleF r, float rad)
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

        void Say(Graphics g, string s, Font f, Color c, RectangleF r, StringAlignment h, bool wrap)
        {
            using (var b = new SolidBrush(c))
            using (var sf = new StringFormat { Alignment = h, LineAlignment = StringAlignment.Center, Trimming = StringTrimming.EllipsisCharacter })
            {
                if (!wrap) sf.FormatFlags |= StringFormatFlags.NoWrap;
                if (Ar)
                {
                    // Right to left turns Near and Far round: `h` stays the side on the screen.
                    sf.FormatFlags |= StringFormatFlags.DirectionRightToLeft;
                    if (h != StringAlignment.Center) sf.Alignment = h == StringAlignment.Near ? StringAlignment.Far : StringAlignment.Near;
                }
                g.DrawString(s, f, b, r, sf);
            }
        }

        void Say(Graphics g, string s, Font f, Color c, RectangleF r, StringAlignment h) { Say(g, s, f, c, r, h, false); }

        float Wide(Graphics g, string s, Font f)
        {
            using (var sf = new StringFormat(StringFormat.GenericTypographic))
            {
                sf.FormatFlags |= StringFormatFlags.MeasureTrailingSpaces;
                if (Ar) sf.FormatFlags |= StringFormatFlags.DirectionRightToLeft;
                return g.MeasureString(s, f, 2000, sf).Width;
            }
        }

        // A row's icon, drawn in a box of 20 by 20 at `r` (lines of the colour `c`).
        void DrawIcon(Graphics g, string row, RectangleF r, Color c, bool on)
        {
            var saved = g.Save();
            g.TranslateTransform(r.X, r.Y);
            g.ScaleTransform(r.Width / 20f, r.Height / 20f);
            using (var pen = new Pen(c, 1.7f) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
            using (var b = new SolidBrush(c))
            {
                switch (row)
                {
                    case "drive":
                        foreach (var w in new[] { new RectangleF(2.5f, 2, 3.4f, 5.4f), new RectangleF(14.1f, 2, 3.4f, 5.4f), new RectangleF(2.5f, 12.6f, 3.4f, 5.4f), new RectangleF(14.1f, 12.6f, 3.4f, 5.4f) })
                            using (var p = Round(w, 1.2f)) g.FillPath(b, p);
                        g.DrawLine(pen, 6.5f, 4.7f, 13.5f, 4.7f);
                        g.DrawLine(pen, 6.5f, 15.3f, 13.5f, 15.3f);
                        g.DrawLine(pen, 10, 4.7f, 10, 15.3f);
                        break;
                    case "manual":
                        g.DrawLine(pen, 4, 5, 4, 15.5f);
                        g.DrawLine(pen, 10, 5, 10, 15.5f);
                        g.DrawLine(pen, 16, 5, 16, 10);
                        g.DrawLine(pen, 4, 10, 16, 10);
                        g.FillEllipse(b, 1.8f, 2.2f, 4.4f, 4.4f);
                        g.FillEllipse(b, 7.8f, 2.2f, 4.4f, 4.4f);
                        g.FillEllipse(b, 13.8f, 2.2f, 4.4f, 4.4f);
                        break;
                    case "quickshift":
                        g.FillPolygon(b, new[] { new PointF(11.6f, 1.6f), new PointF(4, 11.2f), new PointF(9, 11.2f), new PointF(8, 18.4f), new PointF(16, 8.4f), new PointF(11, 8.4f) });
                        break;
                    case "tc":
                        g.DrawEllipse(pen, 4.4f, 1.8f, 11.2f, 11.2f);
                        g.FillEllipse(b, 8.4f, 5.8f, 3.2f, 3.2f);
                        g.DrawBezier(pen, 2.5f, 17, 4.5f, 14.6f, 6.5f, 19.2f, 8.6f, 16.6f);
                        g.DrawBezier(pen, 11.4f, 17, 13.4f, 14.6f, 15.4f, 19.2f, 17.5f, 16.6f);
                        break;
                    case "launch":
                        g.DrawLine(pen, 4.5f, 2.5f, 4.5f, 18);
                        using (var p = new GraphicsPath())
                        {
                            p.AddBezier(4.5f, 3.5f, 8, 1.5f, 11, 6, 16, 3.6f);
                            p.AddLine(16, 3.6f, 16, 10.6f);
                            p.AddBezier(16, 10.6f, 11, 13, 8, 8.5f, 4.5f, 10.5f);
                            p.CloseFigure();
                            using (var soft = new SolidBrush(A(c.A / 3, c))) g.FillPath(soft, p);
                            g.DrawPath(pen, p);
                        }
                        break;
                    case "slideaid":
                        g.DrawLine(pen, 5.5f, 17.5f, 5.5f, 8.5f);
                        g.DrawArc(pen, 5.5f, 4, 9, 9, 180, 180);
                        g.DrawLine(pen, 14.5f, 8.5f, 14.5f, 15.5f);
                        g.DrawLines(pen, new[] { new PointF(11.3f, 12.8f), new PointF(14.5f, 16.2f), new PointF(17.7f, 12.8f) });
                        break;
                    case "garage":
                        using (var thick = new Pen(c, 2.6f) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                            g.DrawLine(thick, 4.2f, 15.8f, 11.2f, 8.8f);
                        g.DrawArc(pen, 9.6f, 2.4f, 8, 8, 350, 250);
                        break;
                    case "kits":
                        using (var p = Round(new RectangleF(4.2f, 9, 11.6f, 8.6f), 2.2f)) g.DrawPath(pen, p);
                        g.FillEllipse(b, 8.8f, 12, 2.4f, 2.4f);
                        if (on)
                        {
                            // Open: the shackle swung up, its far leg free.
                            g.DrawArc(pen, 6.4f, 1.6f, 7.2f, 7.2f, 180, 180);
                            g.DrawLine(pen, 6.4f, 5.2f, 6.4f, 9);
                        }
                        else
                        {
                            g.DrawArc(pen, 6.4f, 3, 7.2f, 7.2f, 180, 180);
                            g.DrawLine(pen, 6.4f, 6.6f, 6.4f, 9);
                            g.DrawLine(pen, 13.6f, 6.6f, 13.6f, 9);
                        }
                        break;
                    case "free":
                        // A price tag with nothing on it.
                        using (var p = new GraphicsPath())
                        {
                            p.AddPolygon(new[] { new PointF(3, 10), new PointF(9.5f, 3.5f), new PointF(16.5f, 3.5f), new PointF(16.5f, 10.5f), new PointF(10, 17) });
                            g.DrawPath(pen, p);
                        }
                        g.FillEllipse(b, 12.4f, 5.6f, 2.4f, 2.4f);
                        if (!on) g.DrawLine(pen, 6.6f, 9.4f, 10.6f, 13.4f);
                        break;
                    case "anycar":
                        // A car's side under a beacon.
                        g.DrawLine(pen, 2.5f, 14, 17.5f, 14);
                        g.DrawLine(pen, 5, 14, 6.8f, 9.4f); g.DrawLine(pen, 6.8f, 9.4f, 13.2f, 9.4f); g.DrawLine(pen, 13.2f, 9.4f, 15, 14);
                        g.FillEllipse(b, 4.6f, 14, 3.2f, 3.2f); g.FillEllipse(b, 12.2f, 14, 3.2f, 3.2f);
                        g.FillRectangle(b, 8.6f, 6.6f, 2.8f, 2.8f);
                        if (on) { g.DrawLine(pen, 10, 2.6f, 10, 4.4f); g.DrawLine(pen, 6.4f, 4, 7.6f, 5.2f); g.DrawLine(pen, 13.6f, 4, 12.4f, 5.2f); }
                        break;
                    case "height":
                        // A car's side over the road, an arrow up and down beside it.
                        g.DrawLine(pen, 2, 17.5f, 18, 17.5f);
                        using (var p = Round(new RectangleF(2.6f, 8.6f, 9.4f, 4.6f), 1.6f)) g.DrawPath(pen, p);
                        g.FillEllipse(b, 3.6f, 12.4f, 3.2f, 3.2f);
                        g.FillEllipse(b, 7.8f, 12.4f, 3.2f, 3.2f);
                        g.DrawLine(pen, 15.4f, 3, 15.4f, 14);
                        g.DrawLines(pen, new[] { new PointF(13.2f, 5.4f), new PointF(15.4f, 3), new PointF(17.6f, 5.4f) });
                        g.DrawLines(pen, new[] { new PointF(13.2f, 11.6f), new PointF(15.4f, 14), new PointF(17.6f, 11.6f) });
                        break;
                    case "wheelpos":
                        // A wheel, an arrow forward and back over it.
                        g.DrawEllipse(pen, 5.2f, 9.2f, 9.6f, 9.6f);
                        g.FillEllipse(b, 8.6f, 12.6f, 2.8f, 2.8f);
                        g.DrawLine(pen, 3, 4.6f, 17, 4.6f);
                        g.DrawLines(pen, new[] { new PointF(5.4f, 2.4f), new PointF(3, 4.6f), new PointF(5.4f, 6.8f) });
                        g.DrawLines(pen, new[] { new PointF(14.6f, 2.4f), new PointF(17, 4.6f), new PointF(14.6f, 6.8f) });
                        break;
                    case "gauge":
                        g.DrawArc(pen, 2.6f, 4.2f, 14.8f, 14.8f, 160, 220);
                        g.DrawLine(pen, 10, 11.6f, 13.8f, 7.2f);
                        g.FillEllipse(b, 8.5f, 10.1f, 3, 3);
                        break;
                    case "menu":
                        g.DrawLine(pen, 3, 5, 17, 5);
                        g.DrawLine(pen, 3, 10, 17, 10);
                        g.DrawLine(pen, 3, 15, 17, 15);
                        g.FillEllipse(b, 5, 2.8f, 4.4f, 4.4f);
                        g.FillEllipse(b, 11, 7.8f, 4.4f, 4.4f);
                        g.FillEllipse(b, 6.6f, 12.8f, 4.4f, 4.4f);
                        break;
                    case "menulang":
                        g.DrawEllipse(pen, 2.8f, 2.8f, 14.4f, 14.4f);
                        g.DrawEllipse(pen, 6.6f, 2.8f, 6.8f, 14.4f);
                        g.DrawLine(pen, 2.8f, 10, 17.2f, 10);
                        break;
                    case "show":
                        g.DrawBezier(pen, 2, 10, 6, 3.6f, 14, 3.6f, 18, 10);
                        g.DrawBezier(pen, 2, 10, 6, 16.4f, 14, 16.4f, 18, 10);
                        g.FillEllipse(b, 7.5f, 7.5f, 5, 5);
                        break;
                    case "style":
                        using (var p = Round(new RectangleF(3, 3, 6, 6), 1.4f)) g.DrawPath(pen, p);
                        using (var p = Round(new RectangleF(11, 3, 6, 6), 1.4f)) g.DrawPath(pen, p);
                        using (var p = Round(new RectangleF(3, 11, 6, 6), 1.4f)) g.DrawPath(pen, p);
                        using (var p = Round(new RectangleF(11, 11, 6, 6), 1.4f)) g.FillPath(b, p);
                        break;
                    case "theme":
                        using (var p = new GraphicsPath())
                        {
                            p.AddBezier(10, 2.2f, 7.4f, 6.4f, 4.8f, 9.4f, 4.8f, 12.4f);
                            p.AddArc(4.8f, 7.2f, 10.4f, 10.4f, 180, -180);
                            p.AddBezier(15.2f, 12.4f, 15.2f, 9.4f, 12.6f, 6.4f, 10, 2.2f);
                            p.CloseFigure();
                            using (var soft = new SolidBrush(A(c.A / 3, c))) g.FillPath(soft, p);
                            g.DrawPath(pen, p);
                        }
                        break;
                    case "garagear":
                        // The letter ain, for Arabic.
                        using (var f = new Font("Segoe UI", 13f, FontStyle.Bold, GraphicsUnit.Pixel))
                        using (var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center })
                            g.DrawString("\u0639", f, b, new RectangleF(0, -1, 20, 20), sf);
                        break;
                    case "size":
                    case "menusize":
                        g.DrawLine(pen, 4.5f, 15.5f, 15.5f, 4.5f);
                        g.DrawLines(pen, new[] { new PointF(10.5f, 4), new PointF(16, 4), new PointF(16, 9.5f) });
                        g.DrawLines(pen, new[] { new PointF(4, 10.5f), new PointF(4, 16), new PointF(9.5f, 16) });
                        break;
                    case "opacity":
                        g.DrawEllipse(pen, 3, 3, 14, 14);
                        g.FillPie(b, 3, 3, 14, 14, -90, 180);
                        break;
                    case "units":
                        g.DrawLine(pen, 3, 6.6f, 17, 6.6f);
                        g.DrawLines(pen, new[] { new PointF(13.8f, 3.4f), new PointF(17, 6.6f), new PointF(13.8f, 9.8f) });
                        g.DrawLine(pen, 3, 13.4f, 17, 13.4f);
                        g.DrawLines(pen, new[] { new PointF(6.2f, 10.2f), new PointF(3, 13.4f), new PointF(6.2f, 16.6f) });
                        break;
                    case "perfshow":
                        g.DrawEllipse(pen, 3.6f, 5, 12.8f, 12.8f);
                        g.DrawLine(pen, 10, 2, 10, 5);
                        g.DrawLine(pen, 7.8f, 2, 12.2f, 2);
                        g.DrawLine(pen, 10, 11.4f, 13, 8.4f);
                        break;
                    case "perfpower":
                        g.DrawLines(pen, new[] { new PointF(3, 3), new PointF(3, 17), new PointF(17, 17) });
                        g.DrawBezier(pen, 5.4f, 14.6f, 9, 14, 10.5f, 6, 16.6f, 5);
                        break;
                    case "perfreset":
                        g.DrawArc(pen, 3.4f, 3.4f, 13.2f, 13.2f, 30, 300);
                        g.DrawLines(pen, new[] { new PointF(11.6f, 7.2f), new PointF(15.9f, 6.9f), new PointF(16.4f, 2.6f) });
                        break;
                    case "place":
                    case "menuplace":
                        g.DrawLine(pen, 10, 2.6f, 10, 17.4f);
                        g.DrawLine(pen, 2.6f, 10, 17.4f, 10);
                        g.DrawLines(pen, new[] { new PointF(7.8f, 4.8f), new PointF(10, 2.6f), new PointF(12.2f, 4.8f) });
                        g.DrawLines(pen, new[] { new PointF(7.8f, 15.2f), new PointF(10, 17.4f), new PointF(12.2f, 15.2f) });
                        g.DrawLines(pen, new[] { new PointF(4.8f, 7.8f), new PointF(2.6f, 10), new PointF(4.8f, 12.2f) });
                        g.DrawLines(pen, new[] { new PointF(15.2f, 7.8f), new PointF(17.4f, 10), new PointF(15.2f, 12.2f) });
                        break;
                    case "gaugex":
                    case "menux":
                        g.DrawLine(pen, 2.6f, 10, 17.4f, 10);
                        g.DrawLines(pen, new[] { new PointF(6, 6.6f), new PointF(2.6f, 10), new PointF(6, 13.4f) });
                        g.DrawLines(pen, new[] { new PointF(14, 6.6f), new PointF(17.4f, 10), new PointF(14, 13.4f) });
                        break;
                    case "gaugey":
                    case "menuy":
                        g.DrawLine(pen, 10, 2.6f, 10, 17.4f);
                        g.DrawLines(pen, new[] { new PointF(6.6f, 6), new PointF(10, 2.6f), new PointF(13.4f, 6) });
                        g.DrawLines(pen, new[] { new PointF(6.6f, 14), new PointF(10, 17.4f), new PointF(13.4f, 14) });
                        break;
                    default:
                        g.FillEllipse(b, 7.5f, 7.5f, 5, 5);
                        break;
                }
            }
            g.Restore(saved);
        }

        // A switch, on or off, in `r`; its knob is at the far side when on (the left in Arabic).
        void Switch(Graphics g, RectangleF r, bool on, Color accent, Color accent2)
        {
            using (var p = Round(r, r.Height / 2))
            {
                if (on) using (var b = new LinearGradientBrush(r, accent, accent2, 0f)) g.FillPath(b, p);
                else using (var b = new SolidBrush(Color.FromArgb(46, 255, 255, 255))) g.FillPath(b, p);
                using (var pen = new Pen(Color.FromArgb(on ? 90 : 50, 255, 255, 255), 1)) g.DrawPath(pen, p);
            }
            float d = r.Height - 6;
            bool far = on != Ar;
            float x = far ? r.Right - d - 3 : r.X + 3;
            // (The track runs from the accent at the left to its second colour at the right.)
            Color knob = !on ? Color.FromArgb(170, 255, 255, 255) : Bright(far ? accent2 : accent) ? Ink : Color.White;
            using (var b = new SolidBrush(knob)) g.FillEllipse(b, x, r.Y + 3, d, d);
        }

        // A line of keys and what they do, centred in the panel at `y`: each a small cap and a word.
        void KeyLine(Graphics g, float y, string[] keys, string[] words)
        {
            using (var kf = Fnt(11, true))
            using (var wf = Fnt(11.5f, false))
            {
                const float GAP = 12, IN = 5, CAP = 20;
                var kw = new float[keys.Length];
                var ww = new float[keys.Length];
                float total = 0;
                for (int i = 0; i < keys.Length; i++)
                {
                    kw[i] = Math.Max(CAP, Wide(g, keys[i], kf) + 12);
                    ww[i] = Wide(g, words[i], wf) + 2;
                    total += kw[i] + IN + ww[i] + (i > 0 ? GAP : 0);
                }
                float x = Ar ? (W + total) / 2 : (W - total) / 2;
                for (int i = 0; i < keys.Length; i++)
                {
                    float cx = Ar ? x - kw[i] : x;
                    var cap = new RectangleF(cx, y, kw[i], CAP);
                    using (var p = Round(cap, 5))
                    {
                        using (var b = new SolidBrush(Color.FromArgb(34, 255, 255, 255))) g.FillPath(b, p);
                        using (var pen = new Pen(Color.FromArgb(70, 255, 255, 255), 1)) g.DrawPath(pen, p);
                    }
                    // (A key's name reads left to right in either language.)
                    using (var kb = new SolidBrush(A(235, Color.White)))
                    using (var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center })
                    {
                        sf.FormatFlags |= StringFormatFlags.NoWrap;
                        g.DrawString(keys[i], kf, kb, new RectangleF(cap.X - 4, cap.Y - 0.5f, cap.Width + 8, cap.Height), sf);
                    }
                    float wx = Ar ? cx - IN - ww[i] : cx + kw[i] + IN;
                    Say(g, words[i], wf, A(160, Color.White), new RectangleF(wx - 4, y, ww[i] + 8, CAP), StringAlignment.Center);
                    float step = kw[i] + IN + ww[i] + GAP;
                    x += Ar ? -step : step;
                }
            }
        }

        Bitmap Draw(GaugeSettings set, float dt)
        {
            string[] rows = Rows();
            int sel; int.TryParse(Get("sel"), out sel);
            string page = Get("page");
            // Height: rows, a header for each section, the hint and the keys.
            float h = HEAD + HINT + FOOT + PAD;
            string lastSec = null;
            foreach (var r in rows) { string s = Section(r); if (s != lastSec) { h += SECTION; lastSec = s; } h += ROW; }
            // Its size and place: the menu's settings page (left by default, in the middle of the height); never
            // taller than the screen.
            float k = dpi * MenuSize() / 100f;
            k = Math.Min(k, (screen.Height - 16f) / (h + 24));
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
            // Not over the gauge: above or below it when there is room, else beside it.
            if (!Avoid.IsEmpty && new Rectangle(x, y, pw, ph).IntersectsWith(Avoid))
            {
                int gap = (int)(12 * dpi);
                bool low = Avoid.Y + Avoid.Height / 2 > screen.Y + screen.Height / 2, far = Avoid.X + Avoid.Width / 2 > screen.X + screen.Width / 2;
                int clear = low ? Avoid.Y - gap - ph : Avoid.Bottom + gap, beside = far ? Avoid.X - gap - pw : Avoid.Right + gap;
                if (clear >= screen.Y && clear + ph <= screen.Bottom) y = clear;
                else if (beside >= screen.X && beside + pw <= screen.Right) x = beside;
            }
            if (Left != x || Top != y || Width != pw || Height != ph) Bounds = new Rectangle(x, y, pw, ph);

            // The accent: the gauge's colour.
            var theme = Theme.Get(set.Theme);
            Color accent = theme.Rim1, accent2 = theme.Rim2, soft = Light(theme.Accent, 0.35f);

            var bmp = new Bitmap(pw, ph, PixelFormat.Format32bppPArgb);
            using (var g = Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                g.ScaleTransform(k, k);
                g.TranslateTransform(12, 12);
                var panel = new RectangleF(0, 0, W, h);
                // Shadow, body, a glow of the accent at the top, border.
                for (int i = 7; i >= 1; i--)
                    using (var p = Round(new RectangleF(panel.X - i, panel.Y - i + 4, panel.Width + 2 * i, panel.Height + 2 * i), 20 + i))
                    using (var b = new SolidBrush(Color.FromArgb(9, 0, 0, 0))) g.FillPath(b, p);
                using (var p = Round(panel, 20))
                {
                    using (var b = new LinearGradientBrush(panel, Color.FromArgb(246, 24, 22, 32), Color.FromArgb(246, 11, 10, 16), 90f)) g.FillPath(b, p);
                    var clip = g.Clip;
                    g.SetClip(p, CombineMode.Intersect);
                    var glow = new RectangleF(-60, -150, W + 120, 250);
                    using (var gp = new GraphicsPath())
                    {
                        gp.AddEllipse(glow);
                        using (var b = new PathGradientBrush(gp))
                        {
                            b.CenterColor = A(70, accent);
                            b.SurroundColors = new[] { A(0, accent) };
                            g.FillPath(b, gp);
                        }
                    }
                    g.Clip = clip;
                    using (var pen = new Pen(Color.FromArgb(54, 255, 255, 255), 1)) g.DrawPath(pen, p);
                }

                // Header: the logo, the name and where we are; the gearbox at the far side.
                var logo = Ar ? new RectangleF(W - PAD - 6 - 44, 20, 44, 44) : new RectangleF(PAD + 6, 20, 44, 44);
                using (var p = Round(logo, 13))
                {
                    using (var b = new LinearGradientBrush(logo, accent, accent2, 45f)) g.FillPath(b, p);
                    using (var pen = new Pen(Color.FromArgb(80, 255, 255, 255), 1)) g.DrawPath(pen, p);
                }
                var mid = Color.FromArgb((accent.R + accent2.R) / 2, (accent.G + accent2.G) / 2, (accent.B + accent2.B) / 2);
                DrawIcon(g, "manual", new RectangleF(logo.X + 10, logo.Y + 10, 24, 24), Bright(mid) ? Ink : Color.White, true);
                float nameX = Ar ? PAD + 100 : logo.Right + 12, nameW = W - 2 * PAD - 6 - 44 - 12 - 100;
                var name = new RectangleF(nameX, 19, nameW, 28);
                using (var f = Fnt(21, true)) Say(g, "ManualVI", f, Color.White, name, Ar ? StringAlignment.Far : StringAlignment.Near);
                string crumb = page == "gauge" ? L("المنيو  ‹  العداد ولوحة الأداء", "Menu  ›  Gauge and performance") : page == "menu" ? L("المنيو  ‹  إعدادات المنيو", "Menu  ›  Menu settings") : L("المنيو الرئيسي", "Main menu");
                crumb += "  ·  By Lqpv";
                using (var f = Fnt(12, false)) Say(g, crumb, f, A(150, Color.White), new RectangleF(nameX, 45, nameW, 18), Ar ? StringAlignment.Far : StringAlignment.Near);
                // The gearbox now, as a small tag.
                bool manual = Get("manual") == "1";
                string tag = manual ? L("عادي", "MANUAL") : L("أوتوماتيك", "AUTO");
                using (var f = Fnt(11.5f, true))
                {
                    float tw = Wide(g, tag, f) + 30;
                    var tr = Ar ? new RectangleF(PAD + 6, 30, tw, 24) : new RectangleF(W - PAD - 6 - tw, 30, tw, 24);
                    using (var p = Round(tr, 12))
                    {
                        using (var b = new SolidBrush(manual ? A(60, accent) : Color.FromArgb(26, 255, 255, 255))) g.FillPath(b, p);
                        using (var pen = new Pen(manual ? A(170, accent) : Color.FromArgb(60, 255, 255, 255), 1)) g.DrawPath(pen, p);
                    }
                    float dot = Ar ? tr.Right - 16 : tr.X + 9;
                    using (var b = new SolidBrush(manual ? soft : Color.FromArgb(150, 255, 255, 255))) g.FillEllipse(b, dot, tr.Y + 8.5f, 7, 7);
                    var tt = Ar ? new RectangleF(tr.X + 2, tr.Y - 0.5f, tr.Width - 18, tr.Height) : new RectangleF(tr.X + 16, tr.Y - 0.5f, tr.Width - 18, tr.Height);
                    Say(g, tag, f, manual ? Color.White : A(190, Color.White), tt, StringAlignment.Center);
                }

                // Rows.
                if (page != lastPage) { lastPage = page; selY = -1; }
                float yy = HEAD;
                lastSec = null;
                for (int i = 0; i < rows.Length; i++)
                {
                    string r = rows[i], s = Section(r);
                    if (s != lastSec)
                    {
                        lastSec = s;
                        // The section's name, and a line to the far edge.
                        using (var f = Fnt(11, true))
                        {
                            float sw = Wide(g, s, f) + 4;
                            var sr = new RectangleF(PAD + 8, yy + 8, W - 2 * PAD - 16, 18);
                            Say(g, s, f, soft, sr, Ar ? StringAlignment.Far : StringAlignment.Near);
                            float x1 = Ar ? PAD + 8 : PAD + 8 + sw + 8, x2 = Ar ? W - PAD - 8 - sw - 8 : W - PAD - 8;
                            using (var b = new LinearGradientBrush(new RectangleF(x1 - 1, yy + 16, x2 - x1 + 2, 2), A(Ar ? 0 : 90, soft), A(Ar ? 90 : 0, soft), 0f))
                                g.FillRectangle(b, x1, yy + 17, x2 - x1, 1);
                        }
                        yy += SECTION;
                    }
                    var row = new RectangleF(PAD, yy + 2, W - 2 * PAD, ROW - 4);
                    bool on = i == sel;
                    if (on)
                    {
                        // The highlight slides to the selected row.
                        selY = selY < 0 ? row.Y : selY + (row.Y - selY) * (1 - (float)Math.Exp(-dt * 22));
                        var hr = new RectangleF(row.X, selY, row.Width, row.Height);
                        using (var p = Round(hr, 12))
                        {
                            // (Fainter for a light colour, for the white text on it.)
                            int strong = Bright(accent) ? 105 : 150;
                            using (var b = new LinearGradientBrush(hr, A(Ar ? 40 : strong, accent), A(Ar ? strong : 40, accent2), 0f)) g.FillPath(b, p);
                            using (var pen = new Pen(A(150, Light(accent, 0.4f)), 1)) g.DrawPath(pen, p);
                        }
                        // A bright bar at its near edge.
                        var bar = Ar ? new RectangleF(hr.Right - 4, hr.Y + 10, 3, hr.Height - 20) : new RectangleF(hr.X + 1, hr.Y + 10, 3, hr.Height - 20);
                        using (var p = Round(bar, 1.5f))
                        using (var b = new SolidBrush(Color.White)) g.FillPath(b, p);
                    }
                    bool toggle = IsToggle(r), isOn = toggle && IsOn(r, set);
                    // The icon in its tile.
                    var tile = Ar ? new RectangleF(row.Right - 10 - TILE, row.Y + (row.Height - TILE) / 2, TILE, TILE) : new RectangleF(row.X + 10, row.Y + (row.Height - TILE) / 2, TILE, TILE);
                    using (var p = Round(tile, 9))
                    using (var b = new SolidBrush(on ? Color.FromArgb(52, 255, 255, 255) : A(34, accent))) g.FillPath(b, p);
                    DrawIcon(g, r, new RectangleF(tile.X + 6, tile.Y + 6, TILE - 12, TILE - 12), on ? Color.White : soft, r != "kits" || isOn);
                    // The label, then the value at the far side.
                    float inner = row.Width - 10 - TILE - 10 - 12, labW = inner * 0.5f, valW = inner - labW;
                    var lab = Ar ? new RectangleF(tile.X - 10 - labW, row.Y, labW, row.Height) : new RectangleF(tile.Right + 10, row.Y, labW, row.Height);
                    var val = Ar ? new RectangleF(row.X + 12, row.Y, valW, row.Height) : new RectangleF(row.Right - 12 - valW, row.Y, valW, row.Height);
                    using (var f = Fnt(15, on)) Say(g, Label(r), f, on ? Color.White : A(215, Color.White), lab, Ar ? StringAlignment.Far : StringAlignment.Near);
                    string v = Value(r, set);
                    if (toggle)
                    {
                        // A switch, and its state in words beside it.
                        var sw = Ar ? new RectangleF(val.X, row.Y + row.Height / 2 - 11, 40, 22) : new RectangleF(val.Right - 40, row.Y + row.Height / 2 - 11, 40, 22);
                        Switch(g, sw, isOn, accent, accent2);
                        var wr = Ar ? new RectangleF(sw.Right + 8, val.Y, val.Width - 48, val.Height) : new RectangleF(val.X, val.Y, val.Width - 48, val.Height);
                        using (var f = Fnt(12.5f, on)) Say(g, v, f, isOn ? (on ? Color.White : A(220, Color.White)) : A(130, Color.White), wr, Ar ? StringAlignment.Near : StringAlignment.Far);
                    }
                    else if (IsPage(r))
                    {
                        // A row that opens a page: an arrow that way.
                        float cx = Ar ? val.X + 6 : val.Right - 6, cy = row.Y + row.Height / 2, d = Ar ? 5 : -5;
                        using (var pen = new Pen(on ? Color.White : A(150, Color.White), 2) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                            g.DrawLines(pen, new[] { new PointF(cx + d, cy - 5.5f), new PointF(cx, cy), new PointF(cx + d, cy + 5.5f) });
                    }
                    else
                    {
                        if (r == "theme")
                        {
                            // A swatch of the colour beside its name.
                            float sx = Ar ? val.X : val.Right - 16, sy = row.Y + row.Height / 2 - 8;
                            using (var b = new LinearGradientBrush(new RectangleF(sx, sy, 16, 16), theme.Rim1, theme.Rim2, 45f)) g.FillEllipse(b, sx, sy, 16, 16);
                            using (var pen = new Pen(Color.FromArgb(120, 255, 255, 255), 1)) g.DrawEllipse(pen, sx, sy, 16, 16);
                            val = Ar ? new RectangleF(val.X + 24, val.Y, val.Width - 24, val.Height) : new RectangleF(val.X, val.Y, val.Width - 24, val.Height);
                        }
                        else if (r == "tc")
                        {
                            // Its level as three bars.
                            int level; int.TryParse(Get("tc"), out level);
                            for (int n = 0; n < 3; n++)
                            {
                                float bh = 7 + n * 4, bx = Ar ? val.X + (2 - n) * 7 : val.Right - 19 + n * 7;
                                using (var p = Round(new RectangleF(bx, row.Y + row.Height / 2 + 8 - bh, 5, bh), 1.5f))
                                using (var b = new SolidBrush(n < level ? (on ? Color.White : soft) : Color.FromArgb(46, 255, 255, 255))) g.FillPath(b, p);
                            }
                            val = Ar ? new RectangleF(val.X + 28, val.Y, val.Width - 28, val.Height) : new RectangleF(val.X, val.Y, val.Width - 28, val.Height);
                        }
                        bool pressed = r == "perfreset" || r == "garage";
                        string shown = on && !pressed ? "‹  " + v + "  ›" : v;
                        // A long value is written smaller rather than cut.
                        float size = 14.5f;
                        for (; size > 10; size -= 0.5f)
                            using (var f = Fnt(size, true))
                                if (Wide(g, shown, f) <= val.Width - 4) break;
                        using (var f = Fnt(size, true)) Say(g, shown, f, on ? Color.White : A(175, Color.White), val, Ar ? StringAlignment.Near : StringAlignment.Far);
                    }
                    yy += ROW;
                }

                // What the selected row does.
                string hint = sel >= 0 && sel < rows.Length ? Hint(rows[sel]) : "";
                var hintBox = new RectangleF(PAD, yy + 8, W - 2 * PAD, HINT - 10);
                using (var p = Round(hintBox, 10))
                using (var b = new SolidBrush(Color.FromArgb(18, 255, 255, 255))) g.FillPath(b, p);
                if (hint != "")
                {
                    float size = 12.5f;
                    var inside = new RectangleF(hintBox.X + 12, hintBox.Y + 1, hintBox.Width - 24, hintBox.Height - 2);
                    // Two lines at most: smaller when it needs more.
                    for (; size > 10; size -= 0.5f)
                        using (var f = Fnt(size, false))
                            if (Wide(g, hint, f) <= inside.Width * 1.9f) break;
                    using (var f = Fnt(size, false)) Say(g, hint, f, A(205, Color.White), inside, StringAlignment.Center, true);
                }
                yy += HINT;

                // Footer: the keys, then the pad's.
                KeyLine(g, yy + 8, new[] { "Home", "▲ ▼", "◄ ►", "Enter", "Esc" },
                    new[] { L("إغلاق", "close"), L("اختيار", "pick"), L("تغيير", "change"), L("دخول", "open"), L("رجوع", "back") });
                KeyLine(g, yy + 34, new[] { "R1 + ◄", Ar ? "✕" : "A  ✕", Ar ? "○" : "B  ○" },
                    new[] { L("فتح وإغلاق", "open / close"), L("دخول وتغيير", "open / change"), L("رجوع", "back") });
            }
            return bmp;
        }

        // A picture of the menu (for checking the drawing): the state in `stateFile`, the gauge's colour `theme`.
        public static void Shot(string stateFile, string theme, int width, int height, string path)
        {
            using (var m = new MenuOverlay(stateFile, new Rectangle(0, 0, width, height), 1))
            {
                m.Read();
                var set = new GaugeSettings { Theme = theme };
                using (var bmp = m.Draw(set, 1)) bmp.Save(path, ImageFormat.Png);
            }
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
