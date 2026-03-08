use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

/// Fractal Brownian Motion heightmap sampled on the unit sphere.
/// Sample a unit-sphere point to get terrain height in meters.
pub struct PlanetNoise {
    fbm: Fbm<Perlin>,
    /// Spatial frequency of the noise (higher = more zoomed-in detail).
    pub scale: f64,
    /// Maximum terrain height above the base sphere radius (meters).
    pub amplitude: f64,
}

impl PlanetNoise {
    pub fn new(seed: u32, scale: f64, amplitude: f64) -> Self {
        // Use the builder API — direct field assignment doesn't resize the
        // internal `sources` Vec, causing an out-of-bounds panic at runtime.
        let fbm = Fbm::<Perlin>::new(seed)
            .set_octaves(8)
            .set_frequency(1.0)
            .set_lacunarity(2.0)
            .set_persistence(0.5);
        Self { fbm, scale, amplitude }
    }

    /// Returns terrain height (meters) at a unit sphere point.
    /// The result is always >= 0 (ocean floors are flat at 0).
    pub fn height_at(&self, unit_pt: [f64; 3]) -> f64 {
        let s = self.scale;
        // Sample 3D noise on the sphere surface — no seams.
        let raw = self.fbm.get([unit_pt[0] * s, unit_pt[1] * s, unit_pt[2] * s]);
        // raw ≈ [-1, 1]  →  remap to [0, amplitude]
        let h = (raw + 1.0) * 0.5 * self.amplitude;
        h.max(0.0)
    }

    /// Approximate surface normal at a sphere point using finite differences.
    /// `unit_pt` must be on the unit sphere. `radius` is the base planet radius.
    pub fn normal_at(&self, unit_pt: [f64; 3], radius: f64) -> [f64; 3] {
        let eps = 0.0001_f64;
        // Two tangent directions on the sphere
        let [nx, ny, nz] = unit_pt;
        // Arbitrary tangent using Gram-Schmidt
        let (tx, ty, tz) = if nx.abs() < 0.9 {
            let t = [1.0_f64 - nx * nx, -nx * ny, -nx * nz];
            let l = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
            (t[0] / l, t[1] / l, t[2] / l)
        } else {
            let t = [-ny * nx, 1.0 - ny * ny, -ny * nz];
            let l = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
            (t[0] / l, t[1] / l, t[2] / l)
        };
        // Bitangent = normal × tangent
        let (bx, by, bz) = (ny * tz - nz * ty, nz * tx - nx * tz, nx * ty - ny * tx);

        // Sample height at ±eps in both tangent directions
        let p1 = normalize([nx + eps * tx, ny + eps * ty, nz + eps * tz]);
        let p2 = normalize([nx - eps * tx, ny - eps * ty, nz - eps * tz]);
        let p3 = normalize([nx + eps * bx, ny + eps * by, nz + eps * bz]);
        let p4 = normalize([nx - eps * bx, ny - eps * by, nz - eps * bz]);

        let h1 = (radius + self.height_at(p1)) as f32;
        let h2 = (radius + self.height_at(p2)) as f32;
        let h3 = (radius + self.height_at(p3)) as f32;
        let h4 = (radius + self.height_at(p4)) as f32;

        // dP/du and dP/dv in world space
        let du = [
            (p1[0] * h1 as f64 - p2[0] * h2 as f64) / (2.0 * eps * radius),
            (p1[1] * h1 as f64 - p2[1] * h2 as f64) / (2.0 * eps * radius),
            (p1[2] * h1 as f64 - p2[2] * h2 as f64) / (2.0 * eps * radius),
        ];
        let dv = [
            (p3[0] * h3 as f64 - p4[0] * h4 as f64) / (2.0 * eps * radius),
            (p3[1] * h3 as f64 - p4[1] * h4 as f64) / (2.0 * eps * radius),
            (p3[2] * h3 as f64 - p4[2] * h4 as f64) / (2.0 * eps * radius),
        ];
        // Normal = du × dv
        let cx = du[1] * dv[2] - du[2] * dv[1];
        let cy = du[2] * dv[0] - du[0] * dv[2];
        let cz = du[0] * dv[1] - du[1] * dv[0];
        normalize([cx, cy, cz])
    }
}

#[inline]
fn normalize(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l < 1e-12 { v } else { [v[0] / l, v[1] / l, v[2] / l] }
}
