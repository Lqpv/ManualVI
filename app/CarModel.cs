// ManualVI.exe: reads a car's body out of the user's own game files, for the livery editor's 3D view.
// The archive keys are found in the user's own game executable each time; nothing of the game is kept in
// the app, and nothing read is kept.
// Archive format notes: vicerpf docs/FORMAT.md (MIT, Ethan Aldrich). Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.IO.Compression;
using System.Text;

namespace ManualVI
{
    // One piece of the body: points, normals, places on the livery's sheet, triangles.
    class CarPart
    {
        public const int Body = 0, Trim = 1, Glass = 2, Lamp = 3;
        public int Kind;
        public float[] P, N, T;     // 3, 3 and 2 numbers a point
        public int[] I;             // 3 a triangle
        // Body whose place on the sheet means nothing (see CarMesh.Tidy): it shows the sheet, but nothing is laid on it.
        public bool Loose;
        // For a laid model's body (see CarPlan.Unfold): each point's place on the game's sheet (2 numbers), and for
        // each triangle whether it is an inner face, whether it is torn on the game's sheet, and whether it may be.
        public float[] G;
        public bool[] Inner, Rip, Doubt;
    }

    class CarMesh
    {
        public readonly List<CarPart> Parts = new List<CarPart>();
        public readonly float[] Lo = { 1e9f, 1e9f, 1e9f }, Hi = { -1e9f, -1e9f, -1e9f };
        public readonly List<float[]> Wheels = new List<float[]>();     // x, y, z of each wheel's middle
        // A model of Czft's: its places on the sheet were taken from the game car's surface, corner by corner,
        // so some triangles are torn between two pieces of the sheet.
        public bool Laid;

        // The car's body from the game's files; null and the reason when it cannot be read.
        public static CarMesh Load(LiveryCar car, string game, out string error)
        {
            error = null;
            // A car of Czft's: its model is a loose file (a 16-byte head, then the two blocks as they are).
            if (car.Model != null && File.Exists(car.Model))
            {
                try
                {
                    byte[] file = File.ReadAllBytes(car.Model);
                    if (file.Length > 16 && file[0] == 'R' && file[1] == 'S' && file[2] == 'C' && file[3] == '8')
                    {
                        int size = (int)(BitConverter.ToUInt32(file, 8) & 0x7FFFFFF0);
                        var body = new byte[file.Length - 16];
                        Buffer.BlockCopy(file, 16, body, 0, body.Length);
                        if (size > 0 && size <= body.Length)
                        {
                            var own = Fragment.Read(body, size);
                            if (own.Parts.Count > 0) { own.Tidy(); own.Laid = true; CarPlan.Unfold(own); return own; }
                        }
                    }
                }
                catch (Exception ex) { if (car.Donor != null) { error = ex.Message; return null; } }
                if (car.Donor != null) { error = "no model"; return null; }
            }
            if (string.IsNullOrEmpty(game) || !File.Exists(Path.Combine(game, "levels.rpf")) || !File.Exists(Path.Combine(game, "game_scarlett_master.exe"))) { error = "no game files"; return null; }
            try
            {
                int virt;
                byte[] data = GameFiles.Model(game, car.Name, out virt);
                if (data == null) { error = "no model"; return null; }
                var mesh = Fragment.Read(data, virt);
                if (mesh.Parts.Count == 0) { error = "empty model"; return null; }
                mesh.Tidy();
                return mesh;
            }
            catch (Exception ex) { error = ex.Message; return null; }
        }

        public int LooseTriangles;

        // Small fittings (a lock, a bolt) can have a place on the sheet that is no real mapping: a thing a
        // centimetre across spread over a third of the sheet. A sticker laid on one would smear over whatever
        // else is painted there, so they are set apart. They are known by their stretch: far more of the sheet
        // to a square metre than the rest of the body has.
        public void Tidy()
        {
            var all = new List<double>();
            foreach (var part in Parts)
            {
                if (part.Kind != CarPart.Body) continue;
                for (int t = 0; t < part.I.Length; t += 3) { double d = Stretch(part, t); if (d > 0) all.Add(d); }
            }
            if (all.Count < 100) return;
            all.Sort();
            double limit = all[all.Count / 2] * 36;     // six times as fine each way
            foreach (var part in Parts.ToArray())
            {
                if (part.Kind != CarPart.Body) continue;
                var keep = new List<int>(part.I.Length); var loose = new List<int>();
                for (int t = 0; t < part.I.Length; t += 3)
                {
                    var to = Stretch(part, t) > limit ? loose : keep;
                    to.Add(part.I[t]); to.Add(part.I[t + 1]); to.Add(part.I[t + 2]);
                }
                if (loose.Count == 0) continue;
                LooseTriangles += loose.Count / 3;
                // (Its own points only: the part it leaves keeps the rest.)
                var map = new Dictionary<int, int>();
                var P = new List<float>(); var N = new List<float>(); var T = new List<float>();
                for (int i = 0; i < loose.Count; i++)
                {
                    int old = loose[i], now;
                    if (!map.TryGetValue(old, out now))
                    {
                        now = map.Count; map[old] = now;
                        for (int k = 0; k < 3; k++) { P.Add(part.P[old * 3 + k]); N.Add(part.N[old * 3 + k]); }
                        T.Add(part.T[old * 2]); T.Add(part.T[old * 2 + 1]);
                    }
                    loose[i] = now;
                }
                part.I = keep.ToArray();
                Parts.Add(new CarPart { Kind = CarPart.Body, Loose = true, P = P.ToArray(), N = N.ToArray(), T = T.ToArray(), I = loose.ToArray() });
            }
        }

        // How much of the sheet a triangle takes for its size on the car.
        static double Stretch(CarPart part, int t)
        {
            float[] P = part.P, T = part.T;
            int a = part.I[t], b = part.I[t + 1], c = part.I[t + 2];
            double e1x = P[b * 3] - P[a * 3], e1y = P[b * 3 + 1] - P[a * 3 + 1], e1z = P[b * 3 + 2] - P[a * 3 + 2];
            double e2x = P[c * 3] - P[a * 3], e2y = P[c * 3 + 1] - P[a * 3 + 1], e2z = P[c * 3 + 2] - P[a * 3 + 2];
            double cx = e1y * e2z - e1z * e2y, cy = e1z * e2x - e1x * e2z, cz = e1x * e2y - e1y * e2x;
            double area = Math.Sqrt(cx * cx + cy * cy + cz * cz);
            if (area < 1e-12) return 0;
            double onSheet = Math.Abs((T[b * 2] - T[a * 2]) * (T[c * 2 + 1] - T[a * 2 + 1]) - (T[c * 2] - T[a * 2]) * (T[b * 2 + 1] - T[a * 2 + 1]));
            return onSheet / area;
        }
    }

    // A picture laid on the car like a real sticker: it has a place on the body, a direction it is pressed
    // from, and a width in metres. Each point of the body near it takes the picture's colour that falls on it,
    // so the picture runs unbroken over panels that lie apart on the sheet.
    class Decal
    {
        public float[] At = new float[3], N = { 0, 0, 1 }, Right = { 1, 0, 0 };
        public float Metres = 0.8f;
        public bool Flip;
        // The picture and its halvings, each pixel alpha-red-green-blue with the colour already times alpha.
        public int[][] Mip; public int[] MipW, MipH;

        public float Tall { get { return Metres * MipH[0] / MipW[0]; } }

        // Upward on the picture, as seen from outside the car.
        public float[] Up { get { return new[] { N[1] * Right[2] - N[2] * Right[1], N[2] * Right[0] - N[0] * Right[2], N[0] * Right[1] - N[1] * Right[0] }; } }

        public void SetImage(System.Drawing.Bitmap img)
        {
            int w = img.Width, h = img.Height;
            var px = new int[w * h];
            using (var copy = new System.Drawing.Bitmap(w, h, System.Drawing.Imaging.PixelFormat.Format32bppPArgb))
            {
                using (var g = System.Drawing.Graphics.FromImage(copy)) { g.CompositingMode = System.Drawing.Drawing2D.CompositingMode.SourceCopy; g.DrawImage(img, 0, 0, w, h); }
                var bits = copy.LockBits(new System.Drawing.Rectangle(0, 0, w, h), System.Drawing.Imaging.ImageLockMode.ReadOnly, System.Drawing.Imaging.PixelFormat.Format32bppPArgb);
                System.Runtime.InteropServices.Marshal.Copy(bits.Scan0, px, 0, px.Length);
                copy.UnlockBits(bits);
            }
            var mips = new List<int[]> { px }; var ws = new List<int> { w }; var hs = new List<int> { h };
            while (w > 1 || h > 1)
            {
                int nw = Math.Max(1, w / 2), nh = Math.Max(1, h / 2);
                var half = new int[nw * nh];
                for (int y = 0; y < nh; y++)
                    for (int x = 0; x < nw; x++)
                    {
                        int x0 = Math.Min(w - 1, x * 2), x1 = Math.Min(w - 1, x * 2 + 1), y0 = Math.Min(h - 1, y * 2), y1 = Math.Min(h - 1, y * 2 + 1);
                        uint a = (uint)px[y0 * w + x0], b = (uint)px[y0 * w + x1], c = (uint)px[y1 * w + x0], d = (uint)px[y1 * w + x1];
                        uint o = 0;
                        for (int s = 0; s < 32; s += 8) o |= ((((a >> s) & 255) + ((b >> s) & 255) + ((c >> s) & 255) + ((d >> s) & 255) + 2) >> 2) << s;
                        half[y * nw + x] = (int)o;
                    }
                px = half; w = nw; h = nh;
                mips.Add(px); ws.Add(w); hs.Add(h);
            }
            Mip = mips.ToArray(); MipW = ws.ToArray(); MipH = hs.ToArray();
        }

        // Where a point of the car falls on the picture (0..1 across and down), and how far in front of or behind it.
        public void Place(float px, float py, float pz, float[] up, out float x, out float y, out float depth)
        {
            float dx = px - At[0], dy = py - At[1], dz = pz - At[2];
            x = (dx * Right[0] + dy * Right[1] + dz * Right[2]) / Metres + 0.5f;
            if (Flip) x = 1 - x;
            y = 0.5f - (dx * up[0] + dy * up[1] + dz * up[2]) / Tall;
            depth = dx * N[0] + dy * N[1] + dz * N[2];
        }

        // How deep the picture reaches into and out of the body from its own place.
        public float Reach { get { return Math.Max(0.14f, 0.5f * Math.Min(Metres, Tall)); } }
    }

    // Directions in the car's space, as three numbers.
    static class V3
    {
        public static float Dot(float[] a, float[] b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
        public static float[] Cross(float[] a, float[] b) { return new[] { a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0] }; }
        public static float[] Add(float[] a, float[] b, float k) { return new[] { a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k }; }
        public static float Length(float[] a) { return (float)Math.Sqrt(Dot(a, a)); }
        // `d` laid flat on a surface facing `n`, one long; null when `d` stands nearly straight out of it.
        public static float[] Flat(float[] d, float[] n)
        {
            var f = Add(d, n, -Dot(d, n));
            float l = Length(f);
            return l < 0.3f ? null : new[] { f[0] / l, f[1] / l, f[2] / l };
        }
        // `a` turned about `n` by `degrees`, clockwise for one who looks at the surface from outside.
        public static float[] Turn(float[] a, float[] n, float degrees)
        {
            double t = degrees * Math.PI / 180;
            float c = (float)Math.Cos(t), s = (float)Math.Sin(t);
            var side = Cross(n, a);
            return new[] { a[0] * c - side[0] * s, a[1] * c - side[1] * s, a[2] * c - side[2] * s };
        }
    }

    // The car's plan on the sheet: the edges of the body's pieces and its sharp folds as thin hard lines of one
    // colour, with the main faces named. A drawing aid for paint programs: written over an exported sheet,
    // and taken off again when the sheet comes back (the lines' places are known, so what is under them is
    // made up from beside them).
    static class CarPlan
    {
        public static readonly System.Drawing.Color Ink = System.Drawing.Color.FromArgb(255, 255, 0, 255);
        // Faces that meet at more than this fold are drawn apart (the cosine of the angle between them).
        const float Fold = 0.80f;

        class Side { public int Tri, Count; public bool Folded, Hidden; public float U0, V0, U1, V1; }

