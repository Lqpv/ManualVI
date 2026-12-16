// ManualVI.exe: the window that makes or changes a car's own livery. The sheet (2048 x 2048, the car's body
// unfolded) is shown with the game's own livery as a faint guide; the user picks a base (a colour, the game's
// livery, a whole picture of their own), lays pictures and texts over it with the mouse, and saves. Also the
// small window that picks the car. Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Windows.Forms;

namespace ManualVI
{
    class LiveryEditor : Form
    {
        // A picture or a text laid on the sheet: its middle and width in the sheet's pixels.
        class Layer
        {
            public Bitmap Img;
            public string Name;
            public float X = Liveries.S / 2f, Y = Liveries.S / 2f, Width = 520, Angle;
            public bool Flip;
            public float Height { get { return Width * Img.Height / Img.Width; } }
        }

        class Canvas : Panel
        {
            public Canvas() { DoubleBuffered = true; ResizeRedraw = true; SetStyle(ControlStyles.Selectable, true); TabStop = true; }
        }

        const int S = Liveries.S, SideW = 340, SideH = 640, Pad = 16;
        static readonly Color Back = Theme.Bg, Field = Theme.Field, Edge = Theme.FieldLine;

        readonly bool ar;
        readonly LiveryCar car;
        string game;
        Color baseColour = Color.FromArgb(226, 228, 232);
        Bitmap baseImage;      // null: the plain colour
        Bitmap baseShown;      // ... at the canvas's size
        Bitmap guide;          // the game's own livery
        readonly List<Layer> layers = new List<Layer>();
        Layer sel;
        bool dragging, syncing;
        PointF grab;
        Color textColour = Color.Black;

        readonly Canvas canvas;
        readonly Panel side;
        readonly CheckBox guideBox, gridBox, flipBox, boldBox;
        readonly TextBox textBox;
        readonly ComboBox fontBox;
        readonly ListBox layersBox;
        readonly TrackBar sizeBar, angleBar;
        readonly Button colourButton, gameButton, textColourButton, savedButton;
        readonly Label status;

        // Whether a livery was saved.
        public bool Changed { get; private set; }

        string L(string ar_, string en) { return ar ? ar_ : en; }

