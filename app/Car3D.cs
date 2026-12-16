// ManualVI.exe: the car in three dimensions, wearing the livery being made. Drawn with Windows' own 3D
// (WPF), which every Windows has. The view turns around the car; a point of the screen is traced back to
// the place on the livery's sheet it shows, so an item can be put and moved on the car itself.
// Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Media.Media3D;

namespace ManualVI
{
    // Where a ray from the eye met the painted body.
    class CarHit
    {
        public float U, V;                      // the sheet's point there, 0..1
        public float[] At = new float[3];       // the point on the car
        public float[] Normal = { 0, 0, 1 };    // the body's outward direction there
        public float[] Axis = { 1, 0, 0 };      // the car's length, width or height, either way: the one that runs most to the right on the screen there
        public float Scale = 2;                 // metres of the car's surface a sheet's width covers there
    }

    class CarScene
    {
        public readonly Grid Root = new Grid();
        readonly Viewport3D view = new Viewport3D();
        readonly TextBlock hint = new TextBlock();

        // A line of help at the view's foot.
        public void SetHint(string text, bool rightToLeft)
        {
            hint.Text = text ?? "";
            hint.FlowDirection = rightToLeft ? FlowDirection.RightToLeft : FlowDirection.LeftToRight;
        }

        public void ShowHint(bool on) { hint.Visibility = on ? Visibility.Visible : Visibility.Collapsed; }

        // The part of the pane the car is drawn in: room is left at a side for what lies over the pane there.
        // (The line of help keeps clear of it by `hintLeft` and `hintRight`, whatever the car does.)
        public void Inset(double left, double right, double hintLeft, double hintRight)
        {
            view.Margin = new Thickness(left, 0, right, 0);
            hint.Margin = new Thickness(hintLeft + 14, 0, hintRight + 14, 10);
        }

        public FrameworkElement View { get { return view; } }
        readonly PerspectiveCamera camera = new PerspectiveCamera { FieldOfView = 34, NearPlaneDistance = 0.05, FarPlaneDistance = 200 };
        readonly ImageBrush skin = new ImageBrush();
        readonly CarMesh mesh;
        WriteableBitmap sheet;
        readonly DirectionalLight headLight = new DirectionalLight(Color.FromRgb(104, 104, 104), new Vector3D(0, 1, 0));
        Point3D centre;
        readonly double size;

        // The view's width over its height: a narrow view stands further back, so the car still fits.
        public double Aspect = 1.7;

        public double Yaw = 215, Pitch = 16, Zoom = 1;