        // The plan as a picture, w x h: clear, the lines and names in Ink. names: left, right, front, rear,
        // roof, bonnet, boot (null: no names).
        public static System.Drawing.Bitmap Draw(CarMesh mesh, int w, int h, string[] names)
        {
            var uv = new List<float>();         // six numbers a triangle
            var face = new List<float>();       // its normal (3), its size on the car, its middle on the car (3)
            // (For a laid model: each corner's place on the car, as a number. Its triangles are neighbours where
            // they meet on the car: on the sheet their corners do not quite meet.)
            var at = new List<int>();
            var hidden = new List<bool>();
            var places = new Dictionary<long, int>();
            foreach (var part in mesh.Parts)
            {
                if (part.Kind != CarPart.Body || part.Loose) continue;
                float[] P = part.P, T = part.T; int[] I = part.I;
                for (int t = 0; t < I.Length; t += 3)
                {
                    int a = I[t], b = I[t + 1], c = I[t + 2];
                    float ua = T[a * 2], va = T[a * 2 + 1], ub = T[b * 2], vb = T[b * 2 + 1], uc = T[c * 2], vc = T[c * 2 + 1];
                    if (Out(ua) || Out(va) || Out(ub) || Out(vb) || Out(uc) || Out(vc)) continue;
                    float on = (ub - ua) * (vc - va) - (uc - ua) * (vb - va);
                    if (on > -1e-9f && on < 1e-9f) continue;
                    // (An inner face stays in the count, unseen: the side it shares with an outer face is no edge.)
                    hidden.Add(mesh.Laid && part.Inner != null && part.Inner[t / 3]);
                    float x1 = P[b * 3] - P[a * 3], y1 = P[b * 3 + 1] - P[a * 3 + 1], z1 = P[b * 3 + 2] - P[a * 3 + 2];
                    float x2 = P[c * 3] - P[a * 3], y2 = P[c * 3 + 1] - P[a * 3 + 1], z2 = P[c * 3 + 2] - P[a * 3 + 2];
                    float nx = y1 * z2 - z1 * y2, ny = z1 * x2 - x1 * z2, nz = x1 * y2 - y1 * x2;
                    float len = (float)Math.Sqrt(nx * nx + ny * ny + nz * nz);
                    if (len < 1e-12f) continue;
                    // (Turned the way the sheet sees it: a mirrored piece of the sheet has its corners the other way round.)
                    float turn = on < 0 ? -1 : 1;
                    uv.AddRange(new[] { ua, va, ub, vb, uc, vc });
                    if (mesh.Laid) foreach (int v in new[] { a, b, c }) at.Add(Place(places, P[v * 3], P[v * 3 + 1], P[v * 3 + 2]));
                    face.AddRange(new[] { nx / len, ny / len, nz / len, len / 2 * turn, (P[a * 3] + P[b * 3] + P[c * 3]) / 3, (P[a * 3 + 1] + P[b * 3 + 1] + P[c * 3 + 1]) / 3, (P[a * 3 + 2] + P[b * 3 + 2] + P[c * 3 + 2]) / 3 });
                }
            }
            int count = uv.Count / 6;
            // Triangles that share a side on the sheet are one piece.
            var root = new int[count];
            for (int i = 0; i < count; i++) root[i] = i;
            var sides = new Dictionary<long, Side>();
            var apart = new List<Side>();
            for (int t = 0; t < count; t++)
                for (int e = 0; e < 3; e++)
                {
                    float u0 = uv[t * 6 + e * 2], v0 = uv[t * 6 + e * 2 + 1], u1 = uv[t * 6 + (e + 1) % 3 * 2], v1 = uv[t * 6 + (e + 1) % 3 * 2 + 1];
                    long p0 = mesh.Laid ? at[t * 3 + e] : Spot(u0, v0), p1 = mesh.Laid ? at[t * 3 + (e + 1) % 3] : Spot(u1, v1);
                    if (p0 == p1) continue;
                    long key = p0 < p1 ? p0 << 28 | p1 : p1 << 28 | p0;
                    Side s;
                    if (!sides.TryGetValue(key, out s)) { sides[key] = new Side { Tri = t, Count = 1, Hidden = hidden[t], U0 = u0, V0 = v0, U1 = u1, V1 = v1 }; continue; }
                    s.Count++;
                    if (hidden[t]) continue;
                    if (s.Hidden) { s.Hidden = false; s.Tri = t; s.U0 = u0; s.V0 = v0; s.U1 = u1; s.V1 = v1; continue; }
                    int o = s.Tri;
                    if (face[t * 7] * face[o * 7] + face[t * 7 + 1] * face[o * 7 + 1] + face[t * 7 + 2] * face[o * 7 + 2] < Fold) s.Folded = true;
                    if (mesh.Laid)
                    {
                        // Neighbours on the car that sit apart on the sheet: the side is an edge of both pieces.
                        float near = 0.004f;
                        bool same = Math.Abs(s.U0 - u0) + Math.Abs(s.V0 - v0) + Math.Abs(s.U1 - u1) + Math.Abs(s.V1 - v1) < near
                                 || Math.Abs(s.U0 - u1) + Math.Abs(s.V0 - v1) + Math.Abs(s.U1 - u0) + Math.Abs(s.V1 - v0) < near;
                        if (!same) { s.Folded = true; apart.Add(new Side { U0 = u0, V0 = v0, U1 = u1, V1 = v1, Count = 1 }); continue; }
                    }
                    int ra = Find(root, t), rb = Find(root, o);
                    if (ra != rb) root[ra] = rb;
                }

            var bmp = new System.Drawing.Bitmap(w, h, System.Drawing.Imaging.PixelFormat.Format32bppArgb);
            using (var g = System.Drawing.Graphics.FromImage(bmp))
            using (var pen = new System.Drawing.Pen(Ink, 1f))
            using (var ink = new System.Drawing.SolidBrush(Ink))
            {
                g.Clear(System.Drawing.Color.Transparent);
                g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.None;
                g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.SingleBitPerPixelGridFit;
                foreach (var s in sides.Values.Concat(apart))
                    if (!s.Hidden && (s.Count == 1 || s.Folded)) g.DrawLine(pen, (int)(s.U0 * w), (int)(s.V0 * h), (int)(s.U1 * w), (int)(s.V1 * h));
                if (names != null)
                {
                    // Each piece's size and middle on the sheet, and the way it faces on the car.
                    var sum = new Dictionary<int, double[]>();
                    for (int t = 0; t < count; t++)
                    {
                        if (hidden[t]) continue;
                        int r = Find(root, t);
                        double[] v;
                        if (!sum.TryGetValue(r, out v)) sum[r] = v = new double[10];
                        double on = Math.Abs((uv[t * 6 + 2] - uv[t * 6]) * (uv[t * 6 + 5] - uv[t * 6 + 1]) - (uv[t * 6 + 4] - uv[t * 6]) * (uv[t * 6 + 3] - uv[t * 6 + 1])) / 2;
                        double size = Math.Abs(face[t * 7 + 3]), turn = face[t * 7 + 3] < 0 ? -1 : 1;
                        v[0] += on;
                        v[1] += on * (uv[t * 6] + uv[t * 6 + 2] + uv[t * 6 + 4]) / 3;
                        v[2] += on * (uv[t * 6 + 1] + uv[t * 6 + 3] + uv[t * 6 + 5]) / 3;
                        v[3] += size * turn * face[t * 7]; v[4] += size * turn * face[t * 7 + 1]; v[5] += size * turn * face[t * 7 + 2];
                        v[6] += size; v[7] += size * face[t * 7 + 4]; v[8] += size * face[t * 7 + 5]; v[9] += size * face[t * 7 + 6];
                    }
                    double midY = (mesh.Lo[1] + mesh.Hi[1]) / 2, tall = mesh.Hi[2] - mesh.Lo[2];
                    using (var font = Theme.Make(Math.Max(11f, 30f * w / 2048), 1))
                    using (var centre = new System.Drawing.StringFormat { Alignment = System.Drawing.StringAlignment.Center, LineAlignment = System.Drawing.StringAlignment.Center })
                        foreach (var v in sum.Values)
                        {
                            // (Only the large pieces: a name does not fit on a strip.)
                            if (v[0] < 0.01 || v[6] <= 0) continue;
                            double nx = v[3], ny = v[4], nz = v[5], len = Math.Sqrt(nx * nx + ny * ny + nz * nz);
                            if (len < 1e-9) continue;
                            // (The normals as counted here may all point inward: the car's middle tells.)
                            double cx = v[7] / v[6], cy = v[8] / v[6], cz = v[9] / v[6];
                            nx /= len; ny /= len; nz /= len;
                            string name;
                            if (Math.Abs(nz) >= Math.Abs(nx) && Math.Abs(nz) >= Math.Abs(ny))
                            {
                                if (cz < mesh.Lo[2] + tall * 0.35) continue;      // the underside
                                name = cz > mesh.Lo[2] + tall * 0.8 ? names[4] : cy > midY ? names[5] : names[6];
                            }
                            else if (Math.Abs(nx) >= Math.Abs(ny)) name = cx < (mesh.Lo[0] + mesh.Hi[0]) / 2 ? names[0] : names[1];
                            else name = cy > midY ? names[2] : names[3];
                            g.DrawString(name, font, ink, (float)(v[1] / v[0] * w), (float)(v[2] / v[0] * h), centre);
                        }
                }
            }
            return bmp;
        }

        // In the lines' colour, or near it.
        static bool Inked(int p) { return (p >> 24 & 255) >= 16 && (p >> 16 & 255) >= 200 && (p & 255) >= 200 && (p >> 8 & 255) <= 90; }
        static bool Out(float v) { return v < -0.001f || v > 1.001f; }

        // For each triangle of the body (in the parts' order): true when more of the body lies right over it, on
        // its outer side: an engine cover under the bonnet, a door's inner skin. The sheet shows the outer skin.
        static bool[] Cover(CarMesh mesh, out float sign)
        {
            const float Step = 0.2f, Reach = 0.45f;
            var tri = new List<float>();        // nine numbers a triangle
            foreach (var part in mesh.Parts)
            {
                if (part.Kind != CarPart.Body || part.Loose) continue;
                for (int t = 0; t + 2 < part.I.Length; t += 3)
                    for (int e = 0; e < 3; e++) { int v = part.I[t + e]; tri.Add(part.P[v * 3]); tri.Add(part.P[v * 3 + 1]); tri.Add(part.P[v * 3 + 2]); }
            }
            // (Then the rest of the car, which can lie over the body too: trim, lamps, the loose pieces.)
            int body = tri.Count / 9;
            foreach (var part in mesh.Parts)
            {
                if (part.Kind == CarPart.Body && !part.Loose || part.Kind == CarPart.Glass) continue;
                for (int t = 0; t + 2 < part.I.Length; t += 3)
                    for (int e = 0; e < 3; e++) { int v = part.I[t + e]; tri.Add(part.P[v * 3]); tri.Add(part.P[v * 3 + 1]); tri.Add(part.P[v * 3 + 2]); }
            }
            int n = tri.Count / 9;
            var res = new bool[body];
            sign = 1;
            if (body == 0) return res;
            float[] lo = { 1e9f, 1e9f, 1e9f }, hi = { -1e9f, -1e9f, -1e9f };
            for (int i = 0; i < tri.Count; i++) { int k = i % 3; if (tri[i] < lo[k]) lo[k] = tri[i]; if (tri[i] > hi[k]) hi[k] = tri[i]; }
            int[] dim = new int[3];
            for (int k = 0; k < 3; k++) dim[k] = Math.Max(1, Math.Min(64, (int)((hi[k] - lo[k]) / Step) + 1));
            var box = new Dictionary<int, List<int>>();
            var norm = new float[n * 3]; var mid = new float[n * 3];
            double outward = 0;
            float cx = (lo[0] + hi[0]) / 2, cy = (lo[1] + hi[1]) / 2, cz = (lo[2] + hi[2]) / 2;
            for (int t = 0; t < n; t++)
            {
                int o = t * 9;
                float x1 = tri[o + 3] - tri[o], y1 = tri[o + 4] - tri[o + 1], z1 = tri[o + 5] - tri[o + 2];
                float x2 = tri[o + 6] - tri[o], y2 = tri[o + 7] - tri[o + 1], z2 = tri[o + 8] - tri[o + 2];
                float nx = y1 * z2 - z1 * y2, ny = z1 * x2 - x1 * z2, nz = x1 * y2 - y1 * x2;
                float len = (float)Math.Sqrt(nx * nx + ny * ny + nz * nz);
                mid[t * 3] = (tri[o] + tri[o + 3] + tri[o + 6]) / 3; mid[t * 3 + 1] = (tri[o + 1] + tri[o + 4] + tri[o + 7]) / 3; mid[t * 3 + 2] = (tri[o + 2] + tri[o + 5] + tri[o + 8]) / 3;
                if (len < 1e-12f) continue;
                norm[t * 3] = nx / len; norm[t * 3 + 1] = ny / len; norm[t * 3 + 2] = nz / len;
                if (t < body) outward += nx * (mid[t * 3] - cx) + ny * (mid[t * 3 + 1] - cy) + nz * (mid[t * 3 + 2] - cz);
                int[] a = new int[3], b = new int[3];
                for (int k = 0; k < 3; k++)
                {
                    float mn = Math.Min(tri[o + k], Math.Min(tri[o + 3 + k], tri[o + 6 + k])), mx = Math.Max(tri[o + k], Math.Max(tri[o + 3 + k], tri[o + 6 + k]));
                    a[k] = Math.Max(0, Math.Min(dim[k] - 1, (int)((mn - lo[k]) / Step))); b[k] = Math.Max(0, Math.Min(dim[k] - 1, (int)((mx - lo[k]) / Step)));
                }
                for (int x = a[0]; x <= b[0]; x++) for (int y = a[1]; y <= b[1]; y++) for (int z = a[2]; z <= b[2]; z++)
                {
                    int key = (x * 64 + y) * 64 + z; List<int> l;
                    if (!box.TryGetValue(key, out l)) box[key] = l = new List<int>();
                    l.Add(t);
                }
            }
            sign = outward < 0 ? -1 : 1;
            var seen = new HashSet<int>();
            for (int t = 0; t < body; t++)
            {
                float dx = norm[t * 3] * sign, dy = norm[t * 3 + 1] * sign, dz = norm[t * 3 + 2] * sign;
                if (dx == 0 && dy == 0 && dz == 0) continue;
                // (From three centimetres out: a badge or a strip lying on the skin is no cover.)
                float ox = mid[t * 3] + dx * 0.03f, oy = mid[t * 3 + 1] + dy * 0.03f, oz = mid[t * 3 + 2] + dz * 0.03f;
                seen.Clear();
                for (float d = 0; d <= Reach + Step && !res[t]; d += Step / 2)
                {
                    int x = (int)((ox + dx * d - lo[0]) / Step), y = (int)((oy + dy * d - lo[1]) / Step), z = (int)((oz + dz * d - lo[2]) / Step);
                    if (x < 0 || y < 0 || z < 0 || x >= dim[0] || y >= dim[1] || z >= dim[2]) continue;
                    int key = (x * 64 + y) * 64 + z; List<int> l;
                    if (!seen.Add(key) || !box.TryGetValue(key, out l)) continue;
                    foreach (int u in l)
                    {
                        if (u == t) continue;
                        float h = Hit(tri, u * 9, ox, oy, oz, dx, dy, dz);
                        if (h > 0 && h < Reach) { res[t] = true; break; }
                    }
                }
            }
            return res;
        }