        public LiveryEditor(bool arabic, LiveryCar car, string game)
        {
            ar = arabic;
            this.car = car;
            this.game = game;
            Text = string.Format(L("تلبيسة {0}", "{0} livery"), car.Shown);
            Font = Theme.UiFont(9.5f, false);
            AutoScaleMode = AutoScaleMode.None;
            FormBorderStyle = FormBorderStyle.Sizable;
            MinimizeBox = false;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.CenterParent;
            BackColor = Back;
            ForeColor = Theme.Text;
            ClientSize = new Size(Pad + SideH + Pad + SideW + Pad, SideH + 2 * Pad);
            MinimumSize = Size;
            if (ar) { RightToLeft = RightToLeft.Yes; RightToLeftLayout = true; }

            canvas = new Canvas { BackColor = Color.Black, Cursor = Cursors.SizeAll };
            canvas.Paint += (s, e) => PaintCanvas(e.Graphics);
            canvas.MouseDown += CanvasDown;
            canvas.MouseMove += CanvasMove;
            canvas.MouseUp += (s, e) => { dragging = false; };
            canvas.MouseWheel += CanvasWheel;
            canvas.MouseEnter += (s, e) => { if (ActiveControl != textBox) canvas.Focus(); };
            Controls.Add(canvas);
            side = new Panel { BackColor = Back, Size = new Size(SideW, SideH) };
            Controls.Add(side);

            Add(new Label { Text = car.Shown, Location = new Point(0, 0), Size = new Size(SideW, 28), Font = Theme.UiFont(14f, true), ForeColor = Color.White });
            Add(new Label { Location = new Point(0, 30), Size = new Size(SideW, 42), ForeColor = Theme.Muted, Font = Theme.UiFont(8.5f, false),
                Text = L("اللوحة هي جسم السيارة مفرود: الكبوت والسقف والجوانب والخلف. الخطوط الباهتة تلبيسة اللعبة، تدلّك كل جزء وين.",
                         "The sheet is the car's body laid flat: hood, roof, sides, rear. The faint picture is the game's livery, showing where each part is.") });

            Head(L("١  الأساس", "1  The base"), 74);
            colourButton = Btn(L("لون...", "Colour..."), 0, 94, 82, 28, false);
            colourButton.Click += (s, e) => PickBase();
            Btn(L("تلبيسة اللعبة", "Game's livery"), 88, 94, 118, 28, false).Click += (s, e) => UseGame();
            Btn(L("صورة كاملة...", "Whole picture..."), 212, 94, 128, 28, false).Click += (s, e) => UseFile();
            Btn(L("شبكة تجربة", "Test grid"), 0, 126, 118, 28, false).Click += (s, e) => { SetBase(Liveries.Grid()); Say(L("شبكة التجربة: احفظها وشوفها على السيارة في اللعبة، وتعرف كل خانة وين تطلع. بعدها فعّل «خانات الشبكة» هنا وحط صورك على الخانات اللي تبيها.", "Test grid: save it and look at the car in the game to learn where each cell lands. Then tick \"Grid cells\" here and place your pictures on the cells you want.")); };
            savedButton = Btn(L("تلبيستي المحفوظة", "My saved livery"), 124, 126, 150, 28, false);
            savedButton.Click += (s, e) => UseSaved();
            savedButton.Visible = File.Exists(Liveries.PngOf(car));
            guideBox = new CheckBox { Text = L("دليل الأجزاء (تلبيسة اللعبة)", "Parts guide (game's livery)"), Location = new Point(0, 158), Size = new Size(196, 24), Checked = true, ForeColor = Theme.Text, Cursor = Cursors.Hand };
            guideBox.CheckedChanged += (s, e) => canvas.Invalidate();
            Add(guideBox);
            // The test grid's cells over the sheet: after one look at the grid on the car, a part is found by its cells.
            gridBox = new CheckBox { Text = L("خانات الشبكة", "Grid cells"), Location = new Point(200, 158), Size = new Size(140, 24), ForeColor = Theme.Text, Cursor = Cursors.Hand };
            gridBox.CheckedChanged += (s, e) => canvas.Invalidate();
            Add(gridBox);
            gameButton = Btn(L("مجلد اللعبة (للدليل)...", "Game folder (for the guide)..."), 0, 156, 196, 26, false);
            gameButton.Click += (s, e) => PickGame();

            Head(L("٢  أضف فوقه صورك ونصوصك", "2  Lay your pictures and texts over it"), 186);
            Btn(L("＋ صورة...", "+ Picture..."), 0, 206, 100, 28, false).Click += (s, e) => AddPicture();
            textBox = new TextBox { Location = new Point(106, 207), Size = new Size(136, 26), BackColor = Field, ForeColor = Color.White, BorderStyle = BorderStyle.FixedSingle, Font = Theme.UiFont(10.5f, false) };
            Add(textBox);
            Btn(L("＋ نص", "+ Text"), 248, 206, 92, 28, false).Click += (s, e) => AddText();
            textColourButton = Btn("", 0, 238, 30, 28, false);
            textColourButton.BackColor = textColour;
            textColourButton.Click += (s, e) =>
            {
                using (var d = new ColorDialog { Color = textColour, FullOpen = true })
                    if (d.ShowDialog(this) == DialogResult.OK) { textColour = d.Color; textColourButton.BackColor = textColour; }
            };
            fontBox = new ComboBox { Location = new Point(36, 239), Size = new Size(206, 26), DropDownStyle = ComboBoxStyle.DropDownList, BackColor = Field, ForeColor = Theme.Text, FlatStyle = FlatStyle.Flat, MaxDropDownItems = 16 };
            foreach (var f in FontFamily.Families.Select(f => f.Name).Where(n => n.Length > 0).Distinct()) fontBox.Items.Add(f);
            fontBox.SelectedItem = "Segoe UI";
            if (fontBox.SelectedIndex < 0 && fontBox.Items.Count > 0) fontBox.SelectedIndex = 0;
            Add(fontBox);
            boldBox = new CheckBox { Text = L("عريض", "Bold"), Location = new Point(250, 240), Size = new Size(90, 24), Checked = true, ForeColor = Theme.Text, Cursor = Cursors.Hand };
            Add(boldBox);

            layersBox = new ListBox { Location = new Point(0, 270), Size = new Size(SideW, 70), BackColor = Field, ForeColor = Theme.Text, BorderStyle = BorderStyle.FixedSingle, IntegralHeight = false };
            layersBox.SelectedIndexChanged += (s, e) => { if (!syncing) Select(layersBox.SelectedIndex >= 0 ? layers[layersBox.SelectedIndex] : null); };
            Add(layersBox);
            Add(new Label { Text = L("الحجم", "Size"), Location = new Point(0, 348), Size = new Size(58, 22), ForeColor = Theme.Muted });
            sizeBar = Bar(60, 344, 24, 4096, 520);
            sizeBar.ValueChanged += (s, e) => { if (!syncing && sel != null) { sel.Width = sizeBar.Value; canvas.Invalidate(); } };
            Add(new Label { Text = L("الدوران", "Turn"), Location = new Point(0, 378), Size = new Size(58, 22), ForeColor = Theme.Muted });
            angleBar = Bar(60, 374, -180, 180, 0);
            angleBar.ValueChanged += (s, e) => { if (!syncing && sel != null) { sel.Angle = angleBar.Value; canvas.Invalidate(); } };
            flipBox = new CheckBox { Text = L("اعكسها", "Mirror"), Location = new Point(0, 406), Size = new Size(86, 24), ForeColor = Theme.Text, Cursor = Cursors.Hand };
            flipBox.CheckedChanged += (s, e) => { if (!syncing && sel != null) { sel.Flip = flipBox.Checked; canvas.Invalidate(); } };
            Add(flipBox);
            Btn(L("ربع لفة", "Quarter turn"), 88, 404, 84, 28, false).Click += (s, e) => { if (sel != null) { sel.Angle = ((int)sel.Angle + 270) % 360 - 180; Sync(); canvas.Invalidate(); } };
            Btn(L("كرّرها", "Copy"), 176, 404, 76, 28, false).Click += (s, e) => Duplicate();
            Btn(L("احذفها", "Delete"), 256, 404, 84, 28, false).Click += (s, e) => DeleteLayer();
            Add(new Label { Location = new Point(0, 436), Size = new Size(SideW, 36), ForeColor = Theme.Muted, Font = Theme.UiFont(8.5f, false),
                Text = L("اسحب العنصر بالماوس لمكانه، وعجلة الماوس تكبّره وتصغّره. «اعكسها» للجهة الثانية من السيارة.",
                         "Drag an item to its place; the mouse wheel sizes it. \"Mirror\" is for the car's other side.") });

            Head(L("٣  احفظ", "3  Save"), 476);
            var save = Btn(L("حفظ التلبيسة", "Save the livery"), 0, 496, 170, 36, true);
            save.Click += (s, e) => SaveAll();
            Btn(L("صدّر صورة png...", "Export a png..."), 176, 496, 164, 36, false).Click += (s, e) => Export();
            status = new Label { Location = new Point(0, 538), Size = new Size(SideW, 100), ForeColor = Theme.Accent2, Font = Theme.UiFont(9f, false) };
            Add(status);

            if (File.Exists(Liveries.PngOf(car))) UseSaved();
            LoadGuide();
            Say(L("في القراج: تجميل ← إبداعات ويلي ← «My Livery» (تلبيستي). التغيير يبان بعد تشغيل اللعبة من جديد.",
                  "In the garage: Cosmetics > Willie's Creations > \"My Livery\". A change shows after the game is started again."));
            Sync();
            Resize += (s, e) => Place();
            Place();
            HandleCreated += (s, e) => { try { int on = 1; DwmSetWindowAttribute(Handle, 20, ref on, 4); } catch { } };
        }