        public CarScene(CarMesh mesh)
        {
            this.mesh = mesh;
            centre = new Point3D((mesh.Lo[0] + mesh.Hi[0]) / 2, (mesh.Lo[1] + mesh.Hi[1]) / 2, (mesh.Lo[2] + mesh.Hi[2]) / 2);
            double dx = mesh.Hi[0] - mesh.Lo[0], dy = mesh.Hi[1] - mesh.Lo[1], dz = mesh.Hi[2] - mesh.Lo[2];
            size = Math.Sqrt(dx * dx + dy * dy + dz * dz);

            var back = new LinearGradientBrush(Color.FromRgb(46, 42, 66), Color.FromRgb(12, 11, 20), 90);
            back.Freeze();
            Root.Background = back;
            Root.Children.Add(view);
            Root.Children.Add(hint);
            Root.ClipToBounds = true;
            hint.IsHitTestVisible = false;
            hint.Foreground = new SolidColorBrush(Color.FromArgb(200, 206, 202, 224));
            hint.FontFamily = new FontFamily("Segoe UI");
            hint.FontSize = 12.5;
            hint.TextWrapping = TextWrapping.Wrap;
            hint.TextAlignment = TextAlignment.Center;
            hint.HorizontalAlignment = HorizontalAlignment.Center;
            hint.VerticalAlignment = VerticalAlignment.Bottom;
            hint.Margin = new Thickness(14, 0, 14, 10);
            view.Camera = camera;
            RenderOptions.SetEdgeMode(view, EdgeMode.Unspecified);

            skin.ViewportUnits = BrushMappingMode.Absolute;
            skin.Viewport = new Rect(0, 0, 1, 1);
            skin.TileMode = TileMode.Tile;
            skin.Stretch = Stretch.Fill;
            RenderOptions.SetBitmapScalingMode(skin, BitmapScalingMode.Linear);
            RenderOptions.SetCachingHint(skin, CachingHint.Cache);

            var all = new Model3DGroup();
            // Light from the eye's side as well as from above, so the side being worked on is never in the dark.
            all.Children.Add(new AmbientLight(Color.FromRgb(118, 120, 124)));
            all.Children.Add(new DirectionalLight(Color.FromRgb(120, 118, 112), new Vector3D(-0.35, -0.45, -0.82)));
            all.Children.Add(new DirectionalLight(Color.FromRgb(34, 36, 42), new Vector3D(0, 0, 1)));
            all.Children.Add(headLight);

            float ground = Ground();
            centre.Z = (ground + mesh.Hi[2]) / 2;
            all.Children.Add(Shadow(ground));
            var paint = new MaterialGroup();
            paint.Children.Add(new DiffuseMaterial(skin));
            paint.Children.Add(new SpecularMaterial(new SolidColorBrush(Color.FromRgb(120, 120, 120)), 70));
            var trim = new MaterialGroup();
            trim.Children.Add(new DiffuseMaterial(new SolidColorBrush(Color.FromRgb(34, 36, 41))));
            trim.Children.Add(new SpecularMaterial(new SolidColorBrush(Color.FromRgb(46, 46, 48)), 24));
            var lamp = new MaterialGroup();
            lamp.Children.Add(new DiffuseMaterial(new SolidColorBrush(Color.FromRgb(150, 152, 158))));
            lamp.Children.Add(new SpecularMaterial(new SolidColorBrush(Color.FromRgb(200, 200, 200)), 40));
            var glass = new MaterialGroup();
            glass.Children.Add(new DiffuseMaterial(new SolidColorBrush(Color.FromArgb(205, 14, 17, 22))));
            glass.Children.Add(new SpecularMaterial(new SolidColorBrush(Color.FromRgb(170, 180, 190)), 90));
            var tyre = new DiffuseMaterial(new SolidColorBrush(Color.FromRgb(19, 19, 21)));
            var rim = new MaterialGroup();
            rim.Children.Add(new DiffuseMaterial(new SolidColorBrush(Color.FromRgb(118, 122, 130))));
            rim.Children.Add(new SpecularMaterial(new SolidColorBrush(Color.FromRgb(210, 210, 210)), 30));

            // Solid surfaces first; the glass last, so what is behind it is already drawn.
            foreach (int kind in new[] { CarPart.Trim, CarPart.Lamp, CarPart.Body, CarPart.Glass })
                foreach (var p in mesh.Parts)
                {
                    if (p.Kind != kind) continue;
                    Material m = kind == CarPart.Body ? paint : kind == CarPart.Glass ? glass : kind == CarPart.Lamp ? lamp : (Material)trim;
                    var model = new GeometryModel3D(Geometry(p), m);
                    if (kind != CarPart.Body) model.BackMaterial = m;
                    all.Children.Add(model);
                }
            foreach (var w in mesh.Wheels) Wheel(all, w, w[2] - ground, tyre, rim);
            view.Children.Add(new ModelVisual3D { Content = all });
            Aim();
        }

        static MeshGeometry3D Geometry(CarPart p)
        {
            int n = p.P.Length / 3;
            var g = new MeshGeometry3D();
            var pos = new Point3DCollection(n); var nrm = new Vector3DCollection(n); var tex = new PointCollection(n);
            for (int i = 0; i < n; i++)
            {
                pos.Add(new Point3D(p.P[i * 3], p.P[i * 3 + 1], p.P[i * 3 + 2]));
                nrm.Add(new Vector3D(p.N[i * 3], p.N[i * 3 + 1], p.N[i * 3 + 2]));
                tex.Add(new Point(p.T[i * 2], p.T[i * 2 + 1]));
            }
            g.Positions = pos; g.Normals = nrm; g.TextureCoordinates = tex;
            g.TriangleIndices = new Int32Collection(p.I);
            g.Freeze();
            return g;
        }

        // The road's height: under the wheels, their radius measured from the arches over them.
        float Ground()
        {
            if (mesh.Wheels.Count == 0) return mesh.Lo[2];
            double sum = 0;
            foreach (var w in mesh.Wheels) sum += w[2] - WheelRadius(w);
            return (float)(sum / mesh.Wheels.Count);
        }

