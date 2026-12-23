// ManualVI.exe: the window that makes or changes a car's own livery. The car stands in 3D wearing the
// livery as it is being made: the user turns it, and puts pictures and texts on it with the mouse. Beside it
// is the sheet (2048 x 2048, the car's body unfolded), with the game's own livery as a faint guide. The user
// picks a base (a colour, the game's livery, a whole picture of their own), lays items over it, and saves.
// Also the small window that picks the car. Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Threading;
using System.Windows.Forms;

namespace ManualVI
{
    class LiveryEditor : Form
    {
        // An item of the design: a picture, a text or a ready shape. Flat: laid on the sheet, by its middle and
        // width in the sheet's pixels. On the car: pressed on the body like a sticker (On), wherever that falls
        // on the sheet. A text or a shape keeps what it was made from, so it can be changed afterwards.
        class Layer
        {
            public const int Picture = 0, Words = 1, Shape = 2;
            public int Kind;
            public Bitmap Img;
            public string Name = "";
            public string Text = "", Font = Theme.OwnName;
            public bool Bold = true, Outline;
            public Color Colour = Color.White;
            public int ShapeId;
            public float X = Liveries.S / 2f, Y = Liveries.S / 2f, Width = 520, Angle;
            public bool Flip;
            public Decal On;
            // The car's axis its lower edge runs along, before its own turn.
            public float[] Axis;
            public float Height { get { return Width * Img.Height / Img.Width; } }

            // A copy that can be changed without the first changing (the picture itself is shared: it is never drawn on).
            public Layer Clone()
            {
                var l = (Layer)MemberwiseClone();
                if (Axis != null) l.Axis = (float[])Axis.Clone();
                if (On != null)
                    l.On = new Decal { At = (float[])On.At.Clone(), N = (float[])On.N.Clone(), Right = (float[])On.Right.Clone(), Metres = On.Metres, Flip = On.Flip, Mip = On.Mip, MipW = On.MipW, MipH = On.MipH };
                return l;
            }
        }

        // The design at one moment, for stepping back to.
        class State
        {
            public Color BaseColour;
            public Bitmap BaseImage;
            public string BaseKind;
            public bool Paint;
            public List<Layer> Layers;
            public int Chosen;
        }

        // A square picture whose pixels can be drawn on by Windows and reached as numbers alike.
        class Surface : IDisposable
        {
            public readonly int N;
            public readonly int[] Px, Stamp;
            public readonly Bitmap Bmp;
            System.Runtime.InteropServices.GCHandle pin;
            public Surface(int n)
            {
                N = n;
                Px = new int[n * n];
                Stamp = new int[n * n];
                pin = System.Runtime.InteropServices.GCHandle.Alloc(Px, System.Runtime.InteropServices.GCHandleType.Pinned);
                Bmp = new Bitmap(n, n, n * 4, PixelFormat.Format32bppPArgb, pin.AddrOfPinnedObject());
            }
            public IntPtr Pixels { get { return pin.AddrOfPinnedObject(); } }
            public void Dispose() { Bmp.Dispose(); if (pin.IsAllocated) pin.Free(); }
        }

        class Canvas : Panel
        {
            public Canvas() { DoubleBuffered = true; ResizeRedraw = true; SetStyle(ControlStyles.Selectable, true); TabStop = true; }
        }

        // S: the sheet's side. P: the side of the copy the 3D car wears while editing.
        const int S = Liveries.S, P = 1024;
        const int SideW = 348, In = 12, BaseW = 1300, BaseH = 738;
        static readonly Color Back = Theme.Bg, Field = Theme.Field;

        // The ready colours.
        internal static readonly Color[] Palette = {
            Color.FromArgb(255, 255, 255), Color.FromArgb(201, 204, 209), Color.FromArgb(138, 143, 152), Color.FromArgb(58, 61, 69), Color.FromArgb(12, 12, 14),
            Color.FromArgb(225, 29, 42), Color.FromArgb(142, 20, 32), Color.FromArgb(255, 122, 26), Color.FromArgb(255, 198, 26), Color.FromArgb(255, 240, 106),
            Color.FromArgb(123, 211, 33), Color.FromArgb(30, 158, 74), Color.FromArgb(14, 90, 58), Color.FromArgb(24, 198, 192), Color.FromArgb(63, 169, 245),
            Color.FromArgb(30, 80, 216), Color.FromArgb(20, 36, 110), Color.FromArgb(123, 63, 228), Color.FromArgb(232, 79, 182), Color.FromArgb(122, 74, 33) };

        readonly bool ar;
        readonly LiveryCar car;
        readonly float z, dpi;
        string game;
        Color baseColour = Color.FromArgb(226, 228, 232);
        Bitmap baseImage;                           // null: the plain colour
        string baseKind = "colour";                 // colour, game (the game's own livery), file (a picture of the user's), grid
        // The car keeps its paint from the game: the sheet is saved clear where nothing is drawn, and the
        // background's colour is only what the car is shown in here.
        bool gamePaint = true;
        UiCheck paintBox;
        UiButton baseButton;
        readonly Bitmap[] baseScaled = new Bitmap[2];   // ... at the sheet view's size, and at the car's
        Bitmap baseScaledOf;
        Bitmap guide;                               // the game's own livery
        Bitmap planShown;                           // the car's plan at the size of the sheet's view
        CarMesh planOf;
        readonly List<Layer> layers = new List<Layer>();
        Layer sel;
        bool dragging, syncing, listShown = true;
        PointF grab;
        float[] grabOnCar = new float[3];
        Color textColour = Color.White;
        string fontName = Theme.HasOwn ? Theme.OwnName : "Segoe UI";

        // Stepping back and forth.
        readonly List<State> undo = new List<State>(), redo = new List<State>();
        string markKey;
        int markTime;
        bool dragMark;

        // The car in 3D.
        CarMesh mesh;
        CarScene scene;
        CarPane pane;
        Surface shown;                              // the sheet as both views show it
        bool stale = true, wornStale, loading, mainIs3D = true, dragOnCar, turning, panning, offCar, movedFar;
        double lastX, lastY, downX, downY;
        string noModelText = "";
        readonly System.Windows.Forms.Timer tick = new System.Windows.Forms.Timer { Interval = 15 };

        readonly Canvas canvas;
        readonly Panel noModel, strip, strip2;
        readonly UiPanel side;
        readonly UiButton tab3D, tabSheet, gameButton, undoButton, redoButton, colourButton, fontButton, exportButton, planButton, fileButton;
        readonly UiButton[] views = new UiButton[7];
        // Under the 3D view when it is the large one: the ways to look at the car, and a line of help.
        Panel foot;
        Label footHint;
        readonly UiCheck guideBox, gridBox, flipBox, boldBox, outlineBox, advBox;
        readonly TextBox textBox;
        readonly ListBox layersBox;
        readonly UiSlider sizeBar, angleBar;
        readonly Label status;
        readonly List<Control> itemOnly = new List<Control>(), textOnly = new List<Control>();
        readonly List<Tuple<string, string, int>> heads = new List<Tuple<string, string, int>>();
        readonly Dictionary<string, Font> fonts = new Dictionary<string, Font>();

        // Whether a livery was saved.
        public bool Changed { get; private set; }
        // Whether the car's body is on show (for tests).
        public bool Has3D { get { return scene != null; } }
        public bool Busy { get { return loading; } }

        string L(string ar_, string en) { return ar ? ar_ : en; }
        int Z(float v) { return (int)Math.Round(v * z); }

        // A font by its size in pixels of the unscaled design.
        Font F(float px, bool bold)
        {
            string key = px + (bold ? "b" : "");
            Font f;
            if (!fonts.TryGetValue(key, out f)) fonts[key] = f = Theme.Make(px * z, bold ? 1 : 0);
            return f;
        }