        [System.Runtime.InteropServices.DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h, int attr, ref int value, int size);

        void Add(Control c) { side.Controls.Add(c); }
        void Head(string text, int y) { Add(new Label { Text = text, Location = new Point(0, y), Size = new Size(SideW, 20), ForeColor = Theme.Accent2, Font = Theme.UiFont(9.5f, true) }); }

        Button Btn(string text, int x, int y, int w, int h, bool accent)
        {
            var b = new Button { Text = text, Location = new Point(x, y), Size = new Size(w, h), FlatStyle = FlatStyle.Flat, BackColor = accent ? Theme.Accent : Field,
                ForeColor = accent ? Theme.OnAccent : Color.White, Cursor = Cursors.Hand, Font = Theme.UiFont(accent ? 10.5f : 9f, accent) };
            b.FlatAppearance.BorderColor = accent ? Theme.Accent : Edge;
            Add(b);
            return b;
        }

        TrackBar Bar(int x, int y, int min, int max, int value)
        {
            var t = new TrackBar { Location = new Point(x, y), Size = new Size(SideW - x, 28), AutoSize = false, Minimum = min, Maximum = max, Value = value, TickStyle = TickStyle.None, BackColor = Back,
                SmallChange = Math.Max(1, (max - min) / 100), LargeChange = Math.Max(1, (max - min) / 16) };
            Add(t);
            return t;
        }