        float radius = -1;
        float WheelRadius(float[] w)
        {
            if (radius > 0) return radius;
            // The nearest the painted body comes to a wheel's middle, above it, is its arch; the tyre is a little less.
            var near = new List<float>();
            foreach (var wh in mesh.Wheels)
            {
                float best = 9;
                foreach (var p in mesh.Parts)
                {
                    if (p.Kind != CarPart.Body) continue;
                    for (int i = 0; i < p.P.Length; i += 3)
                    {
                        float dz = p.P[i + 2] - wh[2];
                        if (dz < 0.12f || Math.Abs(p.P[i] - wh[0]) > 0.3f) continue;
                        float dy = p.P[i + 1] - wh[1];
                        float d = (float)Math.Sqrt(dy * dy + dz * dz);
                        if (d > 0.27f && d < best) best = d;
                    }
                }
                if (best < 9) near.Add(best);
            }
            near.Sort();
            float arch = near.Count > 0 ? near[near.Count / 2] : 0.42f;
            radius = Math.Max(0.27f, Math.Min(0.52f, arch * 0.87f));
            return radius;
        }

        GeometryModel3D Shadow(float ground)
        {
            double cx = centre.X, cy = centre.Y, hx = (mesh.Hi[0] - mesh.Lo[0]) * 0.95, hy = (mesh.Hi[1] - mesh.Lo[1]) * 0.72, z = ground - 0.004;
            var g = new MeshGeometry3D();
            g.Positions = new Point3DCollection(new[] { new Point3D(cx - hx, cy - hy, z), new Point3D(cx + hx, cy - hy, z), new Point3D(cx + hx, cy + hy, z), new Point3D(cx - hx, cy + hy, z) });
            g.TextureCoordinates = new PointCollection(new[] { new Point(0, 0), new Point(1, 0), new Point(1, 1), new Point(0, 1) });
            g.TriangleIndices = new Int32Collection(new[] { 0, 1, 2, 0, 2, 3 });
            var b = new RadialGradientBrush();
            b.GradientStops.Add(new GradientStop(Color.FromArgb(215, 0, 0, 0), 0));
            b.GradientStops.Add(new GradientStop(Color.FromArgb(190, 0, 0, 0), 0.5));
            b.GradientStops.Add(new GradientStop(Color.FromArgb(0, 0, 0, 0), 1));
            var m = new DiffuseMaterial(b);
            return new GeometryModel3D(g, m) { BackMaterial = m };
        }

        void Wheel(Model3DGroup all, float[] w, float r, Material tyre, Material rim)
        {
            const int n = 40;
            float half = Math.Min(0.14f, r * 0.36f), side = w[0] >= 0 ? 1 : -1;
            // (The wheel's middle is at its hub's face; the tyre lies inward of the body's side.)
            float x0 = w[0] - side * half * 1.2f, x1 = w[0] + side * half * 0.8f;
            var t = new MeshGeometry3D(); var d = new MeshGeometry3D();
            for (int i = 0; i <= n; i++)
            {
                double a = i * 2 * Math.PI / n, c = Math.Cos(a), s = Math.Sin(a);
                t.Positions.Add(new Point3D(x0, w[1] + r * c, w[2] + r * s)); t.Normals.Add(new Vector3D(0, c, s));
                t.Positions.Add(new Point3D(x1, w[1] + r * c, w[2] + r * s)); t.Normals.Add(new Vector3D(0, c, s));
            }
            for (int i = 0; i < n; i++) foreach (int k in new[] { 0, 1, 2, 1, 3, 2 }) t.TriangleIndices.Add(i * 2 + k);
            // The outer face: a ring of tyre, then the rim sunk a little.
            foreach (float x in new[] { x0, x1 })
            {
                int at = t.Positions.Count;
                t.Positions.Add(new Point3D(x, w[1], w[2])); t.Normals.Add(new Vector3D(x == x1 ? side : -side, 0, 0));
                for (int i = 0; i <= n; i++)
                {
                    double a = i * 2 * Math.PI / n;
                    t.Positions.Add(new Point3D(x, w[1] + r * Math.Cos(a), w[2] + r * Math.Sin(a))); t.Normals.Add(new Vector3D(x == x1 ? side : -side, 0, 0));
                }
                for (int i = 0; i < n; i++) { t.TriangleIndices.Add(at); t.TriangleIndices.Add(at + 1 + i); t.TriangleIndices.Add(at + 2 + i); }
            }
            double rr = r * 0.66, xr = x1 + side * 0.004;
            int c0 = d.Positions.Count;
            d.Positions.Add(new Point3D(xr - side * 0.03, w[1], w[2])); d.Normals.Add(new Vector3D(side, 0, 0));
            for (int i = 0; i <= n; i++)
            {
                double a = i * 2 * Math.PI / n;
                d.Positions.Add(new Point3D(xr, w[1] + rr * Math.Cos(a), w[2] + rr * Math.Sin(a))); d.Normals.Add(new Vector3D(side * 0.8, 0.6 * Math.Cos(a), 0.6 * Math.Sin(a)));
            }
            for (int i = 0; i < n; i++) { d.TriangleIndices.Add(c0); d.TriangleIndices.Add(c0 + 1 + i); d.TriangleIndices.Add(c0 + 2 + i); }
            t.Freeze(); d.Freeze();
            all.Children.Add(new GeometryModel3D(t, tyre) { BackMaterial = tyre });
            all.Children.Add(new GeometryModel3D(d, rim) { BackMaterial = rim });
        }

