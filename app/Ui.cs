// ManualVI.exe: the small controls of the app's own windows (buttons, sliders, tick boxes), drawn in the
// app's dark look instead of Windows' grey ones. Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

namespace ManualVI
{
    static class Ui
    {
        public static GraphicsPath Round(RectangleF r, float rad)
        {
            var p = new GraphicsPath();
            float d = Math.Max(0.5f, Math.Min(rad * 2, Math.Min(r.Width, r.Height)));
            p.AddArc(r.X, r.Y, d, d, 180, 90);
            p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
            p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
            p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
            p.CloseFigure();
            return p;
        }

        public static void Fill(Graphics g, RectangleF r, float rad, Color c)
        {
            using (var p = Round(r, rad)) using (var b = new SolidBrush(c)) g.FillPath(b, p);
        }

        public static void Edge(Graphics g, RectangleF r, float rad, Color c, float width)
        {
            r.Inflate(-width / 2, -width / 2);
            using (var p = Round(r, rad)) using (var pen = new Pen(c, width)) g.DrawPath(pen, p);
        }

        public static Color Mix(Color a, Color b, float t)
        {
            return Color.FromArgb((int)(a.R + (b.R - a.R) * t), (int)(a.G + (b.G - a.G) * t), (int)(a.B + (b.B - a.B) * t));
        }

        [System.Runtime.InteropServices.DllImport("uxtheme.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)] static extern int SetWindowTheme(IntPtr h, string app, string ids);

        // Dark scroll bars for one of Windows' own controls, where Windows has them.
        public static void DarkScroll(Control c)
        {
            EventHandler set = (s, e) => { try { SetWindowTheme(c.Handle, "DarkMode_Explorer", null); } catch { } };
            c.HandleCreated += set;
            if (c.IsHandleCreated) set(c, EventArgs.Empty);
        }

        [System.Runtime.InteropServices.DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h, int attr, ref int value, int size);

        // A dark title bar, where Windows has one.
        public static void DarkTitle(Form f)
        {
            EventHandler set = (s, e) => { try { int on = 1; DwmSetWindowAttribute(f.Handle, 20, ref on, 4); } catch { } };
            f.HandleCreated += set;
            if (f.IsHandleCreated) set(f, EventArgs.Empty);
        }
    }

    // A button: rounded, lit under the mouse. Accent is the one main action; Checked is a chosen tab or switch.
    class UiButton : Control
    {
        bool hot, down, accent, chosen;
        Color swatch = Color.Empty;
        public float Radius = 8;
        // Its words are read right to left (Arabic with signs or Latin letters among it).
        public bool Mirrored;
        // A picture to show instead of text.
        public Image Picture;

        public UiButton()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            SetStyle(ControlStyles.Selectable | ControlStyles.StandardDoubleClick, false);
            Cursor = Cursors.Hand;
            ForeColor = Theme.Text;
        }

        public bool Accent { get { return accent; } set { accent = value; Invalidate(); } }
        public bool Checked { get { return chosen; } set { chosen = value; Invalidate(); } }
        // A colour to show instead of text (a colour picker's button).
        public Color Swatch { get { return swatch; } set { swatch = value; Invalidate(); } }

        protected override void OnTextChanged(EventArgs e) { base.OnTextChanged(e); Invalidate(); }
        protected override void OnEnabledChanged(EventArgs e) { base.OnEnabledChanged(e); Invalidate(); }
        protected override void OnMouseEnter(EventArgs e) { hot = true; Invalidate(); base.OnMouseEnter(e); }
        protected override void OnMouseLeave(EventArgs e) { hot = down = false; Invalidate(); base.OnMouseLeave(e); }
        protected override void OnMouseDown(MouseEventArgs e) { if (e.Button == MouseButtons.Left) { down = true; Invalidate(); } base.OnMouseDown(e); }
        protected override void OnMouseUp(MouseEventArgs e) { down = false; Invalidate(); base.OnMouseUp(e); }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.Clear(BackColor);
            var r = new RectangleF(0, 0, Width, Height);
            Color fill, text = ForeColor, line = Color.Empty;
            if (accent) { fill = down ? Ui.Mix(Theme.Accent, Color.Black, 0.12f) : hot ? Theme.Accent2 : Theme.Accent; text = Theme.OnAccent; }
            else if (chosen) { fill = Theme.AccentDim; line = Theme.Accent; text = Color.White; }
            else { fill = down ? Theme.Field : hot ? Theme.PanelHot : Theme.Field; line = hot ? Theme.Faint : Theme.FieldLine; }
            if (!Enabled) { fill = Ui.Mix(fill, BackColor, 0.6f); text = Theme.Faint; line = Color.Empty; }
            if (accent && Enabled) { using (var p = Ui.Round(r, Radius)) using (var b = Theme.Sun(r, 0f, hot && !down)) g.FillPath(b, p); }
            else Ui.Fill(g, r, Radius, fill);
            if (!line.IsEmpty) Ui.Edge(g, r, Radius, line, 1f);
            if (Picture != null)
            {
                float k = Math.Min((Width - 20f) / Picture.Width, (Height - 20f) / Picture.Height);
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                g.DrawImage(Picture, (Width - Picture.Width * k) / 2, (Height - Picture.Height * k) / 2, Picture.Width * k, Picture.Height * k);
                return;
            }
            if (!swatch.IsEmpty)
            {
                var s = RectangleF.Inflate(r, -5, -5);
                Ui.Fill(g, s, Math.Max(2, Radius - 4), swatch);
                Ui.Edge(g, s, Math.Max(2, Radius - 4), Color.FromArgb(90, 255, 255, 255), 1f);
                return;
            }
            TextRenderer.DrawText(g, Text, Font, Rectangle.Round(r), text, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.SingleLine | TextFormatFlags.NoPadding | (Mirrored ? TextFormatFlags.RightToLeft : 0));
        }
    }