        // The sheet is a square as tall as the window allows; the controls stay beside it.
        void Place()
        {
            int n = Math.Max(200, Math.Min(ClientSize.Height - 2 * Pad, ClientSize.Width - SideW - 3 * Pad));
            canvas.SetBounds(Pad, Pad, n, n);
            side.Location = new Point(Pad + n + Pad, Pad);
            if (baseShown != null) { baseShown.Dispose(); baseShown = null; }
            canvas.Invalidate();
        }

        void Say(string text) { status.Text = text; }

        // ---- The base ---------------------------------------------------------------------------------------
        void SetBase(Bitmap b)
        {
            if (baseImage != null) baseImage.Dispose();
            baseImage = b;
            if (baseShown != null) { baseShown.Dispose(); baseShown = null; }
            canvas.Invalidate();
        }

        void PickBase()
        {
            using (var d = new ColorDialog { Color = baseColour, FullOpen = true })
                if (d.ShowDialog(this) == DialogResult.OK) { baseColour = d.Color; SetBase(null); }
        }

        void UseGame()
        {
            if (guide == null) { PickGame(); if (guide == null) return; }
            SetBase(new Bitmap(guide));
        }

        static Bitmap Read(string file, int most)
        {
            // (A copy: the file is not kept open.)
            using (var img = Image.FromFile(file))
            {
                float k = Math.Min(1f, most / (float)Math.Max(img.Width, img.Height));
                var b = new Bitmap(Math.Max(1, (int)(img.Width * k)), Math.Max(1, (int)(img.Height * k)), PixelFormat.Format32bppArgb);
                using (var g = Graphics.FromImage(b)) { g.InterpolationMode = InterpolationMode.HighQualityBicubic; g.DrawImage(img, 0, 0, b.Width, b.Height); }
                return b;
            }
        }

        void UseSaved()
        {
            try { SetBase(Read(Liveries.PngOf(car), S)); } catch { }
        }

        string PickFile()
        {
            using (var d = new OpenFileDialog { Filter = L("صور", "Pictures") + "|*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp;*.tif;*.tiff" })
                return d.ShowDialog(this) == DialogResult.OK ? d.FileName : null;
        }

        void UseFile()
        {
            string f = PickFile();
            if (f == null) return;
            try { SetBase(Read(f, S)); Say(L("الصورة الكاملة تتمدد على اللوحة كلها. أحسن شي صورة مربعة 2048×2048 مرسومة على الدليل.", "A whole picture is stretched over the sheet. Best: a square 2048×2048 picture drawn over the guide.")); }
            catch { Say(L("ما قدرت أفتح الصورة.", "The picture could not be opened.")); }
        }

        void LoadGuide()
        {
            if (guide != null) guide.Dispose();
            guide = Liveries.Stock(car, game);
            gameButton.Visible = guide == null;
            guideBox.Visible = guide != null;
            if (guide == null) Say(L("ما لقيت ملفات اللعبة، فالدليل ما يظهر. اضغط «مجلد اللعبة» واختر المجلد اللي فيه game_scarlett_master.exe.", "The game's files were not found, so there is no guide. Press \"Game folder\" and pick the folder with game_scarlett_master.exe."));
            canvas.Invalidate();
        }

        void PickGame()
        {
            using (var d = new FolderBrowserDialog { Description = L("اختر مجلد اللعبة (اللي فيه game_scarlett_master.exe)", "Pick the game's folder (the one with game_scarlett_master.exe)") })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                if (Liveries.SetGameDir(d.SelectedPath)) { game = d.SelectedPath; LoadGuide(); if (guide != null) Say(L("تمام، الدليل ظهر.", "Done, the guide is shown.")); }
                else Say(L("هذا مو مجلد اللعبة: ما فيه data\\ttdb\\vehicles.", "That is not the game's folder: it has no data\\ttdb\\vehicles."));
            }
        }