        // Where a ray meets a triangle (its distance; -1: it does not).
        static float Hit(List<float> p, int o, float ox, float oy, float oz, float dx, float dy, float dz)
        {
            float e1x = p[o + 3] - p[o], e1y = p[o + 4] - p[o + 1], e1z = p[o + 5] - p[o + 2];
            float e2x = p[o + 6] - p[o], e2y = p[o + 7] - p[o + 1], e2z = p[o + 8] - p[o + 2];
            float px = dy * e2z - dz * e2y, py = dz * e2x - dx * e2z, pz = dx * e2y - dy * e2x;
            float det = e1x * px + e1y * py + e1z * pz;
            if (det > -1e-9f && det < 1e-9f) return -1;
            float inv = 1 / det, tx = ox - p[o], ty = oy - p[o + 1], tz = oz - p[o + 2];
            float u = (tx * px + ty * py + tz * pz) * inv;
            if (u < 0 || u > 1) return -1;
            float qx = ty * e1z - tz * e1y, qy = tz * e1x - tx * e1z, qz = tx * e1y - ty * e1x;
            float v = (dx * qx + dy * qy + dz * qz) * inv;
            if (v < 0 || u + v > 1) return -1;
            return (e2x * qx + e2y * qy + e2z * qz) * inv;
        }

        // ---- A laid model's own sheet -------------------------------------------------------------------------
        // A model of Czft's wears the game car's sheet, so on that sheet it has the game car's shape. Here it gets
        // a sheet of its own to be drawn on: the car seen from the front and the rear (top row), then from the
        // right, from above and from the left, all at one scale. The places on the game's sheet are kept (G) for
        // carrying a finished design over (ToGame).
        const int Top = 0, Bottom = 1, Left = 2, Right = 3, Front = 4, Rear = 5;

        public static void Unfold(CarMesh mesh)
        {
            float sign;
            bool[] covered = Cover(mesh, out sign);
            // On the game's sheet: how long a metre of the car usually is, and which way round the triangles of
            // each part of the sheet mostly go (the ones the other way are inner faces).
            var all = new List<double>();
            float[] lo = { 1e9f, 1e9f, 1e9f }, hi = { -1e9f, -1e9f, -1e9f };
            foreach (var part in mesh.Parts)
            {
                if (part.Kind != CarPart.Body || part.Loose) continue;
                for (int t = 0; t + 2 < part.I.Length; t += 3)
                    for (int e = 0; e < 3; e++)
                    {
                        int a = part.I[t + e], b = part.I[t + (e + 1) % 3];
                        all.Add(Stretch(part.P, a, b, part.T[a * 2], part.T[a * 2 + 1], part.T[b * 2], part.T[b * 2 + 1]));
                        for (int k = 0; k < 3; k++) { float p = part.P[a * 3 + k]; if (p < lo[k]) lo[k] = p; if (p > hi[k]) hi[k] = p; }
                    }
            }
            if (all.Count == 0) return;
            all.Sort();
            double usual = all[all.Count / 2];
            var way = new double[Cells * Cells];
            foreach (var part in mesh.Parts)
            {
                if (part.Kind != CarPart.Body || part.Loose) continue;
                float[] P = part.P, T = part.T; int[] I = part.I;
                for (int t = 0; t + 2 < I.Length; t += 3)
                {
                    int a = I[t], b = I[t + 1], c = I[t + 2];
                    float ua = T[a * 2], va = T[a * 2 + 1], ub = T[b * 2], vb = T[b * 2 + 1], uc = T[c * 2], vc = T[c * 2 + 1];
                    if (Out(ua) || Out(va) || Out(ub) || Out(vb) || Out(uc) || Out(vc) || Torn(P, a, b, c, ua, va, ub, vb, uc, vc, usual)) continue;
                    way[Cell((ua + ub + uc) / 3, (va + vb + vc) / 3)] += (ub - ua) * (vc - va) - (uc - ua) * (vb - va);
                }
            }
            // The own sheet's measures (metres, then the scale that fits them in the square).
            float L = hi[1] - lo[1], W = hi[0] - lo[0], H = hi[2] - lo[2];
            if (L < 0.5f || W < 0.3f || H < 0.3f) return;
            const float gap = 0.08f;
            float wide = Math.Max(L, 2 * W + gap) + 2 * gap, tall = 3 * H + W + 5 * gap;
            float side = Math.Max(wide, tall), k1 = 1f / side;
            float oy = (side - tall) / 2, xl = (side - L) / 2, xf = (side - (2 * W + gap)) / 2;
            float yFront = oy + gap, yRight = yFront + H + gap, yTop = yRight + H + gap, yLeft = yTop + W + gap;
            float midX = (lo[0] + hi[0]) / 2, midY = (lo[1] + hi[1]) / 2;
            int seq = 0;
            foreach (var part in mesh.Parts)
            {
                if (part.Kind != CarPart.Body || part.Loose) continue;
                float[] P = part.P, N = part.N, T = part.T; int[] I = part.I;
                int nt = I.Length / 3;
                var view = new int[nt]; var norm = new float[nt * 3];
                var edges = new Dictionary<long, int[]>();
                var places = new Dictionary<long, int>();
                for (int t = 0; t < nt; t++)
                {
                    int a = I[t * 3], b = I[t * 3 + 1], c = I[t * 3 + 2];
                    float x1 = P[b * 3] - P[a * 3], y1 = P[b * 3 + 1] - P[a * 3 + 1], z1 = P[b * 3 + 2] - P[a * 3 + 2];
                    float x2 = P[c * 3] - P[a * 3], y2 = P[c * 3 + 1] - P[a * 3 + 1], z2 = P[c * 3 + 2] - P[a * 3 + 2];
                    float nx = (y1 * z2 - z1 * y2) * sign, ny = (z1 * x2 - x1 * z2) * sign, nz = (x1 * y2 - y1 * x2) * sign;
                    float len = (float)Math.Sqrt(nx * nx + ny * ny + nz * nz);
                    if (len > 1e-12f) { nx /= len; ny /= len; nz /= len; }
                    norm[t * 3] = nx; norm[t * 3 + 1] = ny; norm[t * 3 + 2] = nz;
                    view[t] = Facing(nx, ny, nz);
                    for (int e = 0; e < 3; e++)
                    {
                        int v0 = I[t * 3 + e], v1 = I[t * 3 + (e + 1) % 3];
                        long p0 = Place(places, P[v0 * 3], P[v0 * 3 + 1], P[v0 * 3 + 2]), p1 = Place(places, P[v1 * 3], P[v1 * 3 + 1], P[v1 * 3 + 2]);
                        if (p0 == p1) continue;
                        long key = p0 < p1 ? p0 << 28 | p1 : p1 << 28 | p0;
                        int[] two;
                        if (!edges.TryGetValue(key, out two)) edges[key] = new[] { t, -1 };
                        else if (two[1] < 0) two[1] = t;
                    }
                }
                // A triangle on a rounded corner goes with its neighbours, so the views meet along clean lines.
                var next = new List<int>[nt];
                foreach (var two in edges.Values)
                {
                    if (two[1] < 0) continue;
                    (next[two[0]] ?? (next[two[0]] = new List<int>())).Add(two[1]);
                    (next[two[1]] ?? (next[two[1]] = new List<int>())).Add(two[0]);
                }
                for (int pass = 0; pass < 3; pass++)
                {
                    var was = (int[])view.Clone();
                    for (int t = 0; t < nt; t++)
                    {
                        if (next[t] == null || Along(was[t], norm, t) > 0.85f) continue;
                        var votes = new int[6];
                        foreach (int o in next[t]) votes[was[o]]++;
                        int best = was[t];
                        for (int v = 0; v < 6; v++) if (votes[v] > votes[best]) best = v;
                        if (best != was[t] && votes[best] >= 2 && Along(best, norm, t) > 0.3f) view[t] = best;
                    }
                }
                var inner = new bool[nt]; var rip = new bool[nt]; var doubt = new bool[nt];
                var index = new Dictionary<long, int>();
                var p2 = new List<float>(); var n2 = new List<float>(); var t2 = new List<float>(); var g2 = new List<float>();
                var i2 = new int[I.Length];
                for (int t = 0; t < nt; t++, seq++)
                {
                    int a = I[t * 3], b = I[t * 3 + 1], c = I[t * 3 + 2];
                    float ua = T[a * 2], va = T[a * 2 + 1], ub = T[b * 2], vb = T[b * 2 + 1], uc = T[c * 2], vc = T[c * 2 + 1];
                    float on = (ub - ua) * (vc - va) - (uc - ua) * (vb - va);
                    // (A large flat face, a bonnet's, may lie on a part of the game's sheet drawn larger than most: only a
                    // face stretched far beyond that counts as torn. The ones between are carried over first, under the rest.)
                    rip[t] = Out(ua) || Out(va) || Out(ub) || Out(vb) || Out(uc) || Out(vc) || Torn(P, a, b, c, ua, va, ub, vb, uc, vc, usual, 9, 7);
                    doubt[t] = !rip[t] && Torn(P, a, b, c, ua, va, ub, vb, uc, vc, usual);
                    float cx = (P[a * 3] + P[b * 3] + P[c * 3]) / 3, cy = (P[a * 3 + 1] + P[b * 3 + 1] + P[c * 3 + 1]) / 3;
                    int v = view[t];
                    inner[t] = seq < covered.Length && covered[seq] || v == Bottom
                        || !rip[t] && Around(way, (ua + ub + uc) / 3, (va + vb + vc) / 3) * on < 0
                        || v == Left && cx > midX + W * 0.15f || v == Right && cx < midX - W * 0.15f
                        || v == Front && cy < midY || v == Rear && cy > midY;
                    for (int e = 0; e < 3; e++)
                    {
                        int old = I[t * 3 + e];
                        long key = (long)old * 8 + v;
                        int now;
                        if (!index.TryGetValue(key, out now))
                        {
                            index[key] = now = p2.Count / 3;
                            float x = P[old * 3], y = P[old * 3 + 1], z = P[old * 3 + 2], pu, pv;
                            switch (v)
                            {
                                case Top: pu = xl + hi[1] - y; pv = yTop + hi[0] - x; break;
                                case Left: pu = xl + hi[1] - y; pv = yLeft + hi[2] - z; break;
                                case Right: pu = xl + y - lo[1]; pv = yRight + hi[2] - z; break;
                                case Front: pu = xf + hi[0] - x; pv = yFront + hi[2] - z; break;
                                case Rear: pu = xf + W + gap + x - lo[0]; pv = yFront + hi[2] - z; break;
                                default: pu = side - 0.001f; pv = side - 0.001f; break;
                            }
                            p2.Add(x); p2.Add(y); p2.Add(z);
                            n2.Add(N[old * 3]); n2.Add(N[old * 3 + 1]); n2.Add(N[old * 3 + 2]);
                            t2.Add(pu * k1); t2.Add(pv * k1);
                            g2.Add(T[old * 2]); g2.Add(T[old * 2 + 1]);
                        }
                        i2[t * 3 + e] = now;
                    }
                }
                part.P = p2.ToArray(); part.N = n2.ToArray(); part.T = t2.ToArray(); part.G = g2.ToArray(); part.I = i2;
                part.Inner = inner; part.Rip = rip; part.Doubt = doubt;
            }
        }