        // ---- The livery's picture ------------------------------------------------------------------------
        // Pixels of 32 bits (blue, green, red, alpha), `side` a row and as many rows.
        public void SetSheet(IntPtr pixels, int side, int stride)
        {
            if (sheet == null || sheet.PixelWidth != side)
            {
                sheet = new WriteableBitmap(side, side, 96, 96, PixelFormats.Bgr32, null);
                skin.ImageSource = sheet;
            }
            sheet.WritePixels(new Int32Rect(0, 0, side, side), pixels, stride * side, stride);
        }

        // ---- The eye -------------------------------------------------------------------------------------
        Vector3D eyeDir, eyeRight, eyeUp;
        Point3D eye;

        public void Aim()
        {
            Pitch = Math.Max(-8, Math.Min(88, Pitch));
            Zoom = Math.Max(0.35, Math.Min(2.6, Zoom));
            double y = Yaw * Math.PI / 180, p = Pitch * Math.PI / 180, dist = size * 1.62 / Zoom * Math.Max(1, 1.55 / Math.Max(0.3, Aspect)) * Math.Max(1, Aspect / 2.0);
            var from = new Vector3D(Math.Sin(y) * Math.Cos(p), Math.Cos(y) * Math.Cos(p), Math.Sin(p));
            eye = centre + from * dist;
            eyeDir = -from;
            eyeRight = Vector3D.CrossProduct(eyeDir, new Vector3D(0, 0, 1));
            if (eyeRight.Length < 1e-6) eyeRight = new Vector3D(1, 0, 0);
            eyeRight.Normalize();
            eyeUp = Vector3D.CrossProduct(eyeRight, eyeDir);
            camera.Position = eye;
            camera.LookDirection = eyeDir;
            camera.UpDirection = new Vector3D(0, 0, 1);
            var light = eyeDir * 0.8 - eyeUp * 0.45 + eyeRight * 0.3;
            light.Normalize();
            headLight.Direction = light;
        }

        // The ray through a point of a view `w` wide and `h` high.
        void Ray(double x, double y, double w, double h, out Vector3D dir)
        {
            // (WPF's field of view is the horizontal one.)
            double t = Math.Tan(camera.FieldOfView * Math.PI / 360);
            double sx = (2 * x / w - 1) * t, sy = (1 - 2 * y / h) * t * h / w;
            dir = eyeDir + eyeRight * sx + eyeUp * sy;
            dir.Normalize();
        }