        // ---- The items --------------------------------------------------------------------------------------
        void AddLayer(Layer l)
        {
            layers.Add(l);
            syncing = true;
            layersBox.Items.Add(l.Name);
            syncing = false;
            Select(l);
        }

        void AddPicture()
        {
            string f = PickFile();
            if (f == null) return;
            try { AddLayer(new Layer { Img = Read(f, S), Name = Path.GetFileNameWithoutExtension(f) }); }
            catch { Say(L("ما قدرت أفتح الصورة.", "The picture could not be opened.")); }
        }

        void AddText()
        {
            string text = textBox.Text.Trim();
            if (text.Length == 0) { Say(L("اكتب النص في الخانة أول.", "Type the text in the box first.")); textBox.Focus(); return; }
            string family = fontBox.SelectedItem as string ?? "Segoe UI";
            using (var f = new Font(family, 160f, boldBox.Checked ? FontStyle.Bold : FontStyle.Regular, GraphicsUnit.Pixel))
            {
                SizeF size;
                using (var probe = new Bitmap(1, 1))
                using (var g = Graphics.FromImage(probe)) size = g.MeasureString(text, f);
                var b = new Bitmap(Math.Min(4096, (int)size.Width + 24), Math.Min(1024, (int)size.Height + 12), PixelFormat.Format32bppArgb);
                using (var g = Graphics.FromImage(b))
                using (var br = new SolidBrush(textColour))
                {
                    g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAlias;
                    g.DrawString(text, f, br, 12, 6);
                }
                AddLayer(new Layer { Img = b, Name = text, Width = Math.Min(1200, b.Width * 0.6f) });
            }
            textBox.Clear();
        }

        void Duplicate()
        {
            if (sel == null) return;
            AddLayer(new Layer { Img = new Bitmap(sel.Img), Name = sel.Name, X = Math.Min(S - 40, sel.X + 80), Y = Math.Min(S - 40, sel.Y + 80), Width = sel.Width, Angle = sel.Angle, Flip = sel.Flip });
        }

        void DeleteLayer()
        {
            if (sel == null) return;
            int i = layers.IndexOf(sel);
            layers.RemoveAt(i);
            sel.Img.Dispose();
            syncing = true;
            layersBox.Items.RemoveAt(i);
            syncing = false;
            Select(null);
        }

        void Select(Layer l)
        {
            sel = l;
            Sync();
            canvas.Invalidate();
        }

        // The controls follow the chosen item.
        void Sync()
        {
            syncing = true;
            layersBox.SelectedIndex = sel == null ? -1 : layers.IndexOf(sel);
            bool on = sel != null;
            sizeBar.Enabled = angleBar.Enabled = flipBox.Enabled = on;
            if (on)
            {
                sizeBar.Value = Math.Max(sizeBar.Minimum, Math.Min(sizeBar.Maximum, (int)sel.Width));
                angleBar.Value = Math.Max(-180, Math.Min(180, (int)sel.Angle));
                flipBox.Checked = sel.Flip;
            }
            syncing = false;
        }

        static bool Hit(Layer l, PointF p)
        {
            double a = -l.Angle * Math.PI / 180, dx = p.X - l.X, dy = p.Y - l.Y;
            double x = dx * Math.Cos(a) - dy * Math.Sin(a), y = dx * Math.Sin(a) + dy * Math.Cos(a);
            return Math.Abs(x) <= l.Width / 2 && Math.Abs(y) <= l.Height / 2;
        }

        PointF Sheet(Point p) { float k = S / (float)canvas.Width; return new PointF(p.X * k, p.Y * k); }

        void CanvasDown(object s, MouseEventArgs e)
        {
            canvas.Focus();
            var p = Sheet(e.Location);
            Layer hit = null;
            for (int i = layers.Count - 1; i >= 0 && hit == null; i--) if (Hit(layers[i], p)) hit = layers[i];
            Select(hit);
            if (hit != null) { dragging = true; grab = new PointF(p.X - hit.X, p.Y - hit.Y); }
        }

        void CanvasMove(object s, MouseEventArgs e)
        {
            if (!dragging || sel == null) return;
            var p = Sheet(e.Location);
            sel.X = Math.Max(0, Math.Min(S, p.X - grab.X));
            sel.Y = Math.Max(0, Math.Min(S, p.Y - grab.Y));
            canvas.Invalidate();
        }