        // The side of the car a face looks to.
        static int Facing(float nx, float ny, float nz)
        {
            float ax = Math.Abs(nx), ay = Math.Abs(ny), az = Math.Abs(nz);
            if (az >= ax && az >= ay) return nz > 0 ? Top : Bottom;
            if (ax >= ay) return nx < 0 ? Left : Right;
            return ny > 0 ? Front : Rear;
        }

        // How much a triangle's face looks the way of a view (1: straight at it).
        static float Along(int view, float[] norm, int t)
        {
            switch (view)
            {
                case Top: return norm[t * 3 + 2];
                case Bottom: return -norm[t * 3 + 2];
                case Left: return -norm[t * 3];
                case Right: return norm[t * 3];
                case Front: return norm[t * 3 + 1];
                default: return -norm[t * 3 + 1];
            }
        }

        // A design drawn on a laid model's own sheet, as the picture the game wears (side: its size): each outer
        // triangle of the body carries its piece of the design to its place on the game's sheet. Where nothing
        // lands the picture is clear, or with `ground` the colour of the design's corner. back: the other way, a picture
        // made for the game's sheet (a livery saved before the own sheet came) as a design on the own sheet.
        public static System.Drawing.Bitmap ToGame(CarMesh mesh, System.Drawing.Bitmap own, int side, bool ground, bool back = false)
        {
            int n = own.Width, m = own.Height;
            var src = new int[n * m];
            var d = own.LockBits(new System.Drawing.Rectangle(0, 0, n, m), System.Drawing.Imaging.ImageLockMode.ReadOnly, System.Drawing.Imaging.PixelFormat.Format32bppPArgb);
            try { for (int y = 0; y < m; y++) System.Runtime.InteropServices.Marshal.Copy(d.Scan0 + y * d.Stride, src, y * n, n); }
            finally { own.UnlockBits(d); }
            var dst = new int[side * side];
            var done = new bool[side * side];
            // (A design with no clear part has a ground: that is what the uncovered places get.)
            int fill = ground && (src[0] >> 24 & 255) == 255 ? src[0] : 0;
            if (fill != 0) for (int i = 0; i < dst.Length; i++) dst[i] = fill;
            for (int pass = 0; pass < 2; pass++)
            foreach (var part in mesh.Parts)
            {
                if (part.Kind != CarPart.Body || part.Loose || part.G == null) continue;
                float[] T = back ? part.G : part.T, G = back ? part.T : part.G; int[] I = part.I;
                for (int t = 0; t + 2 < I.Length; t += 3)
                {
                    if (part.Inner[t / 3] || part.Rip[t / 3] || part.Doubt[t / 3] != (pass == 0)) continue;
                    int a = I[t], b = I[t + 1], c = I[t + 2];
                    float ax = G[a * 2] * side - 0.5f, ay = G[a * 2 + 1] * side - 0.5f, bx = G[b * 2] * side - 0.5f, by = G[b * 2 + 1] * side - 0.5f, cx = G[c * 2] * side - 0.5f, cy = G[c * 2 + 1] * side - 0.5f;
                    float area = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay);
                    if (area > -1e-6f && area < 1e-6f) continue;
                    float turn = area < 0 ? -1 : 1;
                    // (Half a pixel over each side, so no line of pixels is left between two triangles.)
                    float la = 0.5f * (float)Math.Sqrt((cx - bx) * (cx - bx) + (cy - by) * (cy - by)), lb = 0.5f * (float)Math.Sqrt((ax - cx) * (ax - cx) + (ay - cy) * (ay - cy)), lc = 0.5f * (float)Math.Sqrt((bx - ax) * (bx - ax) + (by - ay) * (by - ay));
                    int x0 = Math.Max(0, (int)Math.Floor(Math.Min(ax, Math.Min(bx, cx)) - 1)), x1 = Math.Min(side - 1, (int)Math.Ceiling(Math.Max(ax, Math.Max(bx, cx)) + 1));
                    int y0 = Math.Max(0, (int)Math.Floor(Math.Min(ay, Math.Min(by, cy)) - 1)), y1 = Math.Min(side - 1, (int)Math.Ceiling(Math.Max(ay, Math.Max(by, cy)) + 1));
                    for (int y = y0; y <= y1; y++)
                        for (int x = x0; x <= x1; x++)
                        {
                            float wa = ((bx - x) * (cy - y) - (cx - x) * (by - y)) * turn, wb = ((cx - x) * (ay - y) - (ax - x) * (cy - y)) * turn, wc = ((ax - x) * (by - y) - (bx - x) * (ay - y)) * turn;
                            if (wa < -la || wb < -lb || wc < -lc) continue;
                            bool within = wa >= 0 && wb >= 0 && wc >= 0;
                            int i = y * side + x;
                            if (done[i] && (!within || pass == 0)) continue;
                            float sum = wa + wb + wc;
                            float u = (wa * T[a * 2] + wb * T[b * 2] + wc * T[c * 2]) / sum * n - 0.5f, v = (wa * T[a * 2 + 1] + wb * T[b * 2 + 1] + wc * T[c * 2 + 1]) / sum * m - 0.5f;
                            dst[i] = Sample(src, n, m, u, v);
                            if (within && pass == 1) done[i] = true;
                        }
                }
            }
            var res = new System.Drawing.Bitmap(side, side, System.Drawing.Imaging.PixelFormat.Format32bppPArgb);
            var o = res.LockBits(new System.Drawing.Rectangle(0, 0, side, side), System.Drawing.Imaging.ImageLockMode.WriteOnly, System.Drawing.Imaging.PixelFormat.Format32bppPArgb);
            try { for (int y = 0; y < side; y++) System.Runtime.InteropServices.Marshal.Copy(dst, y * side, o.Scan0 + y * o.Stride, side); }
            finally { res.UnlockBits(o); }
            return res;
        }

        // A pixel of a picture between its four nearest (colours already weighed by their cover).
        static int Sample(int[] px, int w, int h, float u, float v)
        {
            if (u < 0) u = 0; if (v < 0) v = 0; if (u > w - 1) u = w - 1; if (v > h - 1) v = h - 1;
            int x = (int)u, y = (int)v, x1 = Math.Min(w - 1, x + 1), y1 = Math.Min(h - 1, y + 1);
            float fx = u - x, fy = v - y;
            int p00 = px[y * w + x], p10 = px[y * w + x1], p01 = px[y1 * w + x], p11 = px[y1 * w + x1];
            int res = 0;
            for (int s = 0; s < 32; s += 8)
            {
                float top = (p00 >> s & 255) * (1 - fx) + (p10 >> s & 255) * fx, low = (p01 >> s & 255) * (1 - fx) + (p11 >> s & 255) * fx;
                res |= (int)(top * (1 - fy) + low * fy + 0.5f) << s;
            }
            return res;
        }

        const int Cells = 48;
        static int Cell(float u, float v)
        {
            int x = Math.Max(0, Math.Min(Cells - 1, (int)(u * Cells))), y = Math.Max(0, Math.Min(Cells - 1, (int)(v * Cells)));
            return y * Cells + x;
        }

        // The sum of a cell of the sheet and the eight around it.
        static double Around(double[] way, float u, float v)
        {
            int c = Cell(u, v), x = c % Cells, y = c / Cells;
            double sum = 0;
            for (int j = Math.Max(0, y - 1); j <= Math.Min(Cells - 1, y + 1); j++)
                for (int i = Math.Max(0, x - 1); i <= Math.Min(Cells - 1, x + 1); i++) sum += way[j * Cells + i];
            return sum;
        }

        // A number for a place on the car (to the millimetre).
        static int Place(Dictionary<long, int> places, float x, float y, float z)
        {
            long key = ((long)Math.Round(x * 1000) + (1 << 20)) << 42 | ((long)Math.Round(y * 1000) + (1 << 20)) << 21 | ((long)Math.Round(z * 1000) + (1 << 20));
            int n;
            if (!places.TryGetValue(key, out n)) places[key] = n = places.Count;
            return n;
        }

        // A triangle whose corners sit on different pieces of the sheet: a side far longer on the sheet than
        // the car's sides usually are, or sides that do not keep their proportions.
        static bool Torn(float[] P, int a, int b, int c, float ua, float va, float ub, float vb, float uc, float vc, double usual, double far = 3, double skew = 3)
        {
            double r0 = Stretch(P, a, b, ua, va, ub, vb), r1 = Stretch(P, b, c, ub, vb, uc, vc), r2 = Stretch(P, c, a, uc, vc, ua, va);
            double hi = Math.Max(r0, Math.Max(r1, r2)), lo = Math.Min(r0, Math.Min(r1, r2));
            return hi > usual * far || hi > lo * skew + 1e-4;
        }

        // Sheet length over car length (metres) of a side.
        static double Stretch(float[] P, int a, int b, float ua, float va, float ub, float vb)
        {
            double x = P[b * 3] - P[a * 3], y = P[b * 3 + 1] - P[a * 3 + 1], z = P[b * 3 + 2] - P[a * 3 + 2];
            double on = Math.Sqrt((ub - ua) * (ub - ua) + (vb - va) * (vb - va));
            return on / Math.Max(1e-4, Math.Sqrt(x * x + y * y + z * z));
        }
        static long Spot(float u, float v) { return (long)Math.Round(u * 8192) << 14 | (long)Math.Round(v * 8192); }
        static int Find(int[] root, int i) { while (root[i] != i) { root[i] = root[root[i]]; i = root[i]; } return i; }

        // Where the plans' lines are (any of the plans given), a byte a pixel; wide: and the pixels around them
        // (for a picture that was made larger or smaller since).
        public static bool[] Lines(IList<System.Drawing.Bitmap> plans, int w, int h, bool wide)
        {
            var on = new bool[w * h];
            var px = new int[w * h];
            foreach (var plan in plans)
            {
                var d = plan.LockBits(new System.Drawing.Rectangle(0, 0, w, h), System.Drawing.Imaging.ImageLockMode.ReadOnly, System.Drawing.Imaging.PixelFormat.Format32bppArgb);
                System.Runtime.InteropServices.Marshal.Copy(d.Scan0, px, 0, px.Length);
                plan.UnlockBits(d);
                for (int i = 0; i < px.Length; i++) if ((px[i] >> 24) != 0) on[i] = true;
            }
            if (!wide) return on;
            // (Two pixels each way: a line made larger and smaller again is a soft band.)
            var more = new bool[w * h];
            for (int y = 0; y < h; y++)
                for (int x = 0; x < w; x++)
                {
                    if (!on[y * w + x]) continue;
                    for (int dy = -2; dy <= 2; dy++)
                        for (int dx = -2; dx <= 2; dx++)
                        {
                            int qx = x + dx, qy = y + dy;
                            if (qx >= 0 && qy >= 0 && qx < w && qy < h) more[qy * w + qx] = true;
                        }
                }
            return more;
        }