    // A slider: a thin track with its filled part and a round handle.
    class UiSlider : Control
    {
        int min, max = 100, val;
        bool drag, hot;
        // In a right-to-left window the slider grows to the left.
        public bool Mirrored;
        // The filled part runs from the middle (a turn to either side) instead of from the start.
        public bool Centred;
        public event EventHandler ValueChanged;

        public UiSlider()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            SetStyle(ControlStyles.Selectable, false);
            Cursor = Cursors.Hand;
        }

        public int Minimum { get { return min; } set { min = value; Invalidate(); } }
        public int Maximum { get { return max; } set { max = value; Invalidate(); } }
        public int Value
        {
            get { return val; }
            set
            {
                int v = Math.Max(min, Math.Min(max, value));
                if (v == val) return;
                val = v;
                Invalidate();
                if (ValueChanged != null) ValueChanged(this, EventArgs.Empty);
            }
        }

        float Knob { get { return Math.Max(7f, Height * 0.32f); } }

        void Take(int x)
        {
            float k = Knob, t = (x - k) / Math.Max(1f, Width - 2 * k);
            if (Mirrored) t = 1 - t;
            Value = min + (int)Math.Round(Math.Max(0f, Math.Min(1f, t)) * (max - min));
        }

        protected override void OnEnabledChanged(EventArgs e) { base.OnEnabledChanged(e); Invalidate(); }
        protected override void OnMouseEnter(EventArgs e) { hot = true; Invalidate(); base.OnMouseEnter(e); }
        protected override void OnMouseLeave(EventArgs e) { hot = false; Invalidate(); base.OnMouseLeave(e); }
        protected override void OnMouseDown(MouseEventArgs e) { if (e.Button == MouseButtons.Left) { drag = true; Capture = true; Take(e.X); } base.OnMouseDown(e); }
        protected override void OnMouseMove(MouseEventArgs e) { if (drag) Take(e.X); base.OnMouseMove(e); }
        protected override void OnMouseUp(MouseEventArgs e) { drag = false; Capture = false; base.OnMouseUp(e); }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.Clear(BackColor);
            float k = Knob, y = Height / 2f, t = max > min ? (val - min) / (float)(max - min) : 0;
            if (Mirrored) t = 1 - t;
            float x = k + t * (Width - 2 * k), th = Math.Max(3f, Height * 0.16f);
            var track = new RectangleF(k, y - th / 2, Width - 2 * k, th);
            Ui.Fill(g, track, th / 2, Theme.FieldLine);
            if (Enabled)
            {
                float mid = Width / 2f;
                var done = Centred ? new RectangleF(Math.Min(x, mid), y - th / 2, Math.Abs(x - mid), th)
                    : Mirrored ? new RectangleF(x, y - th / 2, Width - k - x, th) : new RectangleF(k, y - th / 2, x - k, th);
                if (done.Width > 1) Ui.Fill(g, done, th / 2, Theme.Accent);
            }
            float rr = k * (drag || hot ? 1f : 0.86f);
            using (var b = new SolidBrush(Enabled ? Color.White : Theme.Faint)) g.FillEllipse(b, x - rr, y - rr, rr * 2, rr * 2);
            if (Enabled) using (var pen = new Pen(Theme.Accent, Math.Max(1.5f, rr * 0.3f))) g.DrawEllipse(pen, x - rr, y - rr, rr * 2, rr * 2);
        }
    }

    // A tick box with its words beside it.
    class UiCheck : Control
    {
        bool on, hot;
        public bool Mirrored;
        public event EventHandler CheckedChanged;

        public UiCheck()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            SetStyle(ControlStyles.Selectable | ControlStyles.StandardDoubleClick, false);
            Cursor = Cursors.Hand;
            ForeColor = Theme.Text;
        }

        public bool Checked
        {
            get { return on; }
            set { if (on == value) return; on = value; Invalidate(); if (CheckedChanged != null) CheckedChanged(this, EventArgs.Empty); }
        }

        protected override void OnEnabledChanged(EventArgs e) { base.OnEnabledChanged(e); Invalidate(); }
        protected override void OnTextChanged(EventArgs e) { base.OnTextChanged(e); Invalidate(); }
        protected override void OnMouseEnter(EventArgs e) { hot = true; Invalidate(); base.OnMouseEnter(e); }
        protected override void OnMouseLeave(EventArgs e) { hot = false; Invalidate(); base.OnMouseLeave(e); }
        protected override void OnMouseDown(MouseEventArgs e) { if (e.Button == MouseButtons.Left && Enabled) Checked = !Checked; base.OnMouseDown(e); }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.Clear(BackColor);
            float s = Math.Min(Height - 4, Math.Max(14f, Height * 0.72f));
            var box = new RectangleF(Mirrored ? Width - s - 1 : 1, (Height - s) / 2f, s, s);
            Color text = Enabled ? ForeColor : Theme.Faint;
            if (on && Enabled)
            {
                Ui.Fill(g, box, s * 0.28f, Theme.Accent);
                using (var pen = new Pen(Theme.OnAccent, Math.Max(1.6f, s * 0.13f)) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                    g.DrawLines(pen, new[] { new PointF(box.X + s * 0.24f, box.Y + s * 0.52f), new PointF(box.X + s * 0.43f, box.Y + s * 0.70f), new PointF(box.X + s * 0.77f, box.Y + s * 0.32f) });
            }
            else
            {
                Ui.Fill(g, box, s * 0.28f, Theme.Field);
                Ui.Edge(g, box, s * 0.28f, hot && Enabled ? Theme.Faint : Theme.FieldLine, 1.2f);
            }
            int gap = (int)(s + 7);
            var r = Mirrored ? new Rectangle(0, 0, Width - gap, Height) : new Rectangle(gap, 0, Width - gap, Height);
            TextRenderer.DrawText(g, Text, Font, r, text, (Mirrored ? TextFormatFlags.Right | TextFormatFlags.RightToLeft : TextFormatFlags.Left) | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.SingleLine | TextFormatFlags.NoPadding);
        }
    }

    // A panel that draws rounded cards behind its controls: each card is a rectangle and a colour.
    class UiPanel : Panel
    {
        public readonly System.Collections.Generic.List<RectangleF> Cards = new System.Collections.Generic.List<RectangleF>();
        // Rounded boxes for the text fields that sit on the cards.
        public readonly System.Collections.Generic.List<RectangleF> Fields = new System.Collections.Generic.List<RectangleF>();
        public float Radius = 12;
        public Color Card = Theme.Panel;
        public Action<Graphics> Over;

        public UiPanel() { DoubleBuffered = true; ResizeRedraw = true; }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            foreach (var r in Cards)
            {
                Ui.Fill(g, r, Radius, Card);
                Ui.Edge(g, r, Radius, Color.FromArgb(22, 255, 255, 255), 1f);
            }
            foreach (var r in Fields)
            {
                Ui.Fill(g, r, 8, Theme.Field);
                Ui.Edge(g, r, 8, Theme.FieldLine, 1f);
            }
            if (Over != null) Over(g);
        }
    }
}