        // What the body shows at a point of the view; null when the point is off the painted body.
        public CarHit Pick(double x, double y, double w, double h)
        {
            if (w <= 0 || h <= 0) return null;
            Vector3D dir;
            Ray(x, y, w, h, out dir);
            double ox = eye.X, oy = eye.Y, oz = eye.Z, dx = dir.X, dy = dir.Y, dz = dir.Z;
            double best = double.MaxValue, bu = 0, bv = 0;
            CarPart part = null;
            int tri = -1;
            foreach (var p in mesh.Parts)
            {
                float[] P = p.P; int[] I = p.I;
                for (int i = 0; i < I.Length; i += 3)
                {
                    int a = I[i] * 3, b = I[i + 1] * 3, c = I[i + 2] * 3;
                    double e1x = P[b] - P[a], e1y = P[b + 1] - P[a + 1], e1z = P[b + 2] - P[a + 2];
                    double e2x = P[c] - P[a], e2y = P[c + 1] - P[a + 1], e2z = P[c + 2] - P[a + 2];
                    double px = dy * e2z - dz * e2y, py = dz * e2x - dx * e2z, pz = dx * e2y - dy * e2x;
                    double det = e1x * px + e1y * py + e1z * pz;
                    if (det > -1e-12 && det < 1e-12) continue;
                    double inv = 1 / det, tx = ox - P[a], ty = oy - P[a + 1], tz = oz - P[a + 2];
                    double u = (tx * px + ty * py + tz * pz) * inv;
                    if (u < 0 || u > 1) continue;
                    double qx = ty * e1z - tz * e1y, qy = tz * e1x - tx * e1z, qz = tx * e1y - ty * e1x;
                    double v = (dx * qx + dy * qy + dz * qz) * inv;
                    if (v < 0 || u + v > 1) continue;
                    double t = (e2x * qx + e2y * qy + e2z * qz) * inv;
                    if (t > 0.01 && t < best) { best = t; part = p; tri = i; bu = u; bv = v; }
                }
            }
            if (part == null || part.Kind != CarPart.Body || part.Loose) return null;
            return Describe(part, tri, 1 - bu - bv, bu, bv);
        }

        // As Pick, with the outward direction taken from the body around the point too: one small triangle's
        // own lie can be far from that of the panel it is part of.
        public CarHit PickSteady(double x, double y, double w, double h)
        {
            var hit = Pick(x, y, w, h);
            if (hit == null) return null;
            double r = Math.Max(8, w / 60);
            var n = new Vector3D(hit.Normal[0], hit.Normal[1], hit.Normal[2]);
            var sum = n;
            double[][] around = { new[] { r, 0.0 }, new[] { -r, 0.0 }, new[] { 0.0, r }, new[] { 0.0, -r } };
            foreach (var o in around)
            {
                var near = Pick(x + o[0], y + o[1], w, h);
                if (near == null) continue;
                var m = new Vector3D(near.Normal[0], near.Normal[1], near.Normal[2]);
                if (Vector3D.DotProduct(m, n) > 0.5) sum += m;
            }
            sum.Normalize();
            hit.Normal = new[] { (float)sum.X, (float)sum.Y, (float)sum.Z };
            var axis = Snap(sum, eyeRight);
            hit.Axis = new[] { (float)axis.X, (float)axis.Y, (float)axis.Z };
            return hit;
        }

        // The body at a point of the sheet (0..1), as it lies to the eye now; null when no part is painted from there.
        public CarHit At(float u, float v)
        {
            CarPart found = null;
            int tri = -1;
            double best = 2, w0 = 0, w1 = 0, w2 = 0;
            foreach (var p in mesh.Parts)
            {
                if (p.Kind != CarPart.Body || p.Loose) continue;
                float[] T = p.T, P = p.P; int[] I = p.I;
                for (int i = 0; i < I.Length; i += 3)
                {
                    int a = I[i] * 2, b = I[i + 1] * 2, c = I[i + 2] * 2;
                    double d = (T[b + 1] - T[c + 1]) * (T[a] - T[c]) + (T[c] - T[b]) * (T[a + 1] - T[c + 1]);
                    if (d > -1e-14 && d < 1e-14) continue;
                    double l0 = ((T[b + 1] - T[c + 1]) * (u - T[c]) + (T[c] - T[b]) * (v - T[c + 1])) / d;
                    double l1 = ((T[c + 1] - T[a + 1]) * (u - T[c]) + (T[a] - T[c]) * (v - T[c + 1])) / d;
                    double l2 = 1 - l0 - l1;
                    if (l0 < -1e-4 || l1 < -1e-4 || l2 < -1e-4) continue;
                    // Of several parts painted from the same place, the one that faces the eye most.
                    int a3 = I[i] * 3, b3 = I[i + 1] * 3, c3 = I[i + 2] * 3;
                    var n = Vector3D.CrossProduct(new Vector3D(P[b3] - P[a3], P[b3 + 1] - P[a3 + 1], P[b3 + 2] - P[a3 + 2]), new Vector3D(P[c3] - P[a3], P[c3 + 1] - P[a3 + 1], P[c3 + 2] - P[a3 + 2]));
                    if (n.Length < 1e-12) continue;
                    n.Normalize();
                    var nv = new Vector3D(p.N[a3] + p.N[b3] + p.N[c3], p.N[a3 + 1] + p.N[b3 + 1] + p.N[c3 + 1], p.N[a3 + 2] + p.N[b3 + 2] + p.N[c3 + 2]);
                    if (Vector3D.DotProduct(n, nv) < 0) n = -n;
                    double facing = Vector3D.DotProduct(n, eyeDir);
                    if (facing < best) { best = facing; found = p; tri = i; w0 = l0; w1 = l1; w2 = l2; }
                }
            }
            return found == null ? null : Describe(found, tri, w0, w1, w2);
        }