        void CanvasWheel(object s, MouseEventArgs e)
        {
            if (sel == null) return;
            sel.Width = Math.Max(sizeBar.Minimum, Math.Min(sizeBar.Maximum, sel.Width * (float)Math.Pow(1.06, e.Delta / 120.0)));
            Sync();
            canvas.Invalidate();
        }

        // ---- Drawing ----------------------------------------------------------------------------------------
        static void DrawLayer(Graphics g, Layer l, float k)
        {
            var st = g.Save();
            g.TranslateTransform(l.X * k, l.Y * k);
            g.RotateTransform(l.Angle);
            if (l.Flip) g.ScaleTransform(-1, 1);
            float w = l.Width * k, h = l.Height * k;
            g.DrawImage(l.Img, new RectangleF(-w / 2, -h / 2, w, h), new RectangleF(0, 0, l.Img.Width, l.Img.Height), GraphicsUnit.Pixel);
            g.Restore(st);
        }

        void PaintCanvas(Graphics g)
        {
            int n = canvas.Width;
            float k = n / (float)S;
            g.InterpolationMode = InterpolationMode.Bilinear;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            if (baseImage == null) g.Clear(baseColour);
            else
            {
                if (baseShown == null || baseShown.Width != n)
                {
                    if (baseShown != null) baseShown.Dispose();
                    baseShown = new Bitmap(n, n, PixelFormat.Format32bppPArgb);
                    using (var bg = Graphics.FromImage(baseShown)) { bg.InterpolationMode = InterpolationMode.HighQualityBilinear; bg.DrawImage(baseImage, 0, 0, n, n); }
                }
                g.DrawImageUnscaled(baseShown, 0, 0);
            }
            foreach (var l in layers) DrawLayer(g, l, k);
            if (guide != null && guideBox.Checked)
                using (var ia = new ImageAttributes())
                {
                    ia.SetColorMatrix(new ColorMatrix { Matrix33 = baseImage == null && layers.Count == 0 ? 0.55f : 0.32f });
                    g.DrawImage(guide, new Rectangle(0, 0, n, n), 0, 0, guide.Width, guide.Height, GraphicsUnit.Pixel, ia);
                }
            if (gridBox.Checked)
                using (var dark = new Pen(Color.FromArgb(150, 0, 0, 0), 1f))
                using (var light = new Pen(Color.FromArgb(170, 255, 255, 255), 1f) { DashStyle = DashStyle.Dot })
                using (var f = new Font("Segoe UI", Math.Max(7f, n / 80f), FontStyle.Bold, GraphicsUnit.Pixel))
                using (var shade = new SolidBrush(Color.FromArgb(150, 0, 0, 0)))
                {
                    float c = n / 16f;
                    for (int i = 1; i < 16; i++) { g.DrawLine(dark, i * c, 0, i * c, n); g.DrawLine(light, i * c, 0, i * c, n); g.DrawLine(dark, 0, i * c, n, i * c); g.DrawLine(light, 0, i * c, n, i * c); }
                    for (int y = 0; y < 16; y++)
                        for (int x = 0; x < 16; x++)
                        {
                            string name = (char)('A' + x) + (y + 1).ToString();
                            g.DrawString(name, f, shade, x * c + 3, y * c + 3);
                            g.DrawString(name, f, Brushes.White, x * c + 2, y * c + 2);
                        }
                }
            if (sel != null)
            {
                var st = g.Save();
                g.TranslateTransform(sel.X * k, sel.Y * k);
                g.RotateTransform(sel.Angle);
                float w = sel.Width * k, h = sel.Height * k;
                using (var pen = new Pen(Theme.Accent, 2f) { DashStyle = DashStyle.Dash }) g.DrawRectangle(pen, -w / 2, -h / 2, w, h);
                g.Restore(st);
            }
        }

        // The sheet as it will be saved.
        Bitmap Compose()
        {
            var b = new Bitmap(S, S, PixelFormat.Format32bppArgb);
            using (var g = Graphics.FromImage(b))
            {
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.PixelOffsetMode = PixelOffsetMode.Half;
                g.Clear(baseColour);
                if (baseImage != null) g.DrawImage(baseImage, new Rectangle(0, 0, S, S), 0, 0, baseImage.Width, baseImage.Height, GraphicsUnit.Pixel);
                foreach (var l in layers) DrawLayer(g, l, 1f);
            }
            return b;
        }