        // Takes the plan off a picture (px: a pixel an int, alpha first, not multiplied). False when the
        // picture has no plan on it (it is left as it is). A pixel on a line is kept when it looks like one
        // beside the line (something was painted over the line there); else it becomes what is beside it.
        // soft: the picture was made larger or smaller since, so the lines have soft edges in their colour
        // (in a picture kept at its size, that colour beside a line is the user's own paint).
        public static bool Strip(int[] px, int w, int h, bool[] lines, bool soft)
        {
            int all = 0, inked = 0;
            for (int i = 0; i < px.Length; i++)
            {
                if (!lines[i]) continue;
                all++;
                int p = px[i];
                if (Inked(p)) inked++;
            }
            if (all == 0 || inked * 50L < all) return false;
            var was = (int[])px.Clone();
            const int Near = 22;
            for (int y = 0; y < h; y++)
                for (int x = 0; x < w; x++)
                {
                    int i = y * w + x;
                    if (!lines[i]) continue;
                    int p = was[i], pa = p >> 24 & 255, pr = (p >> 16 & 255) * pa / 255, pg = (p >> 8 & 255) * pa / 255, pb = (p & 255) * pa / 255;
                    bool like = false, found = false;
                    long sa = 0, sr = 0, sg = 0, sb = 0, n = 0;
                    for (int r = 1; r <= 12 && !found; r++)
                    {
                        for (int qy = Math.Max(0, y - r); qy <= Math.Min(h - 1, y + r); qy++)
                            for (int qx = Math.Max(0, x - r); qx <= Math.Min(w - 1, x + r); qx++)
                            {
                                // (Only the ring: the rings inside had nothing.)
                                if (Math.Max(Math.Abs(qx - x), Math.Abs(qy - y)) != r) continue;
                                int j = qy * w + qx;
                                // (A pixel in the lines' colour beside a line is the line's own soft edge: it tells nothing.)
                                if (lines[j] || (soft && Inked(was[j]))) continue;
                                int q = was[j], qa = q >> 24 & 255, qr = (q >> 16 & 255) * qa / 255, qg = (q >> 8 & 255) * qa / 255, qb = (q & 255) * qa / 255;
                                if (Math.Abs(qa - pa) <= Near && Math.Abs(qr - pr) <= Near && Math.Abs(qg - pg) <= Near && Math.Abs(qb - pb) <= Near) like = true;
                                sa += qa; sr += qr; sg += qg; sb += qb; n++;
                            }
                        found = n > 0;
                    }
                    // (Lines close together leave nothing between them to go by: a pixel still in their colour goes.)
                    if (!found) { if (Inked(p)) px[i] = 0; continue; }
                    if (like) continue;
                    int a = (int)(sa / n);
                    px[i] = a == 0 ? 0 : a << 24 | (int)Math.Min(255, sr * 255 / sa) << 16 | (int)Math.Min(255, sg * 255 / sa) << 8 | (int)Math.Min(255, sb * 255 / sa);
                }
            return true;
        }
    }

    static class CarPaint
    {
        [ThreadStatic] static float[] sx, sy, sd;

        static int stamps;

        // Lays a decal on the sheet `px` (`n` a side, alpha-red-green-blue): every triangle of the painted body
        // that the decal reaches is filled, on the sheet, with the part of the picture that falls on it.
        // frame: instead of the picture, its outline (for showing which item is chosen).
        // stamp: as large as the sheet; it notes the pixels this laying has filled, so each is filled once.
        // The laying goes twice over the body: first each triangle's own pixels, then a few pixels past its
        // edges where nothing was filled. That rim keeps the game from showing a hairline of the colour beneath
        // along the edge of a panel, where it mixes neighbouring pixels of the sheet.
        public static void Lay(CarMesh mesh, int[] px, int[] stamp, int n, Decal d, bool frame)
        {
            float[] up = d.Up;
            float reach = d.Reach, tall = d.Tall;
            int iw = d.MipW[0], ih = d.MipH[0];
            int id = ++stamps;
            if (id == 0) { Array.Clear(stamp, 0, stamp.Length); id = ++stamps; }
            for (int pass = 0; pass < 2; pass++)
            {
            float rim = pass == 0 ? 0.02f : Math.Max(1.5f, n * 3f / 2048);
            foreach (var part in mesh.Parts)
            {
                if (part.Kind != CarPart.Body || part.Loose) continue;
                float[] P = part.P, T = part.T, N = part.N; int[] I = part.I;
                int count = P.Length / 3;
                if (sx == null || sx.Length < count) { sx = new float[count]; sy = new float[count]; sd = new float[count]; }
                float[] X = sx, Y = sy, D = sd;
                for (int i = 0; i < count; i++) d.Place(P[i * 3], P[i * 3 + 1], P[i * 3 + 2], up, out X[i], out Y[i], out D[i]);
                for (int t = 0; t < I.Length; t += 3)
                {
                    int a = I[t], b = I[t + 1], c = I[t + 2];
                    float xa = X[a], xb = X[b], xc = X[c], ya = Y[a], yb = Y[b], yc = Y[c];
                    if ((xa < 0 && xb < 0 && xc < 0) || (xa > 1 && xb > 1 && xc > 1) || (ya < 0 && yb < 0 && yc < 0) || (ya > 1 && yb > 1 && yc > 1)) continue;
                    float da = D[a], db = D[b], dc = D[c];
                    if ((da > reach && db > reach && dc > reach) || (da < -reach && db < -reach && dc < -reach)) continue;
                    // Only what faces the way the decal is pressed from.
                    float facing = (N[a * 3] + N[b * 3] + N[c * 3]) * d.N[0] + (N[a * 3 + 1] + N[b * 3 + 1] + N[c * 3 + 1]) * d.N[1] + (N[a * 3 + 2] + N[b * 3 + 2] + N[c * 3 + 2]) * d.N[2];
                    if (facing < 0.36f) continue;
                    // The triangle on the sheet, in pixels (a pixel's middle is at its number plus a half).
                    float ua = T[a * 2] * n - 0.5f, va = T[a * 2 + 1] * n - 0.5f, ub = T[b * 2] * n - 0.5f, vb = T[b * 2 + 1] * n - 0.5f, uc = T[c * 2] * n - 0.5f, vc = T[c * 2 + 1] * n - 0.5f;
                    float area = (ub - ua) * (vc - va) - (uc - ua) * (vb - va);
                    if (area > -1e-7f && area < 1e-7f) continue;
                    float inv = 1 / area;
                    float l0 = (float)Math.Sqrt((uc - ub) * (uc - ub) + (vc - vb) * (vc - vb)), l1 = (float)Math.Sqrt((ua - uc) * (ua - uc) + (va - vc) * (va - vc)), l2 = (float)Math.Sqrt((ub - ua) * (ub - ua) + (vb - va) * (vb - va));
                    float abs = Math.Abs(inv), t0 = -rim * l0 * abs, t1 = -rim * l1 * abs, t2 = -rim * l2 * abs;
                    int minX = Math.Max(0, (int)Math.Floor(Math.Min(ua, Math.Min(ub, uc)) - rim)), maxX = Math.Min(n - 1, (int)Math.Ceiling(Math.Max(ua, Math.Max(ub, uc)) + rim));
                    int minY = Math.Max(0, (int)Math.Floor(Math.Min(va, Math.Min(vb, vc)) - rim)), maxY = Math.Min(n - 1, (int)Math.Ceiling(Math.Max(va, Math.Max(vb, vc)) + rim));
                    if (minX > maxX || minY > maxY) continue;
                    // Which halving of the picture: about one of its pixels to one of the sheet's.
                    float gx = (Math.Abs((xb - xa) * (vc - va) - (xc - xa) * (vb - va)) + Math.Abs((xc - xa) * (ub - ua) - (xb - xa) * (uc - ua))) * abs * iw;
                    float gy = (Math.Abs((yb - ya) * (vc - va) - (yc - ya) * (vb - va)) + Math.Abs((yc - ya) * (ub - ua) - (yb - ya) * (uc - ua))) * abs * ih;
                    float g = Math.Max(gx, gy) * 0.75f;
                    int level = 0;
                    while (g > 1.5f && level < d.Mip.Length - 1) { g /= 2; level++; }
                    int[] src = d.Mip[level]; int sw = d.MipW[level], sh = d.MipH[level];
                    // The outline is drawn a few of the sheet's pixels thick, wherever it lies.
                    float bx = Math.Max(0.012f / d.Metres, 1.6f * gx / iw), by = Math.Max(0.012f / tall, 1.6f * gy / ih);
                    for (int py = minY; py <= maxY; py++)
                    {
                        int row = py * n;
                        for (int qx = minX; qx <= maxX; qx++)
                        {
                            float w0 = ((ub - qx) * (vc - py) - (uc - qx) * (vb - py)) * inv;
                            float w1 = ((uc - qx) * (va - py) - (ua - qx) * (vc - py)) * inv;
                            float w2 = 1 - w0 - w1;
                            if (w0 < t0 || w1 < t1 || w2 < t2) continue;
                            float x = w0 * xa + w1 * xb + w2 * xc, y = w0 * ya + w1 * yb + w2 * yc;
                            if (x < 0 || x > 1 || y < 0 || y > 1) continue;
                            float dep = w0 * da + w1 * db + w2 * dc;
                            if (dep > reach || dep < -reach) continue;
                            if (stamp[row + qx] == id) continue;
                            stamp[row + qx] = id;
                            if (frame)
                            {
                                if (x > bx && x < 1 - bx && y > by && y < 1 - by) continue;
                                bool dash = (((int)(x * d.Metres / 0.05f) + (int)(y * tall / 0.05f)) & 1) == 0;
                                px[row + qx] = dash ? unchecked((int)0xFFFF7A1A) : unchecked((int)0xFF1C1208);
                                continue;
                            }
                            // The picture's colour there: four neighbours mixed; past its edge it is clear.
                            float fx = x * sw - 0.5f, fy = y * sh - 0.5f;
                            int x0 = (int)Math.Floor(fx), y0 = (int)Math.Floor(fy);
                            int ax = (int)((fx - x0) * 256), ay = (int)((fy - y0) * 256);
                            uint c00 = Tap(src, sw, sh, x0, y0), c10 = Tap(src, sw, sh, x0 + 1, y0), c01 = Tap(src, sw, sh, x0, y0 + 1), c11 = Tap(src, sw, sh, x0 + 1, y0 + 1);
                            uint o = 0;
                            for (int s = 0; s < 32; s += 8)
                            {
                                uint top = ((c00 >> s) & 255) * (uint)(256 - ax) + ((c10 >> s) & 255) * (uint)ax;
                                uint bot = ((c01 >> s) & 255) * (uint)(256 - ax) + ((c11 >> s) & 255) * (uint)ax;
                                o |= ((top * (uint)(256 - ay) + bot * (uint)ay) >> 16) << s;
                            }
                            uint alpha = o >> 24;
                            if (alpha == 0) continue;
                            uint dst = (uint)px[row + qx], keep = 255 - alpha;
                            uint r = ((o >> 16) & 255) + ((dst >> 16) & 255) * keep / 255, gg = ((o >> 8) & 255) + ((dst >> 8) & 255) * keep / 255, bl = (o & 255) + (dst & 255) * keep / 255;
                            // (The sheet may be clear under the sticker: its own cover is kept too.)
                            uint cover = alpha + (dst >> 24) * keep / 255;
                            px[row + qx] = unchecked((int)(Math.Min(255u, cover) << 24 | Math.Min(255u, r) << 16 | Math.Min(255u, gg) << 8 | Math.Min(255u, bl)));
                        }
                    }
                }
            }
            }
        }

        static uint Tap(int[] src, int w, int h, int x, int y)
        {
            return x < 0 || y < 0 || x >= w || y >= h ? 0u : (uint)src[y * w + x];
        }

        // Whether a point of the car, facing `n`, lies under a decal.
        public static bool Under(Decal d, float[] at, float[] n)
        {
            float x, y, depth;
            d.Place(at[0], at[1], at[2], d.Up, out x, out y, out depth);
            return x >= 0 && x <= 1 && y >= 0 && y <= 1 && Math.Abs(depth) <= d.Reach && n[0] * d.N[0] + n[1] * d.N[1] + n[2] * d.N[2] > 0.1f;
        }
    }

    // A car's model file (a fragment), decoded: its virtual block, then its physical block. A pointer is
    // 0x50000000 + an offset into the first, or 0x60000000 + an offset into the second.
    static class Fragment
    {
        const uint Glass = 0xfa9cc069, Lens = 0x389206d1, LampInner = 0x03b27476, Glow = 0x29648098;

        class Res
        {
            public byte[] D; public int Virt;
            public int Off(ulong p)
            {
                if (p >= 0x50000000 && p < 0x50000000UL + (ulong)Virt) return (int)(p - 0x50000000);
                if (p >= 0x60000000 && p < 0x60000000UL + (ulong)(D.Length - Virt)) return Virt + (int)(p - 0x60000000);
                return -1;
            }
            public int Ptr(int o) { return o < 0 || o + 8 > D.Length ? -1 : Off(BitConverter.ToUInt64(D, o)); }
            public int U16(int o) { return BitConverter.ToUInt16(D, o); }
            public uint U32(int o) { return BitConverter.ToUInt32(D, o); }
            public float F(int o) { return BitConverter.ToSingle(D, o); }
        }

        static void Need(bool ok, string what) { if (!ok) throw new InvalidDataException("model: " + what); }

        public static CarMesh Read(byte[] data, int virt)
        {
            var r = new Res { D = data, Virt = virt };
            var mesh = new CarMesh();
            int dr = r.Ptr(0x18);
            Need(dr >= 0, "no drawable");
            int sg = r.Ptr(dr + 0x10), sp = sg >= 0 ? r.Ptr(sg + 0x10) : -1;
            int lp = r.Ptr(dr + 0x50);
            Need(lp >= 0, "no detail level");
            int mp = r.Ptr(lp), models = r.U16(lp + 8);
            var body = new Builder(CarPart.Body);
            var trim = new Builder(CarPart.Trim);
            var glass = new Builder(CarPart.Glass);
            var lamp = new Builder(CarPart.Lamp);
            for (int i = 0; i < models; i++)
            {
                int m = r.Ptr(mp + i * 8);
                if (m < 0) continue;
                int gp = r.Ptr(m + 8), gn = r.U16(m + 0x10), sh = r.Ptr(m + 0x20);
                for (int k = 0; k < gn; k++)
                {
                    int g = r.Ptr(gp + k * 8);
                    if (g < 0) continue;
                    uint hash = 0;
                    if (sp >= 0 && sh >= 0) { int s = r.Ptr(sp + r.U16(sh + k * 2) * 8); if (s >= 0) hash = r.U32(s); }
                    try { Geometry(r, g, hash, body, trim, glass, lamp); } catch (InvalidDataException) { }
                }
            }
            foreach (var b in new[] { body, trim, glass, lamp }) b.Finish(mesh);
            foreach (var p in mesh.Parts)
                for (int i = 0; i < p.P.Length; i++)
                {
                    int a = i % 3;
                    if (p.P[i] < mesh.Lo[a]) mesh.Lo[a] = p.P[i];
                    if (p.P[i] > mesh.Hi[a]) mesh.Hi[a] = p.P[i];
                }
            Wheels(r, dr, mesh);
            return mesh;
        }

        // Points gathered for one kind of surface; split into pieces of at most 60,000 points.
        class Builder
        {
            readonly int kind;
            List<float> p = new List<float>(), n = new List<float>(), t = new List<float>();
            List<int> ix = new List<int>();
            readonly List<CarPart> done = new List<CarPart>();
            public Builder(int kind) { this.kind = kind; }

            public int Count { get { return p.Count / 3; } }
            public int Add(float x, float y, float z, float nx, float ny, float nz, float u, float v)
            {
                p.Add(x); p.Add(y); p.Add(z); n.Add(nx); n.Add(ny); n.Add(nz); t.Add(u); t.Add(v);
                return p.Count / 3 - 1;
            }
            public void Tri(int a, int b, int c) { ix.Add(a); ix.Add(b); ix.Add(c); }
            public void Cut()
            {
                if (ix.Count > 0) done.Add(new CarPart { Kind = kind, P = p.ToArray(), N = n.ToArray(), T = t.ToArray(), I = ix.ToArray() });
                p = new List<float>(); n = new List<float>(); t = new List<float>(); ix = new List<int>();
            }
            public void Finish(CarMesh m) { Cut(); m.Parts.AddRange(done); }
        }

        static readonly int[][] Axes = { new[] { 2, 1, 0 }, new[] { 2, 0, 1 }, new[] { 0, 1, 2 } };

        static void Geometry(Res r, int o, uint hash, Builder body, Builder trim, Builder glass, Builder lamp)
        {
            byte[] d = r.D;
            int vb = r.Ptr(o + 8);
            Need(vb >= 0, "no vertex buffer");
            int vdata = r.Ptr(vb + 0x18), vlen = (int)r.U32(vb + 8) * (r.U16(vb + 0xC) & 0xFFF);
            int decl = r.Ptr(vb + 0x40);
            Need(vdata >= 0 && decl >= 0 && vdata + vlen <= d.Length, "bad vertex buffer");
            // 52 slots: offsets, then sizes at +0xD0 and formats at +0x104.
            var off = new int[52]; var size = new int[52]; var fmt = new int[52];
            var order = new List<int>();
            for (int s = 0; s < 52; s++)
            {
                fmt[s] = d[decl + 0x104 + s];
                if (fmt[s] == 0) continue;
                off[s] = (int)r.U32(decl + s * 4); size[s] = d[decl + 0xD0 + s];
                order.Add(s);
            }
            Need(fmt[0] != 0 && size[0] > 0, "no positions");
            order.Sort((a, b) => off[a].CompareTo(off[b]));
            int count = int.MaxValue;
            for (int i = 0; i < order.Count; i++)
            {
                int s = order[i], end = i + 1 < order.Count ? off[order[i + 1]] : vlen;
                if (size[s] > 0) count = Math.Min(count, (end - off[s]) / size[s]);
            }
            Need(count > 0 && count < 4000000, "no points");

            var px = new float[count * 3];
            if (size[0] == 8 && fmt[0] == 0x10)
            {
                float o0 = r.F(vdata + 0x60), o1 = r.F(vdata + 0x64), o2 = r.F(vdata + 0x68);
                uint mode = r.U32(vdata + 0x6C);
                float s0 = r.F(vdata + 0x70), s1 = r.F(vdata + 0x74), s2 = r.F(vdata + 0x78);
                Need(mode < 3, "position layout");
                int[] ax = Axes[mode];
                for (int i = 0; i < count; i++)
                {
                    ulong w = BitConverter.ToUInt64(d, vdata + off[0] + i * 8);
                    px[i * 3 + ax[0]] = ((w >> 8) & 0xFFFFFF) * s0 + o0;
                    px[i * 3 + ax[1]] = ((((w >> 32) & 0xFFFF) << 8) | (w & 0xFF)) * s1 + o1;
                    px[i * 3 + ax[2]] = (w >> 48) * s2 + o2;
                }
            }
            else if (size[0] == 12 && fmt[0] == 6) Buffer.BlockCopy(d, vdata + off[0], px, 0, count * 12);
            else Need(false, "position format");

            float[] nx = null;
            if (fmt[4] == 0x29 && size[4] == 4)
            {
                nx = new float[count * 3];
                for (int i = 0; i < count; i++)
                {
                    uint w = r.U32(vdata + off[4] + i * 4);
                    float x, y;
                    if ((w >> 31) != 0) { x = (w & 1023) / 1023f * 2 - 1; y = ((w >> 10) & 1023) / 1023f * 2 - 1; }
                    else { x = (w & 255) / 255f * 2 - 1; y = ((w >> 8) & 255) / 255f * 2 - 1; }
                    float z = 1 - Math.Abs(x) - Math.Abs(y);
                    if (z < 0) { x += (x >= 0 ? 1 : -1) * z; y += (y >= 0 ? 1 : -1) * z; }
                    float l = (float)Math.Sqrt(x * x + y * y + z * z);
                    if (l < 1e-6f) l = 1;
                    nx[i * 3] = x / l; nx[i * 3 + 1] = y / l; nx[i * 3 + 2] = z / l;
                }
            }

            // The livery's own coordinates are slot 30.
            float[] uv = null;
            if (fmt[30] != 0 && (size[30] == 4 || size[30] == 8))
            {
                uv = new float[count * 2];
                if (size[30] == 4) for (int i = 0; i < count * 2; i++) uv[i] = BitConverter.ToInt16(d, vdata + off[30] + i * 2) / 8192f;
                else Buffer.BlockCopy(d, vdata + off[30], uv, 0, count * 8);
            }

            // Triangles: meshlets of up to 128 points, each triangle three 7-bit numbers into its meshlet's list.
            int ml = r.Ptr(o + 0x40), mlBuf = ml >= 0 ? r.Ptr(ml) : -1, md = mlBuf >= 0 ? r.Ptr(mlBuf + 0x18) : -1;
            Need(md >= 0, "no triangles");
            int mcount = r.U16(md), ntri = (int)r.U32(md + 4), nref = (int)r.U32(md + 8);
            int triAt = md + 12 + mcount * 16, refAt = triAt + ntri * 4;
            Need(refAt + nref * 2 <= d.Length, "bad triangles");
            var first = new int[mcount];
            int run = 0;
            for (int k = 0; k < mcount; k++) { first[k] = run; run += (r.U16(md + 12 + k * 16) & 0x7F) + 1; }
            if (run != nref) for (int k = 0; k < mcount; k++) first[k] = r.U16(md + 12 + k * 16 + 4);

            Builder plain = hash == Glass ? glass : hash == Lens || hash == LampInner || hash == Glow ? lamp : trim;
            bool mayWear = plain == trim && uv != null;
            var inBody = new Dictionary<int, int>();
            var inPlain = new Dictionary<int, int>();
            if (body.Count + count > 60000) body.Cut();
            if (plain.Count + count > 60000) plain.Cut();
            var v = new int[3];
            for (int i = 0; i < ntri; i++)
            {
                uint w = r.U32(triAt + i * 4);
                int k = (int)(w >> 21);
                if (k >= mcount) continue;
                bool ok = true;
                for (int c = 0; c < 3; c++)
                {
                    int at = first[k] + (int)((w >> (7 * c)) & 0x7F);
                    if (at >= nref) { ok = false; break; }
                    v[c] = r.U16(refAt + at * 2);
                    if (v[c] >= count) { ok = false; break; }
                }
                if (!ok) continue;
                bool wears = mayWear && Wears(uv, v[0], v[1], v[2]);
                var into = wears ? body : plain;
                var seen = wears ? inBody : inPlain;
                for (int c = 0; c < 3; c++)
                {
                    int have;
                    if (!seen.TryGetValue(v[c], out have))
                    {
                        int q = v[c];
                        have = into.Add(px[q * 3], px[q * 3 + 1], px[q * 3 + 2],
                            nx != null ? nx[q * 3] : 0, nx != null ? nx[q * 3 + 1] : 0, nx != null ? nx[q * 3 + 2] : 1,
                            wears ? uv[q * 2] : 0, wears ? uv[q * 2 + 1] : 0);
                        seen[q] = have;
                    }
                    v[c] = have;
                }
                into.Tri(v[0], v[1], v[2]);
            }
        }

        // A triangle wears the livery when its three corners lie on the sheet and span some of it.
        static bool Wears(float[] uv, int a, int b, int c)
        {
            float au = uv[a * 2], av = uv[a * 2 + 1], bu = uv[b * 2], bv = uv[b * 2 + 1], cu = uv[c * 2], cv = uv[c * 2 + 1];
            const float lo = -0.002f, hi = 1.002f;
            if (au < lo || au > hi || av < lo || av > hi || bu < lo || bu > hi || bv < lo || bv > hi || cu < lo || cu > hi || cv < lo || cv > hi) return false;
            float area = Math.Abs((bu - au) * (cv - av) - (cu - au) * (bv - av));
            return area > 1e-9f;
        }

        // The wheels' middles, from the skeleton: each bone's place is its parents' turned and added up.
        static void Wheels(Res r, int dr, CarMesh mesh)
        {
            int sk = r.Ptr(dr + 0x18);
            if (sk < 0) return;
            int n = r.U16(sk + 0x6C), bp = r.Ptr(sk + 0x28);
            if (bp < 0 || n <= 0 || n > 2000) return;
            var pos = new float[n][]; var rot = new float[n][];
            for (int i = 0; i < n; i++)
            {
                int b = bp + i * 0x50;
                var q = new[] { r.F(b), r.F(b + 4), r.F(b + 8), r.F(b + 12) };
                var t = new[] { r.F(b + 0x10), r.F(b + 0x14), r.F(b + 0x18) };
                int parent = BitConverter.ToInt16(r.D, b + 0x46);
                if (parent >= 0 && parent < i)
                {
                    var rt = Turn(rot[parent], t);
                    pos[i] = new[] { pos[parent][0] + rt[0], pos[parent][1] + rt[1], pos[parent][2] + rt[2] };
                    rot[i] = Mul(rot[parent], q);
                }
                else { pos[i] = t; rot[i] = q; }
                int np = r.Ptr(b + 0x30);
                if (np < 0) continue;
                int e = np;
                while (e < r.D.Length && r.D[e] != 0 && e - np < 40) e++;
                string name = Encoding.ASCII.GetString(r.D, np, e - np);
                if (name == "wheel_lf" || name == "wheel_rf" || name == "wheel_lr" || name == "wheel_rr" ||
                    name == "wheel_lm1" || name == "wheel_rm1" || name == "wheel_lm2" || name == "wheel_rm2")
                    mesh.Wheels.Add(pos[i]);
            }
        }

        static float[] Turn(float[] q, float[] v)
        {
            float x = q[0], y = q[1], z = q[2], w = q[3];
            float tx = 2 * (y * v[2] - z * v[1]), ty = 2 * (z * v[0] - x * v[2]), tz = 2 * (x * v[1] - y * v[0]);
            return new[] { v[0] + w * tx + (y * tz - z * ty), v[1] + w * ty + (z * tx - x * tz), v[2] + w * tz + (x * ty - y * tx) };
        }

        static float[] Mul(float[] a, float[] b)
        {
            return new[] { a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1], a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
                           a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3], a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2] };
        }
    }

    // The game's archives (RPF9, the Xbox Series build), read where they lie.
    static class GameFiles
    {
        // The vehicle archives inside levels.rpf, by the hash of their names, and the cars each holds.
        static readonly string[] Groups =
        {
            "02cfaa745d57428e BUCCANEER DEVIANT DOMINATOR9 DOMINATORCLASSIC GAUNTLET4 GAUNTLET5 PHOENIX RUINER STALLION TRANSGRESSOR TULIP2 TULIP VAMOS",
            "0a33657a36c7a169 ARCTURUS DRAFTER FR36 PENUMBRAFF PENUMBRA VECTRE",
            "0e0300ff2423460c BISON1800 BISON3800 BISON CARACARA4X4 CONTENDER CRAWLER DECLASSE500 GANADO MONTAGNEPU PICADOR RANCHER REBEL RECLAIMER RIATACLASSIC SANDKING_4DR YOSEMITE1500",
            "1e29914d5535f94c BURRITO MINIVAN SHIFTER YOUGA2",
            "2b265ea9ca3170d7 ALEUTIAN ALLANDER ASTRON BALLER2 BALLER8 DUBSTA GRANGER GRESLEYXT HELLION MONTAGNEXL MONTAGNE REBLAGTS XLS",
            "3a60648d1eaddf1e AKANE BLISTA2",
            "53d561442fb2f882 ANIMUS ASTEROPE2 BUFFALO CHAVOSXS EMPEROR FEROCI GRETA INTRUDER LOWLINE MERITLX PRIMO SCHAFTER3 STANIERG2 SUGOI TAILGATER2 VSTR WILLARD",
            "541c7049afec8d3a RAIDEN SCHUTZEN",
            "6416085843bfe849 INFERNUS2 LASSO WYMANKITCAR",
            "86b54dd4bb46085c BANDITO BFINJECTION4 BISON4 DOMINATORBUGGY",
            "8da1975e6486591f FURIA TEMPESTA",
            "c06c9f372dc51ddf THRAX",
            "d484a63cef6cbc64 MANANA WOODLAND",
            "d72cf7de897d3609 BANSHEE CARBONIZZARE COMET7 COMETRETRO COQUETTE GROWLER ITALIRSX JUGULAR NEON",
            "d9195f6941496615 HERMES HUSTLER SLAMVAN",
            "dac7ff553bc15fda ZION2",
            "e09706a54cd04da7 JUBILEE PARAGON WINDSOR2",
        };

        // The car's high-detail model, decoded, and the length of its first block; null when it is not found.
        public static byte[] Model(string game, string car, out int virt)
        {
            virt = 0;
            var keys = new Keys(Path.Combine(game, "game_scarlett_master.exe"));
            using (var f = new FileStream(Path.Combine(game, "levels.rpf"), FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
            {
                var top = new Archive(keys, f, 0);
                ulong want = Name64(car.ToLowerInvariant() + "_hi");
                var tried = new List<ulong>();
                // The archive the car is known to be in first, then the other vehicle archives.
                foreach (bool known in new[] { true, false })
                    foreach (string row in Groups)
                    {
                        var parts = row.Split(' ');
                        if ((Array.IndexOf(parts, car.ToUpperInvariant(), 1) >= 1) != known) continue;
                        ulong id = Convert.ToUInt64(parts[0], 16);
                        Entry e;
                        if (!top.ByName.TryGetValue(id, out e)) continue;
                        var inner = new Archive(keys, f, e.Offset);
                        Entry m;
                        if (!inner.ByName.TryGetValue(want, out m)) continue;
                        virt = m.Virt;
                        return inner.Read(m);
                    }
            }
            return null;
        }

        public static ulong Name64(string s)
        {
            byte[] data = Encoding.UTF8.GetBytes(s.ToLowerInvariant());
            const ulong c1 = 0x87c37b91114253d5, c2 = 0x4cf5ad432745937f;
            ulong h1 = 0, h2 = 0;
            int blocks = data.Length / 16;
            unchecked
            {
                for (int i = 0; i < blocks; i++)
                {
                    ulong k1 = BitConverter.ToUInt64(data, i * 16), k2 = BitConverter.ToUInt64(data, i * 16 + 8);
                    h1 ^= Rotl(k1 * c1, 31) * c2;
                    h1 = (Rotl(h1, 27) + h2) * 5 + 0x52dce729;
                    h2 ^= Rotl(k2 * c2, 33) * c1;
                    h2 = (Rotl(h2, 31) + h1) * 5 + 0x38495ab5;
                }
                int tail = data.Length - blocks * 16;
                ulong t1 = 0, t2 = 0;
                for (int i = 0; i < tail; i++)
                {
                    if (i < 8) t1 |= (ulong)data[blocks * 16 + i] << (8 * i);
                    else t2 |= (ulong)data[blocks * 16 + i] << (8 * (i - 8));
                }
                if (tail > 8) h2 ^= Rotl(t2 * c2, 33) * c1;
                if (tail > 0) h1 ^= Rotl(t1 * c1, 31) * c2;
                h1 ^= (ulong)data.Length; h2 ^= (ulong)data.Length;
                h1 += h2; h2 += h1;
                h1 = Mix(h1); h2 = Mix(h2);
                return h1 + h2;
            }
        }

        static ulong Rotl(ulong x, int r) { return (x << r) | (x >> (64 - r)); }
        static ulong Mix(ulong k)
        {
            unchecked
            {
                k ^= k >> 33; k *= 0xff51afd7ed558ccd; k ^= k >> 33; k *= 0xc4ceb9fe1a85ec53;
                return k ^ (k >> 33);
            }
        }

        // ---- The cipher: its keys and tables are read from the game's executable ---------------------------
        const uint MagicDec = 0x4E3B9B8E, MagicEnc = 0x2718CE5D;
        const int BlobLen = 4340;

        class Key
        {
            public uint Magic; public uint[] Rk = new uint[60]; public byte[][] Fin = new byte[16][];
            public Key(byte[] rd, int o)
            {
                Magic = BitConverter.ToUInt32(rd, o);
                for (int i = 0; i < 60; i++) Rk[i] = BitConverter.ToUInt32(rd, o + 4 + i * 4);
                for (int t = 0; t < 16; t++) { Fin[t] = new byte[256]; Buffer.BlockCopy(rd, o + 244 + t * 256, Fin[t], 0, 256); }
            }
        }

        class Tables
        {
            public byte[][] In = new byte[16][]; public uint[][] T = new uint[16][];
            public Tables(byte[] rd, int o)
            {
                for (int i = 0; i < 16; i++)
                {
                    In[i] = new byte[256]; Buffer.BlockCopy(rd, o + i * 256, In[i], 0, 256);
                    T[i] = new uint[256]; Buffer.BlockCopy(rd, o + 0x1000 + i * 1024, T[i], 0, 1024);
                }
            }
        }

        static void Rounds(byte[] src, int so, byte[] dst, int at, Key key, Tables ts, bool dec)
        {
            var s = new uint[4]; var n = new uint[4];
            for (int w = 0; w < 4; w++)
                s[w] = ((uint)ts.In[4 * w][src[so + 4 * w]] << 24 | (uint)ts.In[4 * w + 1][src[so + 4 * w + 1]] << 16
                      | (uint)ts.In[4 * w + 2][src[so + 4 * w + 2]] << 8 | ts.In[4 * w + 3][src[so + 4 * w + 3]]) ^ key.Rk[w];
            int mul = dec ? 13 : 5, sign = dec ? 3 : 1, k = 4;
            for (int round = 0; round < 13; round++)
            {
                for (int c = 0; c < 4; c++)
                {
                    uint acc = key.Rk[k + c];
                    for (int r = 0; r < 4; r++) acc ^= ts.T[(4 * c + mul * r) % 16][(s[(c + sign * r) % 4] >> (24 - 8 * r)) & 0xFF];
                    n[c] = acc;
                }
                var swap = s; s = n; n = swap;
                k += 4;
            }
            for (int i = 0; i < 16; i++)
            {
                int c = i / 4, r = i % 4;
                dst[at + i] = key.Fin[i][(s[(c + sign * r) % 4] >> (24 - 8 * r)) & 0xFF];
            }
        }

        // Chained blocks, undone in place over buf[from..to); a tail shorter than a block is cleared.
        static void Unchain(Tables ts, Key key, byte[] iv, byte[] buf, int from, int to)
        {
            var prev = (byte[])iv.Clone();
            var c = new byte[16]; var p = new byte[16];
            int o = from;
            for (; o + 16 <= to; o += 16)
            {
                Buffer.BlockCopy(buf, o, c, 0, 16);
                Rounds(c, 0, p, 0, key, ts, true);
                for (int i = 0; i < 16; i++) buf[o + i] = (byte)(p[i] ^ prev[i]);
                var swap = prev; prev = c; c = swap;
            }
            for (; o < to; o++) buf[o] = 0;
        }

        // A counter's key stream over the striped parts of data[pos..), in place.
        static void Counter(Tables ts, Key key, byte[] iv, byte[] data, int pos, ulong[] st)
        {
            int length = data.Length - pos;
            long head = Math.Min((long)st[0], length), enc = (long)st[1], skip = (long)st[2], tail = (long)st[3];
            long end = length >= tail ? Math.Max(length - tail, head) : head;
            var runs = new List<long[]>();
            if (head > 0) runs.Add(new[] { 0L, head });
            long at = head;
            while (enc > 0 && at < end) { runs.Add(new[] { at, Math.Min(at + enc, end) }); at += enc + skip; }
            if (end < length) runs.Add(new[] { end, (long)length });
            var ctr = new byte[16]; var ks = new byte[16];
            foreach (var run in runs)
            {
                long p = run[0];
                while (p < run[1])
                {
                    // iv + block number, as one big-endian number
                    ulong add = (ulong)(p / 16);
                    Buffer.BlockCopy(iv, 0, ctr, 0, 16);
                    for (int i = 15; i >= 0 && add != 0; i--) { ulong sum = ctr[i] + (add & 0xFF); ctr[i] = (byte)sum; add = (add >> 8) + (sum >> 8); }
                    Rounds(ctr, 0, ks, 0, key, ts, false);
                    long stop = Math.Min(run[1], (p / 16 + 1) * 16);
                    for (; p < stop; p++) data[pos + p] ^= ks[p % 16];
                }
            }
        }

        class Keys
        {
            readonly byte[] rd; readonly ulong va;
            readonly Dictionary<uint, Key> keys = new Dictionary<uint, Key>();
            readonly List<int> sets = new List<int>();
            readonly Dictionary<int, byte[]> ivs = new Dictionary<int, byte[]>();
            Tables dec, enc;

            public Keys(string exe)
            {
                using (var f = new FileStream(exe, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
                {
                    var head = new byte[0x1000];
                    f.Read(head, 0, head.Length);
                    int pe = BitConverter.ToInt32(head, 0x3C), nsec = BitConverter.ToUInt16(head, pe + 6), opt = BitConverter.ToUInt16(head, pe + 20);
                    ulong image = BitConverter.ToUInt64(head, pe + 24 + 24);
                    for (int i = 0; i < nsec; i++)
                    {
                        int s = pe + 24 + opt + i * 40;
                        if (Encoding.ASCII.GetString(head, s, 6) != ".rdata") continue;
                        uint rva = BitConverter.ToUInt32(head, s + 12), rsize = BitConverter.ToUInt32(head, s + 16), raw = BitConverter.ToUInt32(head, s + 20);
                        rd = new byte[rsize];
                        f.Position = raw;
                        int got = 0;
                        while (got < rd.Length) { int k = f.Read(rd, got, rd.Length - got); if (k <= 0) break; got += k; }
                        va = image + rva;
                        break;
                    }
                }
                if (rd == null) throw new InvalidDataException("game executable: no .rdata");
                // A key record { tag, the key's address, its length } points at each key.
                foreach (uint magic in new[] { MagicDec, MagicEnc })
                {
                    byte[] pat = BitConverter.GetBytes(magic);
                    for (int o = Find(rd, pat, 0); o >= 0; o = Find(rd, pat, o + 1))
                    {
                        if (o + BlobLen > rd.Length) break;
                        var rec = new byte[16];
                        BitConverter.GetBytes(va + (ulong)o).CopyTo(rec, 0);
                        BitConverter.GetBytes((ulong)BlobLen).CopyTo(rec, 8);
                        for (int r = Find(rd, rec, 0); r >= 0; r = Find(rd, rec, r + 1))
                        {
                            if (r < 8 || r % 8 != 0) continue;
                            ulong tag = BitConverter.ToUInt64(rd, r - 8);
                            if ((tag & 0xFFFFFF) == 0 && ((tag >> 24) & 0xFF) == 2) keys[(uint)(tag >> 32)] = new Key(rd, o);
                        }
                    }
                }
                if (!keys.ContainsKey(0x10000001)) throw new InvalidDataException("game executable: no archive keys");
                // The cipher's table sets: sixteen 256-byte permutations, then sixteen tables of words.
                var seen = new int[256];
                int gen = 0;
                for (int o = 0; o + 0x1000 + 16 * 1024 <= rd.Length; )
                {
                    bool all = true;
                    for (int row = 0; row < 16 && all; row++)
                    {
                        gen++;
                        for (int i = 0; i < 256; i++)
                        {
                            byte b = rd[o + row * 256 + i];
                            if (seen[b] == gen) { all = false; break; }
                            seen[b] = gen;
                        }
                    }
                    if (all) { sets.Add(o); o += 0x1000; } else o += 16;
                }
            }

            static int Find(byte[] hay, byte[] pat, int from)
            {
                byte b0 = pat[0];
                int last = hay.Length - pat.Length;
                for (int i = from; i <= last; i++)
                {
                    if (hay[i] != b0) continue;
                    int k = 1;
                    while (k < pat.Length && hay[i + k] == pat[k]) k++;
                    if (k == pat.Length) return i;
                }
                return -1;
            }

            public Key Get(uint id, uint magic)
            {
                Key k;
                if (!keys.TryGetValue(id, out k) || k.Magic != magic) throw new InvalidDataException("archive key " + id.ToString("x8"));
                return k;
            }

            public Tables Dec { get { return dec; } }

            // The start value of a table of contents' cipher: the one that turns its first block into a plausible start.
            public byte[] TocIv(int type, Key key, byte[] c0)
            {
                byte[] iv;
                if (ivs.TryGetValue(type, out iv)) return iv;
                var d = new byte[16];
                foreach (int o in dec != null ? new List<int>() : sets)
                {
                    var ts = new Tables(rd, o);
                    Rounds(c0, 0, d, 0, key, ts, true);
                    if (Fits(type, d, ts)) return ivs[type];
                }
                if (dec != null) { Rounds(c0, 0, d, 0, key, dec, true); if (Fits(type, d, dec)) return ivs[type]; }
                throw new InvalidDataException("archive: no start value for cipher " + type);
            }

            bool Fits(int type, byte[] d, Tables ts)
            {
                for (int q = 0; q + 16 <= rd.Length; q += 16)
                {
                    if (rd[q + 2] != d[2] || rd[q + 3] != d[3] || rd[q + 4] != d[4] || rd[q + 5] != d[5] || rd[q + 6] != d[6] || rd[q + 7] != d[7]
                        || rd[q + 10] != d[10] || rd[q + 11] != d[11]) continue;
                    int id0 = (d[0] ^ rd[q]) | (d[1] ^ rd[q + 1]) << 8, id1 = (d[8] ^ rd[q + 8]) | (d[9] ^ rd[q + 9]) << 8;
                    uint off1 = (uint)((d[12] ^ rd[q + 12]) | (d[13] ^ rd[q + 13]) << 8 | (d[14] ^ rd[q + 14]) << 16 | (d[15] ^ rd[q + 15]) << 24);
                    if (id0 < 1 || id0 > 32 || id1 < 1 || id1 > 32 || off1 == 0 || off1 >= 0x1000 || off1 % 8 != 0) continue;
                    dec = ts;
                    var iv = new byte[16];
                    Buffer.BlockCopy(rd, q, iv, 0, 16);
                    ivs[type] = iv;
                    return true;
                }
                return false;
            }

            // The tables of the files' own cipher: the set that turns a file's start into a zlib stream.
            public Tables Enc(Key key, byte[] iv, byte[] data, int pos, int length)
            {
                if (enc != null) return enc;
                foreach (int o in sets)
                {
                    var ts = new Tables(rd, o);
                    var d = new byte[Math.Min(length, 0x400)];
                    Buffer.BlockCopy(data, pos, d, 0, d.Length);
                    Counter(ts, key, iv, d, 0, new ulong[] { (ulong)d.Length, 0, 0, 0 });
                    if (d.Length >= 2 && d[0] == 0x78 && (d[1] == 0xDA || d[1] == 0x9C || d[1] == 0x01 || d[1] == 0x5E)) { enc = ts; break; }
                }
                return enc;
            }
        }

        // ---- An archive ------------------------------------------------------------------------------------
        class Entry
        {
            public long Offset, Stored, Size; public int Virt;
            public bool Ciphered; public uint KeyId; public byte[] Iv; public ulong[] Stripes;
            public List<long[]> Chunks = new List<long[]>();   // stored, padding, size, codec
        }

        const ulong ColCipher = 0x286030A358A789FB, ColLoc = 0x33F70DFAF2C50989, ColLocRsc = 0xBA180AFB232D1B4B, ColLocAlt = 0x4EAA16DD829995BC,
                    ColName = 0x73BCB72DCE74F11F, ColChunks = 0xE0C12D7A5D4884C5;

        static int Align(int x, int a) { return (x + a - 1) / a * a; }

        class Archive
        {
            readonly Keys keys; readonly FileStream f; readonly long at;
            public readonly Dictionary<ulong, Entry> ByName = new Dictionary<ulong, Entry>();

            byte[] Bytes(long offset, long n)
            {
                if (n < 0 || n > 0x7FFFFFC0) throw new InvalidDataException("archive: bad length");
                var b = new byte[n];
                f.Position = at + offset;
                int got = 0;
                while (got < b.Length) { int k = f.Read(b, got, b.Length - got); if (k <= 0) throw new EndOfStreamException(); got += k; }
                return b;
            }

            public Archive(Keys keys, FileStream f, long at)
            {
                this.keys = keys; this.f = f; this.at = at;
                var h = Bytes(0, 0x40);
                if (h[0] != (byte)'9' || h[1] != (byte)'F' || h[2] != (byte)'P' || h[3] != (byte)'R') throw new InvalidDataException("not an RPF9 archive");
                int size = BitConverter.ToInt32(h, 4), tocEnd = BitConverter.ToInt32(h, 8);
                int ndir = BitConverter.ToUInt16(h, 0x1A), blen = BitConverter.ToInt32(h, 0x1C);
                int ncol = BitConverter.ToUInt16(h, 0x20), ntr = BitConverter.ToUInt16(h, 0x22), count = BitConverter.ToInt32(h, 0x24);
                int w = h[0x2C], crypt = h[0x2E], dlen = BitConverter.ToInt32(h, 0x30);
                var buf = Bytes(0, size);
                if (crypt != 0)
                {
                    int type = crypt >> 1;
                    uint id = type == 4 ? 0x10000001u : type == 1 ? 1u : 0;
                    if (id == 0) throw new InvalidDataException("archive: cipher " + type);
                    Key k = keys.Get(id, MagicDec);
                    var c0 = new byte[16];
                    Buffer.BlockCopy(buf, 0x40, c0, 0, 16);
                    byte[] iv = keys.TocIv(type, k, c0);
                    int aEnd = 0x40 + Align(ndir * 8, 16), abEnd = aEnd + blen - dlen;
                    Unchain(keys.Dec, k, iv, buf, 0x40, abEnd);
                    for (int i = 0; i < ndir; i++)
                    {
                        if (BitConverter.ToUInt16(buf, 0x40 + i * 8) != 1) continue;
                        int rec = aEnd + BitConverter.ToInt32(buf, 0x40 + i * 8 + 4);
                        Key k2 = keys.Get(BitConverter.ToUInt32(buf, rec), MagicDec);
                        var iv2 = new byte[16];
                        Buffer.BlockCopy(buf, rec + 6, iv2, 0, 16);
                        Unchain(keys.Dec, k2, iv2, buf, abEnd, tocEnd);
                        Unchain(keys.Dec, k2, iv2, buf, tocEnd, buf.Length);
                        break;
                    }
                }
                // Columns of values: each entry holds an index into each column's values.
                int desc = Align(0x40 + Align(ndir * 8, 16) + blen, 16);
                int idx = Align(desc + ncol * 24, w), nmain = ncol - ntr;
                int data = Align(idx + nmain * count * w, 8);
                int tidx = Align(tocEnd, w), tdata = Align(tidx + ntr * count * w, 8);
                var colId = new ulong[ncol]; var colBase = new int[ncol]; var colStep = new int[ncol];
                var pos = new Dictionary<ulong, int>();
                for (int j = 0; j < ncol; j++)
                {
                    colId[j] = BitConverter.ToUInt64(buf, desc + j * 24);
                    colBase[j] = BitConverter.ToInt32(buf, desc + j * 24 + 12);
                    colStep[j] = BitConverter.ToUInt16(buf, desc + j * 24 + 16);
                    pos[colId[j]] = j;
                }
                long none = (1L << (8 * w)) - 1;
                Func<int, ulong, int> value = (e, col) =>
                {
                    int j;
                    if (!pos.TryGetValue(col, out j)) return -1;
                    int o, vb;
                    if (j < nmain) { o = idx + (e * nmain + j) * w; vb = data; }
                    else { o = tidx + (e * ntr + (j - nmain)) * w; vb = tdata; }
                    long i = w == 1 ? buf[o] : w == 2 ? BitConverter.ToUInt16(buf, o) : BitConverter.ToUInt32(buf, o);
                    if (i == none) return -1;
                    return vb + colBase[j] + (int)i * colStep[j];
                };
                for (int e = 0; e < count; e++)
                {
                    var en = new Entry();
                    int o = value(e, ColLocRsc);
                    if (o >= 0)
                    {
                        uint u0 = BitConverter.ToUInt32(buf, o), u1 = BitConverter.ToUInt32(buf, o + 4), u2 = BitConverter.ToUInt32(buf, o + 8), u3 = BitConverter.ToUInt32(buf, o + 12);
                        en.Virt = (int)(u0 & 0x7FFFFFF0);
                        en.Offset = (long)u3 << 4; en.Stored = (long)u2 << 4; en.Size = (long)(u1 & 0xFFFFFFF0) + en.Virt;
                    }
                    else if ((o = value(e, ColLoc)) >= 0)
                    {
                        ulong q0 = BitConverter.ToUInt64(buf, o), q1 = BitConverter.ToUInt64(buf, o + 8), q2 = BitConverter.ToUInt64(buf, o + 16);
                        en.Offset = (long)(q0 & 0xFFFFFFFFFF) << 4; en.Stored = (long)(q1 & 0xFFFFFFFFFF) << 4; en.Size = (long)(q2 & 0xFFFFFFFFFFF);
                    }
                    else if ((o = value(e, ColLocAlt)) >= 0)
                    {
                        en.Offset = (long)BitConverter.ToUInt32(buf, o + 4) << 4; en.Stored = (long)BitConverter.ToUInt32(buf, o) << 4;
                        en.Size = (long)(BitConverter.ToUInt64(buf, o + 8) & 0xFFFFFFFFFFFF);
                    }
                    else continue;
                    o = value(e, ColName);
                    ulong name = o >= 0 ? BitConverter.ToUInt64(buf, o) : (ulong)e;
                    o = value(e, ColCipher);
                    if (o >= 0)
                    {
                        en.Ciphered = true;
                        en.KeyId = BitConverter.ToUInt32(buf, o);
                        en.Iv = new byte[16];
                        Buffer.BlockCopy(buf, o + 6, en.Iv, 0, 16);
                        en.Stripes = new ulong[4];
                        for (int i = 0; i < 4; i++) en.Stripes[i] = BitConverter.ToUInt64(buf, o + 0x18 + i * 8);
                    }
                    o = value(e, ColChunks);
                    if (o >= 0)
                    {
                        int rel = BitConverter.ToInt32(buf, o), n = BitConverter.ToUInt16(buf, o + 4), fmt = buf[o + 7];
                        for (int i = 0; i < n; i++) en.Chunks.Add(Chunk(BitConverter.ToUInt64(buf, o + rel + i * 8), fmt));
                    }
                    ByName[name] = en;
                }
            }

            static long[] Chunk(ulong d, int fmt)
            {
                ulong lo = d & 0xFFFFFFFF, hi = d >> 32, top = d >> 56;
                if (fmt == 2) { long pad = (long)((hi >> 26) & 0xF), total = (long)((d >> 28) & 0xFFFFFF0); return new[] { total - pad, pad, (long)((lo & 0xFFFFFF) << 4), (long)(top >> 6) }; }
                if (fmt == 3) { long stored = 0x10000 - (long)((d >> 16) & 0xFFFF); return new[] { stored, (long)((d >> 16) & 0xF), 0x10000 - (long)(lo & 0xFFFF), (long)((top >> 4) & 3) }; }
                if (fmt == 4) { long pad = (long)((hi >> 20) & 0xF), total = (long)((d >> 24) & 0xFFFFFF0); return new[] { total - pad, pad, (long)(lo & 0xFFFFFFF), (long)(top & 3) }; }
                throw new InvalidDataException("archive: chunk table " + fmt);
            }

            public byte[] Read(Entry e)
            {
                var data = Bytes(e.Offset, e.Stored);
                long chunked = 0;
                foreach (var c in e.Chunks) chunked += c[0] + c[1];
                int pos = e.Chunks.Count > 0 ? (int)(data.Length - chunked) : 0;
                if (pos < 0) throw new InvalidDataException("archive: bad chunks");
                if (e.Ciphered)
                {
                    Key key = keys.Get(e.KeyId, MagicEnc);
                    if (e.Chunks.Count == 0 || e.Chunks[0][3] != 3) throw new InvalidDataException("archive: ciphered file of an unknown kind");
                    Tables ts = keys.Enc(key, e.Iv, data, pos, (int)e.Chunks[0][0]);
                    if (ts == null) throw new InvalidDataException("archive: cipher tables not found");
                    Counter(ts, key, e.Iv, data, pos, e.Stripes);
                }
                if (e.Chunks.Count == 0)
                {
                    if (e.Size > e.Stored) return Inflate(data, 0, data.Length, (int)e.Size);
                    var plain = new byte[e.Size];
                    Buffer.BlockCopy(data, 0, plain, 0, plain.Length);
                    return plain;
                }
                long total = 0;
                foreach (var c in e.Chunks) total += c[2];
                var o = new byte[total];
                int w = 0;
                foreach (var c in e.Chunks)
                {
                    if (c[3] == 0) Buffer.BlockCopy(data, pos, o, w, (int)c[2]);
                    else if (c[3] == 3)
                    {
                        var piece = Inflate(data, pos + 2, (int)c[0] - 2, (int)c[2]);      // (past zlib's two-byte header)
                        Buffer.BlockCopy(piece, 0, o, w, piece.Length);
                    }
                    else throw new InvalidDataException("archive: chunk codec " + c[3]);
                    w += (int)c[2];
                    pos += (int)(c[0] + c[1]);
                }
                return o;
            }

            static byte[] Inflate(byte[] src, int from, int n, int size)
            {
                var o = new byte[size];
                using (var ms = new MemoryStream(src, from, n))
                using (var z = new DeflateStream(ms, CompressionMode.Decompress))
                {
                    int got = 0;
                    while (got < size) { int k = z.Read(o, got, size - got); if (k <= 0) break; got += k; }
                    if (got != size) throw new InvalidDataException("archive: a piece inflated to another size");
                }
                return o;
            }
        }
    }
}