        static readonly Vector3D[] CarAxes = { new Vector3D(1, 0, 0), new Vector3D(-1, 0, 0), new Vector3D(0, 1, 0), new Vector3D(0, -1, 0), new Vector3D(0, 0, 1), new Vector3D(0, 0, -1) };

        public static float[] Snap(float[] n, float[] want)
        {
            var a = Snap(new Vector3D(n[0], n[1], n[2]), new Vector3D(want[0], want[1], want[2]));
            return new[] { (float)a.X, (float)a.Y, (float)a.Z };
        }

        // The car's axis (length, width or height, either way) that, laid on a surface facing `n`, runs most along `want`.
        public static Vector3D Snap(Vector3D n, Vector3D want)
        {
            var flatWant = want - n * Vector3D.DotProduct(want, n);
            if (flatWant.Length < 0.15) flatWant = want;
            flatWant.Normalize();
            Vector3D best = CarAxes[0];
            double score = -2;
            foreach (var axis in CarAxes)
            {
                var flat = axis - n * Vector3D.DotProduct(axis, n);
                if (flat.Length < 0.35) continue;
                flat.Normalize();
                double sc = Vector3D.DotProduct(flat, flatWant);
                if (sc > score) { score = sc; best = axis; }
            }
            return best;
        }

        // A point of a triangle of the body (by its three weights): where it is on the sheet and on the car, and
        // which way the body faces there.
        CarHit Describe(CarPart part, int tri, double wa, double wb, double wc)
        {
            float[] P = part.P, T = part.T, N = part.N; int[] I = part.I;
            int a = I[tri], b = I[tri + 1], c = I[tri + 2];
            var hit = new CarHit();
            hit.U = (float)(wa * T[a * 2] + wb * T[b * 2] + wc * T[c * 2]);
            hit.V = (float)(wa * T[a * 2 + 1] + wb * T[b * 2 + 1] + wc * T[c * 2 + 1]);
            for (int k = 0; k < 3; k++) hit.At[k] = (float)(wa * P[a * 3 + k] + wb * P[b * 3 + k] + wc * P[c * 3 + k]);
            var e1 = new Vector3D(P[b * 3] - P[a * 3], P[b * 3 + 1] - P[a * 3 + 1], P[b * 3 + 2] - P[a * 3 + 2]);
            var e2 = new Vector3D(P[c * 3] - P[a * 3], P[c * 3 + 1] - P[a * 3 + 1], P[c * 3 + 2] - P[a * 3 + 2]);
            // Outward: the points' own smooth normals, or the triangle's own turned their way.
            var n = new Vector3D(wa * N[a * 3] + wb * N[b * 3] + wc * N[c * 3], wa * N[a * 3 + 1] + wb * N[b * 3 + 1] + wc * N[c * 3 + 1], wa * N[a * 3 + 2] + wb * N[b * 3 + 2] + wc * N[c * 3 + 2]);
            var face = Vector3D.CrossProduct(e1, e2);
            if (n.Length < 0.3 && face.Length > 1e-14) { n = face; if (Vector3D.DotProduct(n, eyeDir) > 0) n = -n; }
            if (n.Length < 1e-14) n = -eyeDir;
            n.Normalize();
            hit.Normal = new[] { (float)n.X, (float)n.Y, (float)n.Z };
            var axis = Snap(n, eyeRight);
            hit.Axis = new[] { (float)axis.X, (float)axis.Y, (float)axis.Z };
            double du1 = T[b * 2] - T[a * 2], dv1 = T[b * 2 + 1] - T[a * 2 + 1], du2 = T[c * 2] - T[a * 2], dv2 = T[c * 2 + 1] - T[a * 2 + 1];
            double det = du1 * dv2 - du2 * dv1;
            if (Math.Abs(det) > 1e-14)
            {
                Vector3D tu = (e1 * dv2 - e2 * dv1) / det, tv = (e2 * du1 - e1 * du2) / det;
                hit.Scale = (float)((tu.Length + tv.Length) / 2);
            }
            return hit;
        }