        void Export()
        {
            using (var d = new SaveFileDialog { Filter = "PNG|*.png", FileName = car.Shown + " livery.png" })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                try
                {
                    using (var b = Compose()) b.Save(d.FileName, ImageFormat.Png);
                    Say(L("انحفظت الصورة. عدّلها في أي برنامج رسم ورجّعها من «صورة كاملة».", "Picture written. Change it in any paint program and bring it back with \"Whole picture\"."));
                }
                catch (Exception ex) { Say(ex.Message); }
            }
        }

        void SaveAll()
        {
            Cursor = Cursors.WaitCursor;
            string err;
            try { using (var b = Compose()) err = Liveries.Save(car, b); }
            finally { Cursor = Cursors.Default; }
            if (err != null) { Say(err); return; }
            Changed = true;
            DialogResult = DialogResult.OK;
            Close();
        }
    }

    // The window that picks the car for a new livery.
    class LiveryPicker : Form
    {
        readonly TextBox search;
        readonly ListBox list;
        List<LiveryCar> shown = new List<LiveryCar>();

        public LiveryCar Car { get; private set; }

        public LiveryPicker(bool ar)
        {
            Text = ar ? "اختر السيارة" : "Pick the car";
            Font = Theme.UiFont(10f, false);
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = MinimizeBox = false;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.CenterParent;
            BackColor = Theme.Bg;
            ForeColor = Theme.Text;
            ClientSize = new Size(360, 470);
            if (ar) { RightToLeft = RightToLeft.Yes; RightToLeftLayout = true; }
            Controls.Add(new Label { Text = ar ? "اكتب اسم موديل السيارة بالإنجليزي للبحث:" : "Type the car's model name to search:", Location = new Point(16, 12), Size = new Size(328, 22), ForeColor = Theme.Muted });
            search = new TextBox { Location = new Point(16, 36), Size = new Size(328, 28), BackColor = Theme.Field, ForeColor = Color.White, BorderStyle = BorderStyle.FixedSingle, RightToLeft = RightToLeft.No };
            search.TextChanged += (s, e) => Fill();
            search.KeyDown += (s, e) => { if (e.KeyCode == Keys.Down && list.Items.Count > 0) { list.Focus(); list.SelectedIndex = Math.Max(0, list.SelectedIndex); } };
            Controls.Add(search);
            list = new ListBox { Location = new Point(16, 72), Size = new Size(328, 338), BackColor = Theme.Field, ForeColor = Theme.Text, BorderStyle = BorderStyle.FixedSingle, IntegralHeight = false, RightToLeft = RightToLeft.No };
            list.DoubleClick += (s, e) => Take();
            Controls.Add(list);
            var ok = new Button { Text = ar ? "التالي" : "Next", Location = new Point(16, 422), Size = new Size(160, 34), FlatStyle = FlatStyle.Flat, BackColor = Theme.Accent, ForeColor = Theme.OnAccent, Cursor = Cursors.Hand, Font = Theme.UiFont(10.5f, true) };
            ok.FlatAppearance.BorderColor = Theme.Accent;
            ok.Click += (s, e) => Take();
            Controls.Add(ok);
            Controls.Add(new Label { Text = string.Format(ar ? "{0} سيارة" : "{0} cars", Liveries.Cars.Count), Location = new Point(186, 428), Size = new Size(158, 22), ForeColor = Theme.Muted });
            AcceptButton = ok;
            Fill();
        }

        void Fill()
        {
            string q = search.Text.Trim().Replace(" ", "");
            shown = Liveries.Cars.Where(c => q.Length == 0 || c.Name.Replace("_", "").IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0).ToList();
            list.BeginUpdate();
            list.Items.Clear();
            foreach (var c in shown) list.Items.Add(c.Shown + (Liveries.Has(c) ? "   ✓" : ""));
            list.EndUpdate();
            if (shown.Count > 0) list.SelectedIndex = 0;
        }

        void Take()
        {
            if (list.SelectedIndex < 0 || list.SelectedIndex >= shown.Count) return;
            Car = shown[list.SelectedIndex];
            DialogResult = DialogResult.OK;
            Close();
        }
    }
}
