/// Spherified-cube planet math utilities.
///
/// The planet is represented as 6 faces of a cube mapped onto a sphere.
/// Each face has a forward axis, a right (u) axis, and an up (v) axis.
/// UV coordinates run from -1 to +1 across each face.
use godot::prelude::Vector3;

pub struct FaceBasis {
    pub forward: [f64; 3],
    pub right: [f64; 3],   // +u direction
    pub up: [f64; 3],      // +v direction
}

/// 6 face bases for the spherified cube.
///   Face 0: +X dominant   Face 1: -X dominant
///   Face 2: +Y dominant   Face 3: -Y dominant
///   Face 4: +Z dominant   Face 5: -Z dominant
pub const FACE_BASES: [FaceBasis; 6] = [
    FaceBasis { forward: [ 1., 0., 0.], right: [0., 0.,-1.], up: [0., 1., 0.] }, // +X
    FaceBasis { forward: [-1., 0., 0.], right: [0., 0., 1.], up: [0., 1., 0.] }, // -X
    FaceBasis { forward: [ 0., 1., 0.], right: [1., 0., 0.], up: [0., 0.,-1.] }, // +Y
    FaceBasis { forward: [ 0.,-1., 0.], right: [1., 0., 0.], up: [0., 0., 1.] }, // -Y
    FaceBasis { forward: [ 0., 0., 1.], right: [1., 0., 0.], up: [0., 1., 0.] }, // +Z
    FaceBasis { forward: [ 0., 0.,-1.], right: [-1.,0., 0.], up: [0., 1., 0.] }, // -Z
];

/// Map (face, u, v) with u,v in [-1, 1] to a unit sphere point.
#[inline]
pub fn spherify(face: usize, u: f64, v: f64) -> [f64; 3] {
    let b = &FACE_BASES[face];
    let x = b.forward[0] + u * b.right[0] + v * b.up[0];
    let y = b.forward[1] + u * b.right[1] + v * b.up[1];
    let z = b.forward[2] + u * b.right[2] + v * b.up[2];
    let len = (x * x + y * y + z * z).sqrt();
    [x / len, y / len, z / len]
}

/// Convert a unit sphere point to (face, u, v) — the inverse of spherify.
/// u and v are in [-1, 1].
#[inline]
pub fn sphere_to_face_uv(p: [f64; 3]) -> (usize, f64, f64) {
    let [x, y, z] = p;
    let ax = x.abs();
    let ay = y.abs();
    let az = z.abs();

    if ax >= ay && ax >= az {
        if x > 0.0 { (0, -z / x,  y / x) }   // Face 0 (+X): u=-z/x, v=y/x
        else        { (1,  z / ax, y / ax) }   // Face 1 (-X): u=z/|x|, v=y/|x|
    } else if ay >= az {
        if y > 0.0 { (2,  x / y, -z / y) }    // Face 2 (+Y): u=x/y, v=-z/y
        else        { (3,  x / ay, z / ay) }   // Face 3 (-Y): u=x/|y|, v=z/|y|
    } else {
        if z > 0.0 { (4,  x / z,  y / z) }    // Face 4 (+Z): u=x/z, v=y/z
        else        { (5,  x / az, y / az) }   // Face 5 (-Z): u=x/|z|, v=y/|z|
    }
}

/// UV bounds of a chunk at (depth, cx, cy).  u,v ∈ [-1, 1].
#[inline]
pub fn chunk_uv_bounds(depth: u8, cx: u32, cy: u32) -> (f64, f64, f64, f64) {
    let div = (1u32 << depth) as f64;
    let u_min = cx as f64 / div * 2.0 - 1.0;
    let u_max = (cx + 1) as f64 / div * 2.0 - 1.0;
    let v_min = cy as f64 / div * 2.0 - 1.0;
    let v_max = (cy + 1) as f64 / div * 2.0 - 1.0;
    (u_min, u_max, v_min, v_max)
}

/// Center of a chunk on the unit sphere.
#[inline]
pub fn chunk_center(face: usize, depth: u8, cx: u32, cy: u32) -> [f64; 3] {
    let (u0, u1, v0, v1) = chunk_uv_bounds(depth, cx, cy);
    spherify(face, (u0 + u1) * 0.5, (v0 + v1) * 0.5)
}

/// Helper: [f64; 3] → Vector3 (f32).
#[inline]
pub fn to_v3(p: [f64; 3]) -> Vector3 {
    Vector3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

/// Arc-length of one chunk edge at the given depth, for planet radius R.
#[inline]
pub fn chunk_arc_len(depth: u8, planet_radius: f64) -> f64 {
    std::f64::consts::FRAC_PI_2 * planet_radius / (1u32 << depth) as f64
}