        // A car wearing a sheet, as a picture: for the liveries page's cards.
        public static System.Drawing.Bitmap Picture(CarMesh mesh, IntPtr pixels, int side, int stride, int w, int h, double yaw, double pitch, double zoom)
        {
            var scene = new CarScene(mesh);
            scene.SetSheet(pixels, side, stride);
            scene.Root.Children.Remove(scene.hint);
            scene.Root.Background = Brushes.Transparent;
            scene.Yaw = yaw; scene.Pitch = pitch; scene.Zoom = zoom; scene.Aspect = w / (double)h;
            scene.Aim();
            return scene.Snapshot(w, h);
        }

        // The view as a picture (drawn in software, so it works without a window).
        public System.Drawing.Bitmap Snapshot(int w, int h)
        {
            var host = new Grid { Width = w, Height = h };
            var parent = VisualTreeHelper.GetParent(Root) as Panel;
            if (parent != null) return null;
            host.Children.Add(Root);
            host.Measure(new Size(w, h));
            host.Arrange(new Rect(0, 0, w, h));
            host.UpdateLayout();
            var rt = new RenderTargetBitmap(w, h, 96, 96, PixelFormats.Pbgra32);
            rt.Render(host);
            host.Children.Remove(Root);
            var bmp = new System.Drawing.Bitmap(w, h, System.Drawing.Imaging.PixelFormat.Format32bppPArgb);
            var bits = bmp.LockBits(new System.Drawing.Rectangle(0, 0, w, h), System.Drawing.Imaging.ImageLockMode.WriteOnly, bmp.PixelFormat);
            rt.CopyPixels(new Int32Rect(0, 0, w, h), bits.Scan0, bits.Stride * h, bits.Stride);
            bmp.UnlockBits(bits);
            return bmp;
        }
    }

    // The 3D view as a control of the app's windows. The mouse is told on in the view's own measure.
    class CarPane : System.Windows.Forms.Integration.ElementHost
    {
        public readonly CarScene Scene;
        public Action<double, double, bool, int> Pressed;      // x, y, the left button?, clicks
        public Action<double, double> Moved;
        public Action Released;
        public Action<double, double, int> Wheeled;

        public CarPane(CarScene scene)
        {
            Scene = scene;
            Child = scene.Root;
            var root = scene.Root;
            var view = scene.View;
            root.MouseDown += (s, e) =>
            {
                root.CaptureMouse();
                var p = e.GetPosition(view);
                if (Pressed != null) Pressed(p.X, p.Y, e.ChangedButton == MouseButton.Left, e.ClickCount);
            };
            root.MouseMove += (s, e) => { var p = e.GetPosition(view); if (Moved != null) Moved(p.X, p.Y); };
            root.MouseUp += (s, e) => { root.ReleaseMouseCapture(); if (Released != null) Released(); };
            root.LostMouseCapture += (s, e) => { if (Released != null) Released(); };
            root.MouseWheel += (s, e) => { var p = e.GetPosition(view); if (Wheeled != null) Wheeled(p.X, p.Y, e.Delta); };
            view.SizeChanged += (s, e) => { if (view.ActualHeight > 1) { scene.Aspect = view.ActualWidth / view.ActualHeight; scene.Aim(); } };
        }

        public double ViewWidth { get { return Scene.View.ActualWidth; } }
        public double ViewHeight { get { return Scene.View.ActualHeight; } }
    }
}