        [System.Runtime.InteropServices.DllImport("user32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
        static extern IntPtr SendMessage(IntPtr h, int msg, IntPtr w, string l);

        public LiveryEditor(bool arabic, LiveryCar car, string game)
        {
            ar = arabic;
            this.car = car;
            this.game = game;
            using (var g = CreateGraphics()) dpi = g.DpiX / 96f;
            var area = Screen.FromPoint(Cursor.Position).WorkingArea;
            z = Math.Max(0.72f, Math.Min(dpi, Math.Min((area.Width - 30) / (float)BaseW, (area.Height - 60) / (float)BaseH)));

            Text = string.Format(L("تلبيسة {0}", "{0} livery"), car.Shown);
            Font = F(12.5f, false);
            AutoScaleMode = AutoScaleMode.None;
            FormBorderStyle = FormBorderStyle.Sizable;
            MinimizeBox = false;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.CenterParent;
            BackColor = Back;
            ForeColor = Theme.Text;
            // (Wider than the least where the screen has the room: the car gets it.)
            ClientSize = new Size(Math.Max(Z(BaseW), Math.Min(Z(1560), area.Width - 80)), Math.Max(Z(BaseH), Math.Min(Z(820), area.Height - 90)));
            MinimumSize = new Size(Z(1160) + (Width - ClientSize.Width), Z(BaseH) + (Height - ClientSize.Height));
            ShowIcon = false;
            KeyPreview = true;
            Ui.DarkTitle(this);

            // ---- The views and the strips over them ----------------------------------------------------------
            canvas = new Canvas { BackColor = Color.Black, Cursor = Cursors.SizeAll };
            canvas.Paint += (s, e) => PaintCanvas(e.Graphics);
            canvas.MouseDown += CanvasDown;
            canvas.MouseMove += CanvasMove;
            canvas.MouseUp += (s, e) => { dragging = false; };
            canvas.MouseWheel += CanvasWheel;
            canvas.MouseEnter += (s, e) => { if (ActiveControl != textBox) canvas.Focus(); };
            Controls.Add(canvas);

            noModel = new Panel { BackColor = Theme.Panel };
            noModel.Paint += (s, e) =>
            {
                var r = new Rectangle(Z(16), Z(12), noModel.Width - Z(32), noModel.Height - Z(24) - (gameButton.Visible ? Z(44) : 0));
                TextRenderer.DrawText(e.Graphics, noModelText, F(13f, false), r, Theme.Muted, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.WordBreak | (ar ? TextFormatFlags.RightToLeft : 0));
            };
            noModel.Resize += (s, e) => { gameButton.SetBounds((noModel.Width - Z(190)) / 2, noModel.Height - Z(50), Z(190), Z(32)); noModel.Invalidate(); };
            gameButton = new UiButton { Text = L("مجلد اللعبة...", "Game folder..."), BackColor = Theme.Panel, Font = F(12.5f, false), Visible = false, Mirrored = ar };
            gameButton.Click += (s, e) => PickGame();
            noModel.Controls.Add(gameButton);
            Controls.Add(noModel);

            // The strip everyone uses: stepping back and forth, the ways to look at the car.
            strip = new Panel { BackColor = Back };
            Controls.Add(strip);
            undoButton = Chip(strip, L("↶  رجوع", "↶  Undo"));
            undoButton.Click += (s, e) => Undo();
            redoButton = Chip(strip, L("تقديم  ↷", "Redo  ↷"));
            redoButton.Click += (s, e) => Redo();
            foot = new Panel { BackColor = Back, Visible = false };
            Controls.Add(foot);
            footHint = new Label { BackColor = Back, ForeColor = Color.FromArgb(150, 146, 172), Font = F(11.5f, false), TextAlign = ContentAlignment.MiddleCenter, RightToLeft = ar ? RightToLeft.Yes : RightToLeft.No,
                Text = L("اسحب العنصر لتحريكه · العجلة فوقه تكبّره · الزر اليسار يلف · الزر اليمين يحرّك · العجلة تقرّب · ضغطتين على مكان تنقل العنصر له",
                         "Drag an item to move it · the wheel over it sizes it · left button turns · right button moves · the wheel zooms · a double click brings the chosen item there") };
            foot.Controls.Add(footHint);
            string[] names = { L("زاوية", "Angle"), L("يسار", "Left"), L("يمين", "Right"), L("قدام", "Front"), L("ورا", "Rear"), L("فوق", "Top"), L("وسّط", "Centre") };
            double[][] aims = { new[] { ar ? 322.0 : 38.0, 16 }, new[] { 270.0, 9 }, new[] { 90.0, 9 }, new[] { 0.0, 9 }, new[] { 180.0, 9 }, new[] { 180.0, 80 }, null };
            for (int i = 0; i < views.Length; i++)
            {
                double[] aim = aims[i];
                views[i] = Chip(strip, names[i]);
                views[i].Click += (s, e) =>
                {
                    if (scene == null) return;
                    if (aim != null) { scene.Yaw = aim[0]; scene.Pitch = aim[1]; }
                    scene.Zoom = 1; scene.PanX = scene.PanY = 0; scene.Aim();
                };
            }
            advBox = new UiCheck { Text = L("خيارات متقدمة", "Advanced"), BackColor = Back, Font = F(12.5f, false), Mirrored = ar };
            advBox.CheckedChanged += (s, e) => { if (!advBox.Checked) mainIs3D = scene != null; Place(); };
            strip.Controls.Add(advBox);

            // The second strip, for those who draw a livery as a flat picture: shown with "Advanced".
            strip2 = new Panel { BackColor = Back, Visible = false };
            Controls.Add(strip2);
            tab3D = Chip(strip2, L("المجسم 3D", "3D car"));
            tab3D.Click += (s, e) => SetMain(true);
            tabSheet = Chip(strip2, L("اللوحة المفرودة", "Flat sheet"));
            tabSheet.Click += (s, e) => SetMain(false);
            // The test grid's cells over the sheet and the car: a part of the car is found by the cells on it.
            gridBox = new UiCheck { Text = L("خانات الشبكة", "Grid cells"), BackColor = Back, Font = F(12.5f, false), Mirrored = ar };
            gridBox.CheckedChanged += (s, e) => Touch();
            strip2.Controls.Add(gridBox);
            guideBox = new UiCheck { Text = L("دليل الأجزاء", "Parts guide"), BackColor = Back, Font = F(12.5f, false), Mirrored = ar, Checked = true };
            guideBox.CheckedChanged += (s, e) => canvas.Invalidate();
            strip2.Controls.Add(guideBox);
            Chip(strip2, L("شبكة تجربة", "Test grid")).Click += (s, e) =>
            {
                Mark(null);
                SetBase(Liveries.Grid(), "grid");
                Say(L("شبكة التجربة على السيارة: كل خانة باسمها. فعّل «خانات الشبكة» عشان تبقى الأسماء وأنت تصمم.",
                      "The test grid is on the car: each cell by its name. Tick \"Grid cells\" to keep the names while you design."));
            };
            fileButton = Chip(strip2, L("صورة كاملة...", "Whole picture..."));
            fileButton.Click += (s, e) => UseFile();
            exportButton = Chip(strip2, L("صدّر png...", "Export a png..."));
            exportButton.Click += (s, e) => Export(false);
            // The same with the car's plan drawn over it, for drawing in a paint program.
            planButton = Chip(strip2, L("صدّر مع المخطط...", "Export with plan..."));
            planButton.Click += (s, e) => Export(true);

            // ---- The side: the steps, top to bottom ----------------------------------------------------------
            side = new UiPanel { BackColor = Back, Radius = Z(12) };
            side.Over = PaintSide;
            Controls.Add(side);

            Add(new Label { Text = car.Shown, Bounds = SR(-In, 0, SideW, 32), Font = F(21f, true), ForeColor = Color.White, BackColor = Back });

            int y = 40;
            Card(y, 84); Head("1", L("الخلفية", "The background"), y + 10);
            // (On the heading's row, at its far end.)
            paintBox = Check(L("اللون من صبغ اللعبة", "Paint from the game"), 150, y + 9, 174, 24);
            paintBox.CheckedChanged += (s, e) =>
            {
                if (syncing) return;
                Mark(null);
                SetPaint(paintBox.Checked);
                Touch();
                Say(gamePaint
                    ? L("السيارة تبقى بصبغها من اللعبة، وتصميمك يركب فوقه مثل الستكرات. اللون اللي هنا للمعاينة بس.",
                        "The car keeps its paint from the game, and your design sits on it like stickers. The colour here is only a preview.")
                    : L("الخلفية تغطي السيارة كلها بلونها.", "The background covers the whole car with its colour."));
            };
            baseButton = Btn(L("لون الخلفية...", "Background colour..."), 0, y + 42, 124, 32, false);
            baseButton.Click += (s, e) => PickBase(baseButton);
            Btn(L("تلبيسة اللعبة", "Game's livery"), 130, y + 42, 104, 32, false).Click += (s, e) => UseGame();
            Btn(L("ابدأ من جديد", "Start over"), 240, y + 42, 84, 32, false).Click += (s, e) => StartOver();

            y = 132;
            Card(y, 86); Head("2", L("أضف على السيارة", "Add to the car"), y + 10);
            var add1 = Btn(L("＋ صورة", "+ Picture"), 0, y + 42, 104, 34, false);
            add1.Font = F(13f, true);
            add1.Click += (s, e) => AddPicture();
            var add2 = Btn(L("＋ نص", "+ Text"), 110, y + 42, 104, 34, false);
            add2.Font = F(13f, true);
            add2.Click += (s, e) => AddText();
            var add3 = Btn(L("＋ شكل", "+ Shape"), 220, y + 42, 104, 34, false);
            add3.Font = F(13f, true);
            add3.Click += (s, e) => AddShape(add3);

            y = 226;
            Card(y, 356); Head("3", L("عدّل العنصر المحدد", "Change the chosen item"), y + 10);
            FieldBox(0, y + 40, 324, 102);
            layersBox = new ListBox { Bounds = SR(4, y + 44, 316, 94), BackColor = Field, ForeColor = Theme.Text, BorderStyle = BorderStyle.None, IntegralHeight = false,
                DrawMode = DrawMode.OwnerDrawFixed, ItemHeight = Z(23), Font = F(12.5f, false), RightToLeft = ar ? RightToLeft.Yes : RightToLeft.No };
            layersBox.DrawItem += DrawLayerRow;
            layersBox.SelectedIndexChanged += (s, e) => { if (!syncing) Select(layersBox.SelectedIndex >= 0 ? layers[layersBox.SelectedIndex] : null); };
            Add(layersBox);
            Ui.DarkScroll(layersBox);
            y += 24;

            // A text's own words and look: changed here, at any time.
            FieldBox(0, y + 126, 324, 30);
            textBox = new TextBox { Bounds = SR(8, y + 132, 308, 20), BackColor = Field, ForeColor = Color.White, BorderStyle = BorderStyle.None, Font = F(13.5f, false), RightToLeft = ar ? RightToLeft.Yes : RightToLeft.No };
            textBox.HandleCreated += (s, e) => SendMessage(textBox.Handle, 0x1501, (IntPtr)1, L("اكتب نصك هنا", "Type your text here"));
            textBox.TextChanged += (s, e) => TextTyped();
            textBox.KeyDown += (s, e) => { if (e.KeyCode == Keys.Enter) { e.SuppressKeyPress = true; if (sel == null || sel.Kind != Layer.Words) AddText(); else ActiveControl = null; } };
            Add(textBox);
            colourButton = Btn("", 0, y + 162, 36, 30, false);
            colourButton.Swatch = textColour;
            colourButton.Click += (s, e) => PickItemColour();
            fontButton = Btn(fontName, 42, y + 162, 142, 30, false);
            fontButton.Click += (s, e) => PickFont();
            boldBox = Check(L("عريض", "Bold"), 192, y + 165, 62, 24);
            boldBox.Checked = true;
            boldBox.CheckedChanged += (s, e) => { if (!syncing && sel != null && sel.Kind == Layer.Words) { Mark(null); sel.Bold = boldBox.Checked; Remake(sel); Touch(); } };
            outlineBox = Check(L("حدود", "Outline"), 258, y + 165, 66, 24);
            outlineBox.CheckedChanged += (s, e) => { if (!syncing && sel != null && sel.Kind == Layer.Words) { Mark(null); sel.Outline = outlineBox.Checked; Remake(sel); Touch(); } };
            textOnly.Add(fontButton); textOnly.Add(boldBox); textOnly.Add(outlineBox);

            var sizeLabel = new Label { Text = L("الحجم", "Size"), Bounds = SR(0, y + 200, 58, 22), ForeColor = Theme.Muted, BackColor = Theme.Panel, Font = F(12f, false) };
            Add(sizeLabel);
            sizeBar = Bar(62, y + 198, 262, 24, 4096, 520);
            sizeBar.ValueChanged += (s, e) => { if (!syncing && sel != null) { Mark("size"); if (sel.On != null) sel.On.Metres = sizeBar.Value / 1000f; else sel.Width = sizeBar.Value; Touch(); } };
            var turnLabel = new Label { Text = L("الدوران", "Turn"), Bounds = SR(0, y + 228, 58, 22), ForeColor = Theme.Muted, BackColor = Theme.Panel, Font = F(12f, false) };
            Add(turnLabel);
            angleBar = Bar(62, y + 226, 262, -180, 180, 0);
            angleBar.Centred = true;
            angleBar.ValueChanged += (s, e) => { if (!syncing && sel != null) { Mark("turn"); sel.Angle = angleBar.Value; Aim(sel); Touch(); } };

            flipBox = Check(L("اعكسه", "Mirror"), 0, y + 261, 68, 24);
            flipBox.CheckedChanged += (s, e) => { if (!syncing && sel != null) { Mark(null); sel.Flip = flipBox.Checked; if (sel.On != null) sel.On.Flip = sel.Flip; Touch(); } };
            var b1 = Btn(L("عدّل ميلانه", "Straighten"), 70, y + 258, 76, 30, false);
            b1.Click += (s, e) => Straighten();
            var b2 = Btn(L("ربع لفة", "Quarter"), 150, y + 258, 56, 30, false);
            b2.Click += (s, e) => { if (sel != null) { Mark(null); sel.Angle = ((int)sel.Angle + 270) % 360 - 180; Aim(sel); Sync(); Touch(); } };
            var b3 = Btn(L("▲ فوق", "▲ Up"), 210, y + 258, 50, 30, false);
            b3.Click += (s, e) => Reorder(1);
            var b4 = Btn(L("▼ تحت", "▼ Down"), 264, y + 258, 60, 30, false);
            b4.Click += (s, e) => Reorder(-1);
            var b5 = Btn(L("كرّره", "Copy"), 0, y + 292, 70, 30, false);
            b5.Click += (s, e) => Duplicate();
            var b6 = Btn(L("انسخه للجهة الثانية", "Copy to the other side"), 74, y + 292, 168, 30, false);
            b6.Click += (s, e) => MirrorCopy();
            var b7 = Btn(L("احذفه", "Delete"), 246, y + 292, 78, 30, false);
            b7.Click += (s, e) => DeleteLayer();
            itemOnly.AddRange(new Control[] { sizeLabel, sizeBar, turnLabel, angleBar, flipBox, b1, b2, b3, b4, b5, b6, b7 });

            y = 590;
            Card(y, 120); Head("4", L("احفظ", "Save"), y + 10);
            var save = Btn(L("حفظ التلبيسة", "Save the livery"), 0, y + 42, 324, 38, true);
            save.Font = F(14.5f, true);
            save.Click += (s, e) => SaveAll();
            status = new Label { Bounds = SR(0, y + 84, 324, 34), ForeColor = Theme.Accent2, Font = F(11.5f, false), BackColor = Theme.Panel };
            Add(status);
            foreach (Control c in side.Controls) if (c is Label) c.RightToLeft = ar ? RightToLeft.Yes : RightToLeft.No;

            LoadGuide();
            if (car.Model != null && File.Exists(Liveries.PngOf(car)) && !File.Exists(Liveries.OwnMarkOf(car)))
            {
                // A Czft car's livery saved on the game's sheet, before its own sheet came: carried over as the background.
                try
                {
                    string why;
                    CarMesh old = CarMesh.Load(car, game, out why);
                    if (old != null && old.Laid)
                        using (var was = Read(Liveries.PngOf(car), S)) SetBase(CarPlan.ToGame(old, was, S, false, true), "file");
                }
                catch { }
            }
            else if (!LoadDesign() && File.Exists(Liveries.PngOf(car)))
            {
                // A livery saved before designs were kept: its picture is the background.
                try { SetBase(Read(Liveries.PngOf(car), S), "file"); } catch { }
            }
            Say(L("في القراج: تجميل ← إبداعات ويلي ← «My Livery» (تلبيستي). التغيير يبان بعد تشغيل اللعبة من جديد.",
                  "In the garage: Cosmetics > Willie's Creations > \"My Livery\". A change shows after the game is started again."));
            SetPaint(gamePaint);
            Sync();
            noModelText = L("جاري تحميل مجسم السيارة...", "Loading the car's body...");
            Resize += (s, e) => Place();
            Place();
            tick.Tick += (s, e) => { if (wornStale && scene != null) { wornStale = false; Wear(); } };
            tick.Start();
            Shown += (s, e) => LoadModel();
            FormClosed += (s, e) =>
            {
                tick.Stop(); tick.Dispose();
                if (shown != null) { shown.Dispose(); shown = null; }
                if (planShown != null) { planShown.Dispose(); planShown = null; }
            };
        }

        // ---- Building the side ------------------------------------------------------------------------------
        // A rectangle on the side panel, from the design's measures: x counts from the cards' inner edge, and
        // in a right-to-left window from the right.
        Rectangle SR(int x, int y, int w, int h)
        {
            int left = In + x;
            if (ar) left = SideW - left - w;
            return new Rectangle(Z(left), Z(y), Z(w), Z(h));
        }

        void Add(Control c) { side.Controls.Add(c); }
        void Card(int y, int h) { side.Cards.Add(new RectangleF(0, Z(y), Z(SideW), Z(h))); }
        void FieldBox(int x, int y, int w, int h) { side.Fields.Add(SR(x, y, w, h)); }
        void Head(string number, string text, int y) { heads.Add(Tuple.Create(number, text, y)); }

        void PaintSide(Graphics g)
        {
            foreach (var h in heads)
            {
                var dot = SR(0, h.Item3, 22, 22);
                using (var b = new SolidBrush(Theme.Accent)) g.FillEllipse(b, dot);
                TextRenderer.DrawText(g, h.Item1, F(12.5f, true), dot, Theme.OnAccent, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
                TextRenderer.DrawText(g, h.Item2, F(14f, true), SR(30, h.Item3 - 1, 294, 24), Color.White,
                    (ar ? TextFormatFlags.Right | TextFormatFlags.RightToLeft : TextFormatFlags.Left) | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
            }
            if (layers.Count == 0)
                TextRenderer.DrawText(g, L("ما أضفت شي للحين.\nاضغط «＋ صورة» أو «＋ نص» أو «＋ شكل» فوق، وبيطلع على السيارة.", "Nothing added yet.\nPress \"+ Picture\", \"+ Text\" or \"+ Shape\" above: it appears on the car."),
                    F(12.5f, false), SR(10, 226 + 46, 304, 90), Theme.Muted, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.WordBreak | (ar ? TextFormatFlags.RightToLeft : 0));
        }

        UiButton Btn(string text, int x, int y, int w, int h, bool accent)
        {
            var b = new UiButton { Text = text, Bounds = SR(x, y, w, h), Accent = accent, BackColor = Theme.Panel, Font = F(12f, false), Radius = Z(8), Mirrored = ar };
            Add(b);
            return b;
        }

        UiCheck Check(string text, int x, int y, int w, int h)
        {
            var c = new UiCheck { Text = text, Bounds = SR(x, y, w, h), BackColor = Theme.Panel, Font = F(12f, false), Mirrored = ar };
            Add(c);
            return c;
        }

        UiSlider Bar(int x, int y, int w, int min, int max, int value)
        {
            var t = new UiSlider { Bounds = SR(x, y, w, 26), Minimum = min, Maximum = max, Value = value, BackColor = Theme.Panel, Mirrored = ar };
            Add(t);
            return t;
        }

        UiButton Chip(Panel on, string text)
        {
            var b = new UiButton { Text = text, BackColor = Back, Font = F(12.5f, false), Radius = Z(15), Mirrored = ar };
            on.Controls.Add(b);
            return b;
        }

        void DrawLayerRow(object s, DrawItemEventArgs e)
        {
            if (e.Index < 0 || e.Index >= layers.Count) return;
            bool on = (e.State & DrawItemState.Selected) != 0;
            using (var b = new SolidBrush(on ? Theme.AccentDim : Field)) e.Graphics.FillRectangle(b, e.Bounds);
            var l = layers[e.Index];
            int t = e.Bounds.Height - Z(6);
            var pic = new Rectangle(ar ? e.Bounds.Right - t - Z(4) : e.Bounds.X + Z(4), e.Bounds.Y + Z(3), t, t);
            using (var b = new SolidBrush(Color.FromArgb(70, 74, 86))) e.Graphics.FillRectangle(b, pic);
            float k = Math.Min(t / (float)l.Img.Width, t / (float)l.Img.Height);
            e.Graphics.InterpolationMode = InterpolationMode.Bilinear;
            e.Graphics.DrawImage(l.Img, pic.X + (t - l.Img.Width * k) / 2, pic.Y + (t - l.Img.Height * k) / 2, l.Img.Width * k, l.Img.Height * k);
            var r = ar ? new Rectangle(e.Bounds.X + Z(4), e.Bounds.Y, e.Bounds.Width - t - Z(14), e.Bounds.Height) : new Rectangle(pic.Right + Z(6), e.Bounds.Y, e.Bounds.Width - t - Z(14), e.Bounds.Height);
            TextRenderer.DrawText(e.Graphics, l.Name, layersBox.Font, r, on ? Color.White : Theme.Text,
                (ar ? TextFormatFlags.Right | TextFormatFlags.RightToLeft : TextFormatFlags.Left) | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.SingleLine);
        }

        // ---- Laying the window out --------------------------------------------------------------------------
        Control View3D { get { return pane != null ? (Control)pane : noModel; } }

        void SetMain(bool is3D)
        {
            mainIs3D = is3D && scene != null;
            Place();
        }

        // The side keeps its width; the main view takes the rest. With "Advanced" the other view sits small in
        // its corner and the second strip shows.
        void Place()
        {
            int pad = Z(14), sw = Z(SideW), sh = Z(40), w = ClientSize.Width, h = ClientSize.Height;
            if (w < 100 || h < 100) return;
            bool adv = advBox.Checked;
            side.SetBounds(ar ? pad : w - pad - sw, pad, sw, h - 2 * pad);
            int x0 = ar ? pad + sw + pad : pad, sw2 = w - sw - 3 * pad;
            strip.SetBounds(x0, pad, sw2, sh);
            strip2.Visible = adv;
            strip2.SetBounds(x0, pad + sh, sw2, sh);
            int top = pad + sh + (adv ? sh : 0) + Z(8);
            var main = new Rectangle(x0, top, sw2, h - pad - top);

            int cx = 0, ch = Z(30), cy = (sh - ch) / 2;
            Action<Control, int> put = (c, cw) => { c.SetBounds(ar ? sw2 - cx - Z(cw) : cx, cy, Z(cw), ch); cx += Z(cw) + Z(6); };
            put(undoButton, 86); put(redoButton, 86);
            cx += Z(14);
            // The ways to look at the car: under the 3D view while it is the large one, else in the strip.
            bool under = mainIs3D && scene != null;
            Panel home = under ? foot : strip;
            foreach (var v in views) { if (v.Parent != home) home.Controls.Add(v); v.Visible = scene != null; if (!under) put(v, 58); }
            foot.Visible = under;
            int fh = under ? Z(64) : 0;
            if (under)
            {
                foot.SetBounds(main.X, main.Bottom - fh, main.Width, fh);
                int fx = 0;
                foreach (var v in views) { if (v == views[6]) fx += Z(10); v.SetBounds(ar ? main.Width - fx - Z(58) : fx, Z(8), Z(58), Z(26)); fx += Z(62); }
                footHint.SetBounds(0, Z(38), main.Width, Z(24));
                main.Height -= fh;
            }
            advBox.SetBounds(ar ? 0 : sw2 - Z(ar ? 124 : 96), cy + Z(3), Z(ar ? 124 : 96), Z(24));
            cx = 0;
            put(tab3D, 96); put(tabSheet, ar ? 112 : 92);
            cx += Z(10);
            int cy2 = cy;
            cy = cy2 + Z(3); ch = Z(24);
            put(gridBox, ar ? 108 : 94); put(guideBox, ar ? 102 : 100);
            cy = cy2; ch = Z(30);
            cx += Z(4);
            foreach (Control c in strip2.Controls) if (c is UiButton && c != tab3D && c != tabSheet) put(c, c == planButton ? (ar ? 118 : 126) : c == exportButton ? (ar ? 88 : 100) : c == fileButton ? (ar ? 96 : 110) : ar ? 84 : 80);
            guideBox.Visible = guide != null || mesh != null;
            tab3D.Checked = mainIs3D; tabSheet.Checked = !mainIs3D;
            tab3D.Enabled = scene != null;

            Control v3 = View3D;
            if (mainIs3D)
            {
                v3.Bounds = main;
                canvas.Visible = adv;
                int n = Math.Max(Z(180), Math.Min(Z(250), (int)(main.Height * 0.34f)));
                canvas.SetBounds(ar ? main.Right - n - Z(10) : main.X + Z(10), main.Bottom - n - Z(10), n, n);
                canvas.BringToFront();
                // The car keeps clear of the small sheet: it is drawn in the rest of the pane, when that is wide enough.
                double room = !adv ? 0 : main.Width > Z(900) ? (n + Z(10)) * (main.Width > Z(1050) ? 1.0 : 0.6) / dpi : 0;
                double clear = adv ? (n + Z(10)) / dpi : 0;
                if (scene != null) { scene.Inset(ar ? 0 : room, ar ? room : 0, ar ? 0 : clear, ar ? clear : 0); scene.ShowHint(false); }
            }
            else
            {
                canvas.Visible = true;
                int n = Math.Max(200, Math.Min(main.Height, main.Width));
                canvas.SetBounds(ar ? main.X : main.Right - n, main.Y, n, n);
                int left = main.Width - n - Z(10);
                int pw = Math.Max(Z(230), left), ph = (int)(pw * 0.66f);
                if (scene == null) ph = Math.Max(ph, Z(170));
                v3.SetBounds(ar ? main.Right - pw : main.X, main.Bottom - ph, pw, ph);
                v3.BringToFront();
                if (scene != null) { scene.Inset(0, 0, 0, 0); scene.ShowHint(false); }
            }
            canvas.Invalidate();
        }

        void Say(string text) { status.Text = text; }

        // The sheet changed: both views show it anew.
        void Touch() { stale = true; wornStale = true; canvas.Invalidate(); }

        // ---- Stepping back and forth ------------------------------------------------------------------------
        State Keep()
        {
            return new State { BaseColour = baseColour, BaseImage = baseImage, BaseKind = baseKind, Paint = gamePaint, Layers = layers.Select(l => l.Clone()).ToList(), Chosen = sel == null ? -1 : layers.IndexOf(sel) };
        }

        // Called before the design is changed: the design as it is now can be stepped back to. A run of small
        // changes of one kind (a slider being dragged, a word being typed) is one step: they give the same key.
        void Mark(string key)
        {
            int now = Environment.TickCount;
            if (key != null) key += ":" + (sel == null ? -1 : layers.IndexOf(sel));
            if (key != null && key == markKey && undo.Count > 0 && unchecked(now - markTime) < 1200) { markTime = now; return; }
            markKey = key; markTime = now;
            undo.Add(Keep());
            if (undo.Count > 100) undo.RemoveAt(0);
            redo.Clear();
            undoButton.Enabled = true; redoButton.Enabled = false;
        }

        void Undo() { Step(undo, redo); }
        void Redo() { Step(redo, undo); }

        void Step(List<State> from, List<State> to)
        {
            if (from.Count == 0) return;
            to.Add(Keep());
            var st = from[from.Count - 1];
            from.RemoveAt(from.Count - 1);
            markKey = null;
            baseColour = st.BaseColour; baseImage = st.BaseImage; baseKind = st.BaseKind;
            SetPaint(st.Paint);
            layers.Clear();
            foreach (var l in st.Layers) layers.Add(l.Clone());
            sel = st.Chosen >= 0 && st.Chosen < layers.Count ? layers[st.Chosen] : null;
            Relist();
            Touch();
        }

        // The list of items written anew from the design.
        void Relist()
        {
            syncing = true;
            layersBox.Items.Clear();
            foreach (var l in layers) layersBox.Items.Add(l.Name);
            syncing = false;
            Sync();
        }

        // ---- The car ----------------------------------------------------------------------------------------
        void LoadModel()
        {
            if (loading || scene != null) return;
            if (game == null && car.Model == null) { NoModel(L("المعاينة 3D تحتاج ملفات اللعبة. اضغط «مجلد اللعبة» واختر المجلد اللي فيه game_scarlett_master.exe.", "The 3D view needs the game's files. Press \"Game folder\" and pick the folder with game_scarlett_master.exe."), true); return; }
            loading = true;
            string from = game;
            ThreadPool.QueueUserWorkItem(o =>
            {
                string err;
                CarMesh m = CarMesh.Load(car, from, out err);
                try { BeginInvoke((Action)(() => ModelReady(m, err))); } catch { }
            });
        }

        void NoModel(string text, bool askFolder)
        {
            noModelText = text;
            gameButton.Visible = askFolder;
            mainIs3D = false;
            Place();
            noModel.Invalidate();
        }

        void ModelReady(CarMesh m, string err)
        {
            loading = false;
            if (IsDisposed) return;
            if (m == null)
            {
                NoModel(L("ما قدرت أقرأ مجسم السيارة من ملفات اللعبة، فالتصميم على اللوحة المفرودة بس.", "The car's body could not be read from the game's files, so designing is on the flat sheet only.") + "\n(" + err + ")", true);
                return;
            }
            try
            {
                mesh = m;
                scene = new CarScene(m);
                scene.Yaw = ar ? 322 : 38;
                pane = new CarPane(scene) { BackColor = Theme.Bg };
                pane.Pressed = PaneDown; pane.Moved = PaneMove; pane.Released = PaneUp; pane.Wheeled = PaneWheel;
                scene.SetTitle(car.Shown, ar);
                scene.PaintPicked = (r, g, b) => { Mark(null); baseColour = Color.FromArgb(r, g, b); SetBase(null, "colour"); };
                scene.SetHint(L("اسحب العنصر لتحريكه · العجلة فوقه تكبّره · اسحب السيارة لتدويرها · دبل كلك على مكان ينقل العنصر المحدد له",
                                "Drag an item to move it · the wheel over it sizes it · drag the car to turn it · a double click brings the chosen item there"), ar);
                Controls.Add(pane);
                noModel.Visible = false;
                mainIs3D = true;
                Place();
                Touch();
            }
            catch (Exception ex)
            {
                scene = null; pane = null; mesh = null;
                NoModel(L("المعاينة 3D ما اشتغلت على هذا الجهاز.", "The 3D view did not start on this computer.") + "\n(" + ex.Message + ")", false);
            }
        }

        // The sheet as it is now, with the editing marks, drawn when something changed.
        Surface Fresh()
        {
            if (shown == null) { shown = new Surface(P); stale = true; }
            if (stale) { stale = false; Render(shown, true); }
            return shown;
        }

        // The car puts on the sheet as it is now.
        void Wear()
        {
            var sf = Fresh();
            scene.SetSheet(sf.Pixels, P, P * 4);
        }

        // The topmost item at a place: `hit` is the place on the car (null when there is none), `p` on the sheet.
        Layer TopAt(CarHit hit, PointF p)
        {
            for (int i = layers.Count - 1; i >= 0; i--)
            {
                var l = layers[i];
                if (l.On != null && mesh != null ? hit != null && CarPaint.Under(l.On, hit.At, hit.Normal) : Hit(l, p)) return l;
            }
            return null;
        }

        // An item's own turn, taken up by its sticker: its lower edge along the car's axis laid on the body, then turned.
        void Aim(Layer l)
        {
            if (l.On == null) return;
            var flat = l.Axis != null ? V3.Flat(l.Axis, l.On.N) : null;
            if (flat == null)
            {
                // (The axis stands out of the body here: take the one nearest to how the item lay.)
                l.Axis = CarScene.Snap(l.On.N, l.On.Right);
                flat = V3.Flat(l.Axis, l.On.N) ?? V3.Flat(new[] { 0.3f, 0.5f, 0.8f }, l.On.N);
            }
            l.On.Right = V3.Turn(flat, l.On.N, l.Angle);
        }

        // An item goes to a place on the car, as a sticker; a flat item becomes one, as wide as it was there.
        // seen: it was put there in the 3D view, so it lies level to the eye there (along the car), plus its own turn.
        void PutOn(Layer l, CarHit hit, float[] offset, bool seen)
        {
            if (l.On == null)
            {
                l.On = new Decal { Flip = l.Flip, Metres = Math.Max(0.05f, Math.Min(4f, l.Width / S * hit.Scale)) };
                l.On.SetImage(l.Img);
                l.Axis = hit.Axis;
                l.Angle = 0;
            }
            else if (seen) l.Axis = hit.Axis;
            l.On.At = offset == null ? hit.At : V3.Add(hit.At, offset, 1);
            l.On.N = hit.Normal;
            Aim(l);
            l.X = Math.Max(0, Math.Min(S, hit.U * S));
            l.Y = Math.Max(0, Math.Min(S, hit.V * S));
        }

        void PaneDown(double x, double y, bool left, int clicks)
        {
            if (ActiveControl == textBox) ActiveControl = null;
            dragOnCar = turning = panning = offCar = movedFar = false;
            lastX = downX = x; lastY = downY = y;
            if (!left) { panning = true; return; }
            var hit = scene.PickSteady(x, y, pane.ViewWidth, pane.ViewHeight);
            if (hit != null)
            {
                if (clicks >= 2 && sel != null) { Mark(null); PutOn(sel, hit, null, true); Sync(); Touch(); return; }
                Layer l = TopAt(hit, new PointF(hit.U * S, hit.V * S));
                if (l != null)
                {
                    Select(l);
                    dragOnCar = dragMark = true;
                    grabOnCar = l.On != null ? V3.Add(l.On.At, hit.At, -1) : new float[3];
                    return;
                }
            }
            else
            {
                offCar = scene.Pick(x, y, pane.ViewWidth, pane.ViewHeight) == null;
                // (Two clicks beside the car bring it back to the middle.)
                if (offCar && clicks >= 2) { scene.Zoom = 1; scene.PanX = scene.PanY = 0; scene.Aim(); return; }
            }
            turning = true;
        }

        void PaneMove(double x, double y)
        {
            if (Math.Abs(x - downX) + Math.Abs(y - downY) > 5) movedFar = true;
            if (dragOnCar && sel != null)
            {
                if (Math.Abs(x - lastX) + Math.Abs(y - lastY) < 1.5) return;
                lastX = x; lastY = y;
                var hit = scene.PickSteady(x, y, pane.ViewWidth, pane.ViewHeight);
                if (hit == null) return;
                if (dragMark) { dragMark = false; Mark(null); }
                // (The grip eases to the item's middle, so it stays under the mouse from one panel to the next.)
                grabOnCar = new[] { grabOnCar[0] * 0.92f, grabOnCar[1] * 0.92f, grabOnCar[2] * 0.92f };
                PutOn(sel, hit, grabOnCar, true);
                Sync();
                Touch();
            }
            else if (panning)
            {
                double k = scene.MetresAPixel(pane.ViewWidth);
                scene.PanX -= (x - lastX) * k; scene.PanY += (y - lastY) * k;
                scene.Aim();
                lastX = x; lastY = y;
            }
            else if (turning)
            {
                scene.Yaw += (x - lastX) * 0.45;
                scene.Pitch += (y - lastY) * 0.35;
                scene.Aim();
                lastX = x; lastY = y;
            }
        }

        void PaneUp()
        {
            // A plain click beside the car lets go of the chosen item.
            if (turning && offCar && !movedFar && sel != null) Select(null);
            dragOnCar = turning = panning = offCar = false;
        }

        void PaneWheel(double x, double y, int delta)
        {
            if (sel != null)
            {
                var hit = scene.Pick(x, y, pane.ViewWidth, pane.ViewHeight);
                if (hit != null && TopAt(hit, new PointF(hit.U * S, hit.V * S)) == sel) { Grow(delta); return; }
            }
            scene.Zoom *= Math.Pow(1.1, delta / 120.0);
            scene.Aim();
        }

        // A new item lands where the user is looking: on the body in the middle of the 3D view, `metres` wide.
        void Land(Layer l, float metres)
        {
            if (scene == null || !mainIs3D || pane.ViewWidth < 10) return;
            double w = pane.ViewWidth, h = pane.ViewHeight;
            double[][] tries = { new[] { 0.5, 0.5 }, new[] { 0.5, 0.6 }, new[] { 0.5, 0.4 }, new[] { 0.4, 0.5 }, new[] { 0.6, 0.5 }, new[] { 0.5, 0.7 }, new[] { 0.35, 0.6 }, new[] { 0.65, 0.6 } };
            foreach (var t in tries)
            {
                var hit = scene.PickSteady(w * t[0], h * t[1], w, h);
                if (hit == null) continue;
                PutOn(l, hit, null, true);
                l.On.Metres = metres;
                return;
            }
        }

        // Back along the car: its lower edge on the car's axis nearest to how it lies now. A flat item on a part
        // of the car becomes a sticker there.
        void Straighten()
        {
            if (sel == null) return;
            Mark(null);
            if (sel.On != null) { sel.Axis = CarScene.Snap(sel.On.N, sel.On.Right); sel.Angle = 0; Aim(sel); }
            else if (scene == null) sel.Angle = 0;
            else
            {
                var hit = scene.At(sel.X / S, sel.Y / S);
                if (hit == null) { Say(L("العنصر مو على جزء من السيارة.", "The item is not on a part of the car.")); return; }
                PutOn(sel, hit, null, false);
            }
            Sync();
            Touch();
        }

        // ---- The background ---------------------------------------------------------------------------------
        // Whether the car keeps the game's paint; the box and the colour button's name follow.
        void SetPaint(bool on)
        {
            gamePaint = on;
            bool was = syncing;
            syncing = true;
            if (paintBox != null) paintBox.Checked = on;
            syncing = was;
            if (baseButton != null) baseButton.Text = on ? L("لون المعاينة...", "Preview colour...") : L("لون الخلفية...", "Background colour...");
        }

        void SetBase(Bitmap b, string kind)
        {
            baseImage = b;
            baseKind = b == null ? "colour" : kind;
            Touch();
        }

        // One of the ready colours, or any other: asked for under a button.
        bool AskColour(Control under, ref Color colour)
        {
            using (var d = new ColourPicker(colour, ar, z))
            {
                var at = under.PointToScreen(new Point(0, under.Height + 2));
                var area = Screen.FromControl(this).WorkingArea;
                d.Location = new Point(Math.Max(area.X, Math.Min(area.Right - d.Width, at.X)), Math.Min(area.Bottom - d.Height, at.Y));
                if (d.ShowDialog(this) != DialogResult.OK) return false;
                colour = d.Chosen;
                return true;
            }
        }

        void PickBase(Control under)
        {
            Color c = baseColour;
            if (!AskColour(under, ref c)) return;
            Mark(null);
            baseColour = c;
            SetBase(null, "colour");
        }

        void UseGame()
        {
            if (guide == null) { PickGame(); if (guide == null) return; }
            Mark(null);
            SetBase(new Bitmap(guide), "game");
        }

        void StartOver()
        {
            if (layers.Count == 0 && baseImage == null) return;
            Mark(null);
            layers.Clear();
            sel = null;
            SetPaint(true);
            SetBase(null, "colour");
            Relist();
            Say(L("رجعت السيارة فاضية. لو غيرت رأيك اضغط «رجوع».", "The car is plain again. Press \"Undo\" if you change your mind."));
        }

        static Bitmap Read(string file, int most)
        {
            // (A copy: the file is not kept open.)
            using (var img = Image.FromFile(file))
            {
                float k = Math.Min(1f, most / (float)Math.Max(img.Width, img.Height));
                var b = new Bitmap(Math.Max(1, (int)(img.Width * k)), Math.Max(1, (int)(img.Height * k)), PixelFormat.Format32bppArgb);
                // (Pixel on pixel: without the half-pixel setting a picture comes in moved by half a pixel.)
                using (var g = Graphics.FromImage(b))
                {
                    g.CompositingMode = CompositingMode.SourceCopy;
                    g.PixelOffsetMode = PixelOffsetMode.Half;
                    g.InterpolationMode = b.Width == img.Width && b.Height == img.Height ? InterpolationMode.NearestNeighbor : InterpolationMode.HighQualityBicubic;
                    g.DrawImage(img, new Rectangle(0, 0, b.Width, b.Height), 0, 0, img.Width, img.Height, GraphicsUnit.Pixel);
                }
                return b;
            }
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
            // The picture may hold the whole design as it was exported: the items still in the editor would
            // then lie over it a second time.
            bool drop = false;
            if (layers.Count > 0)
            {
                var opts = ar ? MessageBoxOptions.RightAlign | MessageBoxOptions.RtlReading : 0;
                var answer = MessageBox.Show(this, L("العناصر اللي أضفتها بالمحرر باقية وبتركب فوق الصورة.\n\nإذا الصورة فيها تصميمك كامل (صدّرتها من هنا وعدّلتها) اضغط «نعم» وتنشال العناصر عشان ما تتكرر.\nاضغط «لا» إذا تبيها تبقى فوق الصورة.",
                    "The items you added in the editor are still here and will lie over the picture.\n\nIf the picture holds your whole design (you exported it from here and changed it), press Yes and the items are taken away, so that nothing shows twice.\nPress No to keep them over the picture."),
                    Text, MessageBoxButtons.YesNoCancel, MessageBoxIcon.Question, MessageBoxDefaultButton.Button1, opts);
                if (answer == DialogResult.Cancel) return;
                drop = answer == DialogResult.Yes;
            }
            UseFileAt(f, drop);
        }

        // The picture `f` as the whole sheet; dropItems: the editor's items go (the picture has them). A
        // picture drawn on an exported plan comes in without the plan.
        void UseFileAt(string f, bool dropItems)
        {
            try
            {
                bool whole;
                using (var img = Image.FromFile(f)) whole = img.Width == S && img.Height == S;
                var b = Read(f, S);
                bool plain = mesh != null && Unplan(b, !whole);
                Mark(null);
                if (dropItems) { layers.Clear(); sel = null; Relist(); }
                SetBase(b, "file");
                Say(plain
                    ? L("دخلت الصورة وانشال منها مخطط السيارة: اللي بيدخل اللعبة رسمك بس.", "The picture is in, and the car's plan was taken off it: only your drawing goes into the game.")
                    : L("الصورة الكاملة تتمدد على اللوحة كلها. أحسن شي صورة 2048×2048 مرسومة على مخطط السيارة.", "A whole picture is stretched over the sheet. Best: a 2048×2048 picture drawn on the car's plan."));
            }
            catch { Say(L("ما قدرت أفتح الصورة.", "The picture could not be opened.")); }
        }

        // The names on the plan: left, right, front, rear, roof, bonnet, boot.
        static readonly string[] PlanAr = { "يسار", "يمين", "قدام", "ورا", "السقف", "الكبوت", "الشنطة" }, PlanEn = { "Left", "Right", "Front", "Rear", "Roof", "Bonnet", "Boot" };

        // Takes the car's plan off a picture drawn on an exported one (false: there was none on it). The plan
        // may have been written in either language. changed: the picture was made larger or smaller since.
        bool Unplan(Bitmap b, bool changed)
        {
            int w = b.Width, h = b.Height;
            bool[] lines;
            using (var one = CarPlan.Draw(mesh, w, h, PlanAr))
            using (var two = CarPlan.Draw(mesh, w, h, PlanEn))
                lines = CarPlan.Lines(new[] { one, two }, w, h, changed);
            var px = new int[w * h];
            var d = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadWrite, PixelFormat.Format32bppArgb);
            try
            {
                System.Runtime.InteropServices.Marshal.Copy(d.Scan0, px, 0, px.Length);
                if (!CarPlan.Strip(px, w, h, lines, changed)) return false;
                System.Runtime.InteropServices.Marshal.Copy(px, 0, d.Scan0, px.Length);
                return true;
            }
            finally { b.UnlockBits(d); }
        }

        void LoadGuide()
        {
            if (guide != null) guide.Dispose();
            // (A car of Czft's has no picture of its own: the game car's would only mislead. Its plan is the guide.)
            guide = car.Model != null ? null : Liveries.Stock(car, game);
            guideBox.Visible = guide != null || car.Model != null;
            canvas.Invalidate();
        }

        void PickGame()
        {
            using (var d = new FolderBrowserDialog { Description = L("اختر مجلد اللعبة (اللي فيه game_scarlett_master.exe)", "Pick the game's folder (the one with game_scarlett_master.exe)") })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                if (Liveries.SetGameDir(d.SelectedPath))
                {
                    game = d.SelectedPath;
                    LoadGuide();
                    noModelText = L("جاري تحميل مجسم السيارة...", "Loading the car's body...");
                    gameButton.Visible = false;
                    noModel.Invalidate();
                    LoadModel();
                }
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
            if (f != null) AddPictureFile(f);
        }

        void AddPictureFile(string f)
        {
            try
            {
                var l = new Layer { Kind = Layer.Picture, Img = Read(f, S), Name = Path.GetFileNameWithoutExtension(f) };
                Mark(null);
                Land(l, Math.Max(0.35f, Math.Min(1.2f, 0.6f * l.Img.Width / l.Img.Height)));
                AddLayer(l);
            }
            catch { Say(L("ما قدرت أفتح الصورة.", "The picture could not be opened.")); }
        }

        // A new text: what is in the box if the user wrote there first, or a word to write over.
        void AddText()
        {
            string text = (sel == null || sel.Kind != Layer.Words) && textBox.Text.Trim().Length > 0 ? textBox.Text : L("نص", "TEXT");
            var l = new Layer { Kind = Layer.Words, Text = text, Name = text, Font = fontName, Bold = boldBox.Checked, Outline = outlineBox.Checked, Colour = textColour };
            l.Img = TextPicture(l);
            l.Width = Math.Min(1200, l.Img.Width * 0.6f);
            Mark(null);
            Land(l, Math.Max(0.4f, Math.Min(1.8f, 0.26f * l.Img.Width / l.Img.Height)));
            AddLayer(l);
            // (Ready to be written over.)
            textBox.Focus();
            textBox.SelectAll();
        }

        void AddShape(Control under)
        {
            int id;
            using (var d = new ShapePicker(ar, z))
            {
                var at = under.PointToScreen(new Point(ar ? 0 : under.Width - d.Width, under.Height + 2));
                d.Location = new Point(Math.Max(0, at.X), at.Y);
                if (d.ShowDialog(this) != DialogResult.OK) return;
                id = d.Chosen;
            }
            AddShapeOf(id);
        }

        void AddShapeOf(int id)
        {
            var l = new Layer { Kind = Layer.Shape, ShapeId = id, Colour = textColour, Name = ShapeName(id) };
            l.Img = ShapePicture(id, l.Colour);
            l.Width = l.Img.Width >= 1024 ? 900 : 360;
            Mark(null);
            Land(l, l.Img.Width >= 1024 ? 1.6f : 0.5f);
            AddLayer(l);
        }

        // A text's words changed in the box: the text on the car follows, letter by letter.
        void TextTyped()
        {
            if (syncing || sel == null || sel.Kind != Layer.Words) return;
            Mark("text");
            sel.Text = textBox.Text;
            sel.Name = sel.Text;
            Remake(sel);
            syncing = true;
            int i = layers.IndexOf(sel);
            layersBox.Items[i] = sel.Name;
            layersBox.SelectedIndex = i;
            syncing = false;
            Touch();
        }

        // A text or a shape drawn anew after a change of its words or look. It keeps its height on the car.
        void Remake(Layer l)
        {
            if (l.Kind == Layer.Picture) return;
            float tall = l.On != null ? l.On.Tall : l.Height;
            var before = l.Img;
            l.Img = l.Kind == Layer.Words ? TextPicture(l) : ShapePicture(l.ShapeId, l.Colour);
            if (!layers.Any(x => x.Img == before) && !undo.Concat(redo).Any(st => st.Layers.Any(x => x.Img == before))) before.Dispose();
            float wide = tall * l.Img.Width / l.Img.Height;
            if (l.On != null) { l.On.SetImage(l.Img); l.On.Metres = Math.Max(0.03f, Math.Min(4f, wide)); }
            else l.Width = Math.Max(24, Math.Min(4096, wide));
            Sync();
        }

        void PickItemColour()
        {
            Color c = sel != null && sel.Kind != Layer.Picture ? sel.Colour : textColour;
            if (!AskColour(colourButton, ref c)) return;
            textColour = c;
            if (sel != null && sel.Kind != Layer.Picture) { Mark(null); sel.Colour = c; Remake(sel); Touch(); }
            Sync();
        }

        void PickFont()
        {
            using (var d = new FontPicker(fontName, ar, z))
            {
                var at = fontButton.PointToScreen(new Point(0, fontButton.Height + 2));
                d.Location = new Point(Math.Max(0, at.X), at.Y);
                if (d.ShowDialog(this) != DialogResult.OK || d.Chosen == null) return;
                fontName = d.Chosen;
                if (sel != null && sel.Kind == Layer.Words) { Mark(null); sel.Font = fontName; Remake(sel); Touch(); }
                Sync();
            }
        }

        void Duplicate()
        {
            if (sel == null) return;
            Mark(null);
            var l = sel.Clone();
            l.X = Math.Min(S - 40, sel.X + 80); l.Y = Math.Min(S - 40, sel.Y + 80);
            // (Beside the first, a little lower.)
            if (l.On != null) l.On.At = V3.Add(V3.Add(l.On.At, l.On.Right, 0.12f), l.On.Up, -0.12f);
            AddLayer(l);
        }

        // The same item on the car's other side, as in a mirror standing along the car: a text stays readable,
        // a shape points the same way along the car.
        void MirrorCopy()
        {
            if (sel == null) return;
            if (sel.On == null) { Say(L("النسخ للجهة الثانية يحتاج المجسم 3D.", "Copying to the other side needs the 3D car.")); return; }
            if (Math.Abs(sel.On.N[0]) < 0.35f && Math.Abs(sel.On.At[0]) < 0.12f) { Say(L("العنصر في نص السيارة، ما له جهة ثانية. حطه على جنب أول.", "The item is on the car's middle: it has no other side. Put it on a side first.")); return; }
            Mark(null);
            var l = sel.Clone();
            var d = l.On;
            d.At = new[] { -d.At[0], d.At[1], d.At[2] };
            d.N = new[] { -d.N[0], d.N[1], d.N[2] };
            d.Right = new[] { d.Right[0], -d.Right[1], -d.Right[2] };
            if (l.Axis != null) l.Axis = new[] { l.Axis[0], -l.Axis[1], -l.Axis[2] };
            l.Angle = -l.Angle;
            if (l.Kind == Layer.Shape) { l.Flip = !l.Flip; d.Flip = l.Flip; }
            AddLayer(l);
            Say(L("انضاف نفس العنصر على الجهة الثانية. لف السيارة وشوفه.", "The same item is now on the other side. Turn the car to see it."));
        }

        // Over or under the other items.
        void Reorder(int by)
        {
            if (sel == null) return;
            int i = layers.IndexOf(sel), j = i + by;
            if (j < 0 || j >= layers.Count) return;
            Mark(null);
            layers[i] = layers[j]; layers[j] = sel;
            Relist();
            Touch();
        }

        void DeleteLayer()
        {
            if (sel == null) return;
            Mark(null);
            int i = layers.IndexOf(sel);
            layers.RemoveAt(i);
            syncing = true;
            layersBox.Items.RemoveAt(i);
            syncing = false;
            Select(null);
        }

        void Select(Layer l)
        {
            sel = l;
            Sync();
            Touch();
        }

        // The controls follow the chosen item.
        void Sync()
        {
            syncing = true;
            layersBox.SelectedIndex = sel == null ? -1 : layers.IndexOf(sel);
            bool on = sel != null, words = on && sel.Kind == Layer.Words;
            foreach (var c in itemOnly) c.Enabled = on;
            // (The look of a text can be set before the text is added too.)
            foreach (var c in textOnly) c.Enabled = !on || words;
            colourButton.Enabled = !on || sel.Kind != Layer.Picture;
            textBox.Enabled = !on || words;
            if (on)
            {
                sizeBar.Value = sel.On != null ? (int)(sel.On.Metres * 1000) : (int)sel.Width;
                angleBar.Value = (int)Math.Round(sel.Angle);
                flipBox.Checked = sel.Flip;
            }
            if (words)
            {
                if (textBox.Text != sel.Text) textBox.Text = sel.Text;
                boldBox.Checked = sel.Bold;
                outlineBox.Checked = sel.Outline;
            }
            else if (on && textBox.Text.Length > 0) textBox.Text = "";
            fontButton.Text = words ? sel.Font : fontName;
            colourButton.Swatch = on && sel.Kind != Layer.Picture ? sel.Colour : textColour;
            undoButton.Enabled = undo.Count > 0;
            redoButton.Enabled = redo.Count > 0;
            syncing = false;
            // (A row drawn while the list was changing can be left half drawn.)
            layersBox.Invalidate();
            if (listShown != (layers.Count > 0)) { listShown = layers.Count > 0; layersBox.Visible = listShown; side.Invalidate(); }
        }

        void Grow(int delta)
        {
            if (sel == null) return;
            Mark("size");
            float k = (float)Math.Pow(1.06, delta / 120.0);
            if (sel.On != null) sel.On.Metres = Math.Max(0.03f, Math.Min(4f, sel.On.Metres * k));
            else sel.Width = Math.Max(sizeBar.Minimum, Math.Min(sizeBar.Maximum, sel.Width * k));
            Sync();
            Touch();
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
            Layer hit = TopAt(scene != null ? scene.At(p.X / S, p.Y / S) : null, p);
            Select(hit);
            if (hit != null) { dragging = dragMark = true; grab = new PointF(p.X - hit.X, p.Y - hit.Y); }
        }

        void CanvasMove(object s, MouseEventArgs e)
        {
            if (!dragging || sel == null) return;
            var p = Sheet(e.Location);
            float x = Math.Max(0, Math.Min(S, p.X - grab.X)), y = Math.Max(0, Math.Min(S, p.Y - grab.Y));
            if (sel.On != null && mesh != null)
            {
                // A sticker follows to the part of the car that this place of the sheet paints.
                var at = scene != null ? scene.At(x / S, y / S) : null;
                if (at == null) return;
                if (dragMark) { dragMark = false; Mark(null); }
                PutOn(sel, at, null, false);
            }
            else
            {
                if (dragMark) { dragMark = false; Mark(null); }
                sel.X = x; sel.Y = y;
            }
            Touch();
        }

        void CanvasWheel(object s, MouseEventArgs e) { Grow(e.Delta); }

        protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
        {
            if (keyData == (Keys.Control | Keys.Z)) { Undo(); return true; }
            if (keyData == (Keys.Control | Keys.Y) || keyData == (Keys.Control | Keys.Shift | Keys.Z)) { Redo(); return true; }
            if (ActiveControl != textBox && sel != null)
            {
                int step = (keyData & Keys.Shift) != 0 ? 24 : 4;
                Keys k = keyData & Keys.KeyCode;
                if (k == Keys.Delete) { DeleteLayer(); return true; }
                if (k == Keys.Escape) { Select(null); return true; }
                if (keyData == (Keys.Control | Keys.D)) { Duplicate(); return true; }
                if (k == Keys.Left || k == Keys.Right || k == Keys.Up || k == Keys.Down)
                {
                    Mark("nudge");
                    int dx = k == Keys.Left ? -1 : k == Keys.Right ? 1 : 0, dy = k == Keys.Up ? -1 : k == Keys.Down ? 1 : 0;
                    if (sel.On != null) sel.On.At = V3.Add(V3.Add(sel.On.At, sel.On.Right, dx * step * 0.0025f), sel.On.Up, -dy * step * 0.0025f);
                    else { sel.X = Math.Max(0, Math.Min(S, sel.X + dx * step)); sel.Y = Math.Max(0, Math.Min(S, sel.Y + dy * step)); }
                    Touch();
                    return true;
                }
            }
            return base.ProcessCmdKey(ref msg, keyData);
        }

        // ---- Texts and ready shapes, as pictures ------------------------------------------------------------
        static Bitmap TextPicture(Layer l)
        {
            string text = l.Text ?? "";
            if (text.Trim().Length == 0) return new Bitmap(96, 96, PixelFormat.Format32bppArgb);
            bool owned;
            FontFamily family = Theme.Family(l.Font, out owned);
            try
            {
                return TextPicture(l, text, family);
            }
            finally { if (owned) family.Dispose(); }
        }

        static Bitmap TextPicture(Layer l, string text, FontFamily family)
        {
            using (var path = new GraphicsPath())
            {
                var style = l.Bold ? FontStyle.Bold : FontStyle.Regular;
                if (!family.IsStyleAvailable(style))
                    foreach (FontStyle st in new[] { FontStyle.Regular, FontStyle.Bold, FontStyle.Italic, FontStyle.Bold | FontStyle.Italic })
                        if (family.IsStyleAvailable(st)) { style = st; break; }
                path.AddString(text, family, (int)style, 160f, new PointF(0, 0), StringFormat.GenericDefault);
                var box = path.GetBounds();
                if (box.Width < 1 || box.Height < 1) return new Bitmap(96, 96, PixelFormat.Format32bppArgb);
                // (A long text is drawn smaller, to stay a picture of a sane size.)
                float k = Math.Min(1f, 3900f / box.Width), edge = l.Outline ? 15f : 0f, pad = edge / 2 + 8;
                var b = new Bitmap((int)Math.Ceiling(box.Width * k + 2 * pad), (int)Math.Ceiling(box.Height * k + 2 * pad), PixelFormat.Format32bppArgb);
                using (var g = Graphics.FromImage(b))
                {
                    g.SmoothingMode = SmoothingMode.AntiAlias;
                    g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                    g.TranslateTransform(pad, pad);
                    g.ScaleTransform(k, k);
                    g.TranslateTransform(-box.X, -box.Y);
                    if (l.Outline)
                    {
                        // (Dark around a light text, light around a dark one.)
                        bool light = l.Colour.R * 0.30 + l.Colour.G * 0.59 + l.Colour.B * 0.11 > 110;
                        using (var pen = new Pen(light ? Color.FromArgb(14, 14, 16) : Color.White, edge / k) { LineJoin = LineJoin.Round }) g.DrawPath(pen, path);
                    }
                    using (var br = new SolidBrush(l.Colour)) g.FillPath(br, path);
                }
                return b;
            }
        }

        internal const int Shapes = 12;

        string ShapeName(int id)
        {
            string[] a = { "خط", "خطين", "خطين سباق", "خط مايل", "سهم سرعة", "دائرة", "حلقة", "نجمة", "مثلث", "سهم", "برق", "مربعات سباق" };
            string[] e = { "Stripe", "Two stripes", "Racing stripes", "Slanted stripe", "Speed wedge", "Circle", "Ring", "Star", "Triangle", "Arrow", "Bolt", "Checkers" };
            return (ar ? a : e)[Math.Max(0, Math.Min(Shapes - 1, id))];
        }

        internal static Bitmap ShapePicture(int id, Color c)
        {
            int[][] sizes = { new[] { 1024, 128 }, new[] { 1024, 200 }, new[] { 1024, 260 }, new[] { 1024, 160 }, new[] { 1024, 200 }, new[] { 512, 512 }, new[] { 512, 512 }, new[] { 512, 490 }, new[] { 512, 450 }, new[] { 1024, 400 }, new[] { 400, 640 }, new[] { 1024, 256 } };
            id = Math.Max(0, Math.Min(Shapes - 1, id));
            int w = sizes[id][0], h = sizes[id][1];
            var b = new Bitmap(w, h, PixelFormat.Format32bppArgb);
            using (var g = Graphics.FromImage(b))
            using (var br = new SolidBrush(c))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                switch (id)
                {
                    case 0: g.FillRectangle(br, 0, 0, w, h); break;
                    case 1: g.FillRectangle(br, 0, 0, w, 120); g.FillRectangle(br, 0, 152, w, 48); break;
                    case 2: g.FillRectangle(br, 0, 0, w, 110); g.FillRectangle(br, 0, 150, w, 110); break;
                    case 3: g.FillPolygon(br, new[] { new PointF(90, 0), new PointF(w, 0), new PointF(w - 90, h), new PointF(0, h) }); break;
                    case 4: g.FillPolygon(br, new[] { new PointF(0, h / 2f), new PointF(w, 0), new PointF(w, h) }); break;
                    case 5: g.FillEllipse(br, 2, 2, w - 4, h - 4); break;
                    case 6: using (var pen = new Pen(c, 58)) g.DrawEllipse(pen, 31, 31, w - 62, h - 62); break;
                    case 7:
                        {
                            var pts = new PointF[10];
                            for (int i = 0; i < 10; i++)
                            {
                                double a = -Math.PI / 2 + i * Math.PI / 5, r = i % 2 == 0 ? 254 : 100;
                                pts[i] = new PointF(256 + (float)(Math.Cos(a) * r), 268 + (float)(Math.Sin(a) * r));
                            }
                            g.FillPolygon(br, pts);
                            break;
                        }
                    case 8: g.FillPolygon(br, new[] { new PointF(w / 2f, 2), new PointF(w - 2, h - 2), new PointF(2, h - 2) }); break;
                    case 9: g.FillPolygon(br, new[] { new PointF(0, 140), new PointF(640, 140), new PointF(640, 0), new PointF(w, 200), new PointF(640, 400), new PointF(640, 260), new PointF(0, 260) }); break;
                    case 10: g.FillPolygon(br, new[] { new PointF(240, 0), new PointF(40, 360), new PointF(190, 360), new PointF(120, 640), new PointF(360, 250), new PointF(212, 250), new PointF(340, 0) }); break;
                    default:
                        g.SmoothingMode = SmoothingMode.None;
                        g.PixelOffsetMode = PixelOffsetMode.None;
                        for (int y = 0; y < 2; y++)
                            for (int x = 0; x < 8; x++)
                                if ((x + y) % 2 == 0) g.FillRectangle(br, x * 128, y * 128, 128, 128);
                        break;
                }
            }
            return b;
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

        // The sheet drawn on a surface: the background, the items in their order, and (marks) the grid and the
        // chosen item's outline. fine: the slower, smoother drawing, for the sheet that is saved.
        void Render(Surface sf, bool marks, bool fine = false)
        {
            int n = sf.N;
            float k = n / (float)S;
            using (var g = Graphics.FromImage(sf.Bmp))
            {
                // (The saved sheet stays clear where the car keeps its paint; on the screen the colour stands for it.)
                if (gamePaint && !marks && fine) g.Clear(Color.Transparent);
                else g.Clear(baseColour);
                if (baseImage != null)
                {
                    int slot = fine ? 1 : 0;
                    if (baseScaledOf != baseImage)
                    {
                        for (int i = 0; i < 2; i++) if (baseScaled[i] != null) { baseScaled[i].Dispose(); baseScaled[i] = null; }
                        baseScaledOf = baseImage;
                    }
                    if (baseScaled[slot] == null || baseScaled[slot].Width != n)
                    {
                        if (baseScaled[slot] != null) baseScaled[slot].Dispose();
                        baseScaled[slot] = new Bitmap(n, n, PixelFormat.Format32bppPArgb);
                        using (var bg = Graphics.FromImage(baseScaled[slot])) { bg.InterpolationMode = InterpolationMode.HighQualityBicubic; bg.PixelOffsetMode = PixelOffsetMode.Half; bg.DrawImage(baseImage, new Rectangle(0, 0, n, n), 0, 0, baseImage.Width, baseImage.Height, GraphicsUnit.Pixel); }
                    }
                    g.DrawImageUnscaled(baseScaled[slot], 0, 0);
                }
            }
            foreach (var l in layers)
            {
                if (l.On != null && mesh != null) { CarPaint.Lay(mesh, sf.Px, sf.Stamp, n, l.On, false); continue; }
                using (var g = Graphics.FromImage(sf.Bmp))
                {
                    g.InterpolationMode = fine ? InterpolationMode.HighQualityBicubic : InterpolationMode.Bilinear;
                    g.SmoothingMode = SmoothingMode.AntiAlias;
                    if (fine) g.PixelOffsetMode = PixelOffsetMode.Half;
                    DrawLayer(g, l, k);
                }
            }
            if (!marks) return;
            if (sel != null && sel.On != null && mesh != null) CarPaint.Lay(mesh, sf.Px, sf.Stamp, n, sel.On, true);
            using (var g = Graphics.FromImage(sf.Bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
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
                if (sel != null && (sel.On == null || mesh == null))
                {
                    g.TranslateTransform(sel.X * k, sel.Y * k);
                    g.RotateTransform(sel.Angle);
                    float w = sel.Width * k, h = sel.Height * k;
                    using (var pen = new Pen(Theme.Accent, 3f) { DashStyle = DashStyle.Dash }) g.DrawRectangle(pen, -w / 2, -h / 2, w, h);
                    g.ResetTransform();
                }
            }
        }

        void PaintCanvas(Graphics g)
        {
            int n = canvas.Width;
            var sf = Fresh();
            g.InterpolationMode = n < P ? InterpolationMode.HighQualityBilinear : InterpolationMode.Bilinear;
            g.PixelOffsetMode = PixelOffsetMode.Half;
            g.DrawImage(sf.Bmp, new Rectangle(0, 0, n, n), 0, 0, P, P, GraphicsUnit.Pixel);
            if (guide != null && guideBox.Checked && advBox.Checked)
                using (var ia = new ImageAttributes())
                {
                    ia.SetColorMatrix(new ColorMatrix { Matrix33 = baseImage == null && layers.Count == 0 ? 0.55f : 0.32f });
                    g.DrawImage(guide, new Rectangle(0, 0, n, n), 0, 0, guide.Width, guide.Height, GraphicsUnit.Pixel, ia);
                }
            if (mesh != null && guideBox.Checked && advBox.Checked)
            {
                // The car's plan too (made once for a size of the sheet's view).
                if (planShown == null || planShown.Width != n || planOf != mesh)
                {
                    if (planShown != null) planShown.Dispose();
                    planShown = CarPlan.Draw(mesh, n, n, ar ? PlanAr : PlanEn);
                    planOf = mesh;
                }
                using (var ia = new ImageAttributes())
                {
                    ia.SetColorMatrix(new ColorMatrix { Matrix33 = 0.75f });
                    g.DrawImage(planShown, new Rectangle(0, 0, n, n), 0, 0, n, n, GraphicsUnit.Pixel, ia);
                }
            }
            g.SmoothingMode = SmoothingMode.AntiAlias;
            if (mainIs3D)
                using (var pen = new Pen(Color.FromArgb(200, Theme.Accent), 2f)) g.DrawRectangle(pen, 1, 1, n - 2, n - 2);
        }

        // The sheet as it will be saved.
        Surface Compose()
        {
            var sf = new Surface(S);
            Render(sf, false, true);
            return sf;
        }

        // plan: with the car's plan drawn over the design (see CarPlan).
        void Export(bool plan)
        {
            if (plan && mesh == null) { Say(L("المخطط يحتاج مجسم السيارة (ملفات اللعبة).", "The plan needs the car's body (the game's files).")); return; }
            using (var d = new SaveFileDialog { Filter = "PNG|*.png", FileName = car.Shown + (plan ? " plan.png" : " livery.png") })
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                if (!ExportTo(d.FileName, plan) || !plan) return;
                var opts = ar ? MessageBoxOptions.RightAlign | MessageBoxOptions.RtlReading : 0;
                MessageBox.Show(this, L("انحفظت الصورة ومعها مخطط السيارة: الخطوط الوردية هي حدود قطع البدي، والأسماء تبين كل جهة.\n\n• افتحها في برنامج يحفظ الشفافية (فوتوشوب، GIMP، Krita، Paint.NET) وارسم عليها.\n• خل مقاسها 2048×2048 واحفظها PNG.\n• ما تحتاج تمسح الخطوط: رجّع الصورة من «صورة كاملة» والمخطط ينشال لحاله، واللي يدخل اللعبة رسمك بس.\n• الأماكن الفاضية (الشفافة) يبان فيها صبغ السيارة من اللعبة.",
                    "The picture is written with the car's plan on it: the pink lines are the edges of the body's pieces, and the names tell each side.\n\n• Open it in a program that keeps clear pixels (Photoshop, GIMP, Krita, Paint.NET) and draw on it.\n• Keep it 2048×2048 and save it as a PNG.\n• No need to rub the lines out: bring the picture back with \"Whole picture\" and the plan comes off by itself, so only your drawing goes into the game.\n• Where nothing is drawn (clear), the car's paint from the game shows."),
                    Text, MessageBoxButtons.OK, MessageBoxIcon.Information, MessageBoxDefaultButton.Button1, opts);
            }
        }

        bool ExportTo(string file, bool plan)
        {
            try
            {
                using (var sf = Compose())
                {
                    if (plan)
                        using (var lines = CarPlan.Draw(mesh, S, S, ar ? PlanAr : PlanEn))
                        using (var g = Graphics.FromImage(sf.Bmp)) g.DrawImageUnscaled(lines, 0, 0);
                    sf.Bmp.Save(file, ImageFormat.Png);
                }
                Say(plan
                    ? L("انحفظت الصورة مع مخطط السيارة. ارسم عليها ورجّعها من «صورة كاملة»: المخطط ينشال لحاله.", "Written with the car's plan. Draw on it and bring it back with \"Whole picture\": the plan comes off by itself.")
                    : L("انحفظت الصورة. عدّلها في أي برنامج رسم ورجّعها من «صورة كاملة».", "Picture written. Change it in any paint program and bring it back with \"Whole picture\"."));
                return true;
            }
            catch (Exception ex) { Say(ex.Message); return false; }
        }

        // ---- The design, kept with its items still apart ----------------------------------------------------
        // Beside the finished picture the game shows, the design itself is written: the background and each
        // item with its place on the car. Opening the car's livery again brings it back as it was, every item
        // still to be moved, changed or taken away.
        static string Hex(Color c) { return "#" + c.R.ToString("x2") + c.G.ToString("x2") + c.B.ToString("x2"); }
        static Color Unhex(object o, Color otherwise) { try { return ColorTranslator.FromHtml((string)o); } catch { return otherwise; } }
        static float Num(object o) { return Convert.ToSingle(o, System.Globalization.CultureInfo.InvariantCulture); }
        static float[] Three(object o)
        {
            var list = o as System.Collections.IList;
            if (list == null || list.Count != 3) return null;
            return new[] { Num(list[0]), Num(list[1]), Num(list[2]) };
        }

        void SaveDesign()
        {
            string dir = Liveries.DesignDir(car);
            try
            {
                Directory.CreateDirectory(dir);
                foreach (var f in Directory.GetFiles(dir)) File.Delete(f);
                var items = new List<object>();
                for (int i = 0; i < layers.Count; i++)
                {
                    var l = layers[i];
                    var o = new Dictionary<string, object>();
                    o["kind"] = l.Kind; o["name"] = l.Name;
                    o["x"] = l.X; o["y"] = l.Y; o["width"] = l.Width; o["angle"] = l.Angle; o["flip"] = l.Flip;
                    if (l.Kind == Layer.Picture) { o["file"] = "item" + i + ".png"; l.Img.Save(Path.Combine(dir, "item" + i + ".png"), ImageFormat.Png); }
                    else
                    {
                        o["colour"] = Hex(l.Colour);
                        if (l.Kind == Layer.Shape) o["shape"] = l.ShapeId;
                        else { o["text"] = l.Text; o["font"] = l.Font; o["bold"] = l.Bold; o["outline"] = l.Outline; }
                    }
                    if (l.Axis != null) o["axis"] = l.Axis;
                    if (l.On != null)
                    {
                        o["at"] = l.On.At; o["out"] = l.On.N; o["right"] = l.On.Right; o["metres"] = l.On.Metres;
                    }
                    items.Add(o);
                }
                var all = new Dictionary<string, object>();
                all["version"] = 1;
                all["background"] = baseKind;
                all["paint"] = gamePaint;
                all["colour"] = Hex(baseColour);
                all["items"] = items;
                if (baseKind == "file" && baseImage != null) baseImage.Save(Path.Combine(dir, "background.png"), ImageFormat.Png);
                File.WriteAllText(Path.Combine(dir, "design.json"), new System.Web.Script.Serialization.JavaScriptSerializer().Serialize(all));
            }
            catch
            {
                // (Half a design is worse than none: the saved picture then opens as the background.)
                try { if (Directory.Exists(dir)) Directory.Delete(dir, true); } catch { }
            }
        }

        bool LoadDesign()
        {
            string dir = Liveries.DesignDir(car), file = Path.Combine(dir, "design.json");
            if (!File.Exists(file) || !File.Exists(Liveries.PngOf(car))) return false;
            try
            {
                var all = new System.Web.Script.Serialization.JavaScriptSerializer { MaxJsonLength = 1 << 26 }.Deserialize<Dictionary<string, object>>(File.ReadAllText(file));
                var found = new List<Layer>();
                foreach (Dictionary<string, object> o in (System.Collections.IEnumerable)all["items"])
                {
                    var l = new Layer { Kind = Convert.ToInt32(o["kind"]), Name = (string)o["name"], X = Num(o["x"]), Y = Num(o["y"]), Width = Num(o["width"]), Angle = Num(o["angle"]), Flip = (bool)o["flip"] };
                    if (l.Kind == Layer.Picture) l.Img = Read(Path.Combine(dir, Path.GetFileName((string)o["file"])), S);
                    else
                    {
                        l.Colour = Unhex(o["colour"], Color.White);
                        if (l.Kind == Layer.Shape) { l.ShapeId = Convert.ToInt32(o["shape"]); l.Img = ShapePicture(l.ShapeId, l.Colour); }
                        else { l.Kind = Layer.Words; l.Text = (string)o["text"]; l.Font = (string)o["font"]; l.Bold = (bool)o["bold"]; l.Outline = (bool)o["outline"]; l.Img = TextPicture(l); }
                    }
                    if (o.ContainsKey("axis")) l.Axis = Three(o["axis"]);
                    if (o.ContainsKey("at"))
                    {
                        float[] at = Three(o["at"]), n = Three(o["out"]), right = Three(o["right"]);
                        if (at != null && n != null && right != null)
                        {
                            l.On = new Decal { At = at, N = n, Right = right, Metres = Math.Max(0.03f, Math.Min(4f, Num(o["metres"]))), Flip = l.Flip };
                            l.On.SetImage(l.Img);
                        }
                    }
                    found.Add(l);
                }
                string kind = (string)all["background"];
                Bitmap back = null;
                if (kind == "file") back = Read(Path.Combine(dir, "background.png"), S);
                else if (kind == "game") { if (guide != null) back = new Bitmap(guide); }
                else if (kind == "grid") back = Liveries.Grid();
                baseColour = Unhex(all["colour"], baseColour);
                baseImage = back;
                baseKind = back == null ? "colour" : kind;
                // (A design from before there was the choice covered the car.)
                SetPaint(all.ContainsKey("paint") && all["paint"] is bool && (bool)all["paint"]);
                layers.Clear();
                layers.AddRange(found);
                sel = null;
                Relist();
                Touch();
                return true;
            }
            catch { return false; }
        }

        // The car wearing the saved sheet, as the small picture of the liveries page. (Without it the page shows the sheet.)
        void KeepPicture(Bitmap full)
        {
            if (mesh != null) { WritePicture(mesh, car, full, baseColour); return; }
            try { string file = Liveries.CarPictureOf(car); if (File.Exists(file)) File.Delete(file); } catch { }
        }

        // The car wearing a sheet, written as the picture its card shows.
        // The car's own paint, where the sheet is clear, as shown in such pictures.
        internal static readonly Color PlainPaint = Color.FromArgb(226, 228, 232);

        internal static void WritePicture(CarMesh mesh, LiveryCar car, Bitmap full, Color? paint = null)
        {
            try
            {
                using (var small = new Bitmap(P, P, PixelFormat.Format32bppPArgb))
                {
                    using (var g = Graphics.FromImage(small)) { g.Clear(paint ?? PlainPaint); g.InterpolationMode = InterpolationMode.HighQualityBilinear; g.DrawImage(full, 0, 0, P, P); }
                    var bits = small.LockBits(new Rectangle(0, 0, P, P), ImageLockMode.ReadOnly, PixelFormat.Format32bppPArgb);
                    try
                    {
                        // (Drawn at twice the size and brought down: the software drawing has hard edges.)
                        using (var pic = CarScene.Picture(mesh, bits.Scan0, P, bits.Stride, 1248, 528, 322, 12, 0.93))
                            if (pic != null)
                                using (var half = new Bitmap(624, 264, PixelFormat.Format32bppArgb))
                                {
                                    using (var g = Graphics.FromImage(half)) { g.InterpolationMode = InterpolationMode.HighQualityBicubic; g.PixelOffsetMode = PixelOffsetMode.HighQuality; g.DrawImage(pic, 0, 0, 624, 264); }
                                    half.Save(Liveries.CarPictureOf(car), ImageFormat.Png);
                                }
                    }
                    finally { small.UnlockBits(bits); }
                }
            }
            catch { }
        }

        // The same for liveries saved before there were such pictures, from their saved sheets. True when one
        // was written. (Slow: for a thread of its own, one that may own windows' drawing objects.)
        internal static bool WriteMissingPictures(IList<LiveryCar> cars, string game)
        {
            bool any = false;
            foreach (var c in cars)
            {
                try
                {
                    if (File.Exists(Liveries.CarPictureOf(c)) || !File.Exists(Liveries.PngOf(c))) continue;
                    string error;
                    var m = CarMesh.Load(c, game, out error);
                    if (m == null) { if (error == "no game files") break; continue; }
                    using (var sheet = Image.FromFile(Liveries.PngOf(c)))
                    using (var copy = new Bitmap(sheet)) WritePicture(m, c, copy);
                    any |= File.Exists(Liveries.CarPictureOf(c));
                }
                catch { }
            }
            return any;
        }

        void SaveAll()
        {
            Cursor = Cursors.WaitCursor;
            string err;
            try
            {
                using (var sf = Compose())
                {
                    // (A model of Czft's is drawn on a sheet of its own shape: the game gets it carried over to its own.)
                    string why;
                    CarMesh own = car.Model == null ? null : mesh ?? CarMesh.Load(car, game, out why);
                    using (var worn = own != null && own.Laid ? CarPlan.ToGame(own, sf.Bmp, S, !gamePaint) : null)
                        err = Liveries.Save(car, sf.Bmp, gamePaint, worn);
                    if (err == null) { KeepPicture(sf.Bmp); SaveDesign(); }
                }
            }
            finally { Cursor = Cursors.Default; }
            if (err != null) { Say(err); return; }
            Changed = true;
            DialogResult = DialogResult.OK;
            Close();
        }
    }

    // The small list that picks a text's font: each name written in its own face.
    class FontPicker : Form
    {
        readonly ListBox list;
        public string Chosen { get; private set; }

        public FontPicker(string current, bool ar, float z)
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.Manual;
            BackColor = Theme.FieldLine;
            ClientSize = new Size((int)(260 * z), (int)(330 * z));
            Padding = new Padding(1);
            list = new ListBox { Dock = DockStyle.Fill, BackColor = Theme.Field, ForeColor = Theme.Text, BorderStyle = BorderStyle.None, IntegralHeight = false,
                DrawMode = DrawMode.OwnerDrawFixed, ItemHeight = (int)(28 * z) };
            if (Theme.HasOwn) list.Items.Add(Theme.OwnName);
            foreach (var f in FontFamily.Families.Select(f => f.Name).Where(n => n.Length > 0 && n != Theme.OwnName).Distinct()) list.Items.Add(f);
            list.SelectedItem = current;
            list.DrawItem += (s, e) =>
            {
                if (e.Index < 0) return;
                bool on = (e.State & DrawItemState.Selected) != 0;
                using (var b = new SolidBrush(on ? Theme.AccentDim : Theme.Field)) e.Graphics.FillRectangle(b, e.Bounds);
                string name = (string)list.Items[e.Index];
                Font face = null;
                try { face = new Font(name, 15f * z, FontStyle.Regular, GraphicsUnit.Pixel); } catch { }
                // (A symbol font would show its own name as symbols: such a name is written in the plain face.)
                bool plain = face == null || face.Name != name || name.IndexOf("Symbol", StringComparison.OrdinalIgnoreCase) >= 0 || name.IndexOf("dings", StringComparison.OrdinalIgnoreCase) >= 0 || name.StartsWith("Segoe MDL") || name.StartsWith("Segoe Fluent") || name == "Marlett" || name.StartsWith("HoloLens");
                using (var shown = plain ? Theme.Make(14f * z, 0) : null)
                    TextRenderer.DrawText(e.Graphics, name, shown ?? face, Rectangle.Inflate(e.Bounds, -(int)(8 * z), 0), on ? Color.White : Theme.Text, TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.SingleLine);
                if (face != null) face.Dispose();
            };
            Ui.DarkScroll(list);
            list.MouseClick += (s, e) => Take();
            list.KeyDown += (s, e) => { if (e.KeyCode == Keys.Enter) Take(); else if (e.KeyCode == Keys.Escape) { DialogResult = DialogResult.Cancel; Close(); } };
            Controls.Add(list);
            Deactivate += (s, e) => { if (DialogResult == DialogResult.None) { DialogResult = DialogResult.Cancel; Close(); } };
        }

        void Take()
        {
            if (list.SelectedItem == null) return;
            Chosen = (string)list.SelectedItem;
            DialogResult = DialogResult.OK;
            Close();
        }
    }

    // The small window of ready colours, with a way to any other colour.
    class ColourPicker : Form
    {
        public Color Chosen { get; private set; }
        bool asking;

        public ColourPicker(Color current, bool ar, float z)
        {
            Func<float, int> Z = v => (int)Math.Round(v * z);
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.Manual;
            BackColor = Theme.FieldLine;
            Padding = new Padding(1);
            Chosen = current;
            int cols = 5, cell = Z(40), gap = Z(6), pad = Z(10);
            var body = new Panel { Dock = DockStyle.Fill, BackColor = Theme.Panel };
            Controls.Add(body);
            var all = LiveryEditor.Palette;
            for (int i = 0; i < all.Length; i++)
            {
                Color c = all[i];
                int col = i % cols;
                if (ar) col = cols - 1 - col;
                var b = new UiButton { Bounds = new Rectangle(pad + col * (cell + gap), pad + (i / cols) * (cell + gap), cell, cell), BackColor = Theme.Panel, Swatch = c, Radius = Z(9), Checked = c.ToArgb() == current.ToArgb() };
                b.Click += (s, e) => { Chosen = c; DialogResult = DialogResult.OK; Close(); };
                body.Controls.Add(b);
            }
            int rows = (all.Length + cols - 1) / cols, w = pad * 2 + cols * cell + (cols - 1) * gap, top = pad + rows * (cell + gap) + Z(2);
            var more = new UiButton { Text = ar ? "لون ثاني..." : "Another colour...", Bounds = new Rectangle(pad, top, w - 2 * pad, Z(32)), BackColor = Theme.Panel, Font = Theme.Face(12.5f * z, false), Radius = Z(8), Mirrored = ar };
            more.Click += (s, e) =>
            {
                asking = true;
                using (var d = new ColorDialog { Color = Chosen, FullOpen = true })
                {
                    if (d.ShowDialog(this) == DialogResult.OK) { Chosen = d.Color; DialogResult = DialogResult.OK; Close(); }
                }
                asking = false;
            };
            body.Controls.Add(more);
            ClientSize = new Size(w + 2, top + Z(32) + pad + 2);
            KeyPreview = true;
            KeyDown += (s, e) => { if (e.KeyCode == Keys.Escape) { DialogResult = DialogResult.Cancel; Close(); } };
            Deactivate += (s, e) => { if (!asking && DialogResult == DialogResult.None) { DialogResult = DialogResult.Cancel; Close(); } };
        }
    }

    // The small window of ready shapes.
    class ShapePicker : Form
    {
        public int Chosen { get; private set; }

        public ShapePicker(bool ar, float z)
        {
            Func<float, int> Z = v => (int)Math.Round(v * z);
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.Manual;
            BackColor = Theme.FieldLine;
            Padding = new Padding(1);
            int cols = 4, cw = Z(84), ch = Z(60), gap = Z(6), pad = Z(10);
            var body = new Panel { Dock = DockStyle.Fill, BackColor = Theme.Panel };
            Controls.Add(body);
            for (int i = 0; i < LiveryEditor.Shapes; i++)
            {
                int id = i, col = i % cols;
                if (ar) col = cols - 1 - col;
                var b = new UiButton { Bounds = new Rectangle(pad + col * (cw + gap), pad + (i / cols) * (ch + gap), cw, ch), BackColor = Theme.Panel, Radius = Z(9) };
                b.Picture = LiveryEditor.ShapePicture(i, Color.White);
                b.Click += (s, e) => { Chosen = id; DialogResult = DialogResult.OK; Close(); };
                body.Controls.Add(b);
            }
            int rows = (LiveryEditor.Shapes + cols - 1) / cols;
            ClientSize = new Size(pad * 2 + cols * cw + (cols - 1) * gap + 2, pad * 2 + rows * ch + (rows - 1) * gap + 2);
            KeyPreview = true;
            KeyDown += (s, e) => { if (e.KeyCode == Keys.Escape) { DialogResult = DialogResult.Cancel; Close(); } };
            Deactivate += (s, e) => { if (DialogResult == DialogResult.None) { DialogResult = DialogResult.Cancel; Close(); } };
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
            float z;
            using (var g = CreateGraphics()) z = g.DpiX / 96f;
            Func<float, int> Z = v => (int)Math.Round(v * z);
            Func<float, bool, Font> F = (px, bold) => Theme.Make(px * z, bold ? 1 : 0);
            Text = ar ? "اختر السيارة" : "Pick the car";
            Font = F(13f, false);
            AutoScaleMode = AutoScaleMode.None;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = MinimizeBox = false;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.CenterParent;
            BackColor = Theme.Bg;
            ForeColor = Theme.Text;
            ClientSize = new Size(Z(380), Z(520));
            Ui.DarkTitle(this);
            var rtl = ar ? RightToLeft.Yes : RightToLeft.No;
            Controls.Add(new Label { Text = ar ? "سيارة التلبيسة" : "The livery's car", Bounds = new Rectangle(Z(18), Z(14), Z(344), Z(30)), Font = F(20f, true), ForeColor = Color.White, RightToLeft = rtl });
            Controls.Add(new Label { Text = ar ? "اكتب اسم موديل السيارة بالإنجليزي للبحث:" : "Type the car's model name to search:", Bounds = new Rectangle(Z(18), Z(48), Z(344), Z(22)), ForeColor = Theme.Muted, RightToLeft = rtl });
            var box = new UiPanel { Bounds = new Rectangle(Z(18), Z(74), Z(344), Z(386)), BackColor = Theme.Bg };
            box.Fields.Add(new RectangleF(0, 0, Z(344), Z(34)));
            box.Fields.Add(new RectangleF(0, Z(42), Z(344), Z(344)));
            Controls.Add(box);
            search = new TextBox { Bounds = new Rectangle(Z(10), Z(7), Z(324), Z(22)), BackColor = Theme.Field, ForeColor = Color.White, BorderStyle = BorderStyle.None, RightToLeft = RightToLeft.No, Font = F(14f, false) };
            search.TextChanged += (s, e) => Fill();
            search.KeyDown += (s, e) => { if (e.KeyCode == Keys.Down && list.Items.Count > 0) { list.Focus(); list.SelectedIndex = Math.Max(0, list.SelectedIndex); } };
            box.Controls.Add(search);
            list = new ListBox { Bounds = new Rectangle(Z(4), Z(46), Z(336), Z(336)), BackColor = Theme.Field, ForeColor = Theme.Text, BorderStyle = BorderStyle.None, IntegralHeight = false, RightToLeft = RightToLeft.No,
                DrawMode = DrawMode.OwnerDrawFixed, ItemHeight = Z(28), Font = F(14f, false) };
            list.DrawItem += (s, e) =>
            {
                if (e.Index < 0 || e.Index >= shown.Count) return;
                bool on = (e.State & DrawItemState.Selected) != 0;
                using (var b = new SolidBrush(on ? Theme.AccentDim : Theme.Field)) e.Graphics.FillRectangle(b, e.Bounds);
                var c = shown[e.Index];
                TextRenderer.DrawText(e.Graphics, c.Shown, list.Font, Rectangle.Inflate(e.Bounds, -Z(10), 0), on ? Color.White : Theme.Text, TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine);
                if (Liveries.Has(c))
                    TextRenderer.DrawText(e.Graphics, ar ? "لها تلبيسة ✓" : "has a livery ✓", list.Font, Rectangle.Inflate(e.Bounds, -Z(10), 0), Theme.Accent2, TextFormatFlags.Right | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | (ar ? TextFormatFlags.RightToLeft : 0));
            };
            Ui.DarkScroll(list);
            list.DoubleClick += (s, e) => Take();
            box.Controls.Add(list);
            var ok = new UiButton { Text = ar ? "التالي" : "Next", Bounds = new Rectangle(ar ? Z(202) : Z(18), Z(472), Z(160), Z(36)), Accent = true, BackColor = Theme.Bg, Font = F(14f, true), Radius = Z(9) };
            ok.Click += (s, e) => Take();
            Controls.Add(ok);
            Controls.Add(new Label { Text = string.Format(ar ? "{0} سيارة" : "{0} cars", Liveries.Cars.Count), Bounds = new Rectangle(ar ? Z(18) : Z(190), Z(480), Z(172), Z(22)), ForeColor = Theme.Muted, RightToLeft = rtl,
                TextAlign = ContentAlignment.TopRight });
            search.KeyDown += (s, e) => { if (e.KeyCode == Keys.Enter) { e.SuppressKeyPress = true; Take(); } };
            list.KeyDown += (s, e) => { if (e.KeyCode == Keys.Enter) Take(); };
            Fill();
        }

        void Fill()
        {
            string q = search.Text.Trim().Replace(" ", "");
            shown = Liveries.Cars.Where(c => q.Length == 0 || (c.Title ?? c.Name).Replace("_", "").Replace(" ", "").IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0).ToList();
            list.BeginUpdate();
            list.Items.Clear();
            foreach (var c in shown) list.Items.Add(c.Donor != null ? c.Shown + "   ·  Czft" : c.Shown);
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
