use godot::prelude::{Vector2, Vector3};

use crate::noise_gen::PlanetNoise;
use crate::planet_math::{chunk_uv_bounds, spherify};

/// Resolution of one chunk mesh: RESOLUTION×RESOLUTION quads.
/// Higher = more detail per chunk but heavier CPU/GPU load.
pub const RESOLUTION: usize = 32;

/// Raw mesh data ready to hand off to Godot's ArrayMesh on the main thread.
pub struct ChunkMeshData {
    pub vertices: Vec<Vector3>,
    pub normals: Vec<Vector3>,
    pub uvs: Vec<Vector2>,
    /// CDLOD: per-vertex radial height delta (metres) toward the parent LOD level.
    /// Stored in UV2.x so the vertex shader can geomorph without CPU updates per frame.
    /// Zero for even-row-and-column vertices (they exist in the parent mesh unchanged).
    pub morph_height_deltas: Vec<f32>,
    pub indices: Vec<i32>,
}

impl ChunkMeshData {
    /// Generate mesh data for a chunk (face, depth, cx, cy) using the given noise.
    /// This is pure math — no Godot API calls — so it is safe to call from a background thread.
    pub fn generate(
        face: usize,
        depth: u8,
        cx: u32,
        cy: u32,
        planet_radius: f64,
        noise: &PlanetNoise,
    ) -> Self {
        let res = RESOLUTION;
        let verts_per_side = res + 1;
        let vcount = verts_per_side * verts_per_side;

        let (u_min, u_max, v_min, v_max) = chunk_uv_bounds(depth, cx, cy);

        let mut vertices = vec![Vector3::ZERO; vcount];
        let mut normals = vec![Vector3::ZERO; vcount];
        let mut uvs = vec![Vector2::ZERO; vcount];
        // Raw heights kept for morph delta computation below.
        let mut heights = vec![0.0f64; vcount];

        // ── vertex positions ──────────────────────────────────────────────
        for row in 0..=res {
            for col in 0..=res {
                let idx = row * verts_per_side + col;

                let u = u_min + (u_max - u_min) * col as f64 / res as f64;
                let v = v_min + (v_max - v_min) * row as f64 / res as f64;

                let sp = spherify(face, u, v);          // unit sphere point
                let h  = noise.height_at(sp);           // height in metres
                let r  = planet_radius + h;

                heights[idx] = h;
                vertices[idx] = Vector3::new(
                    (sp[0] * r) as f32,
                    (sp[1] * r) as f32,
                    (sp[2] * r) as f32,
                );
                uvs[idx] = Vector2::new(col as f32 / res as f32, row as f32 / res as f32);
            }
        }

        // ── CDLOD morph height deltas ─────────────────────────────────────
        // For each "odd" vertex (new at this depth, absent from parent mesh),
        // compute how far its height is from the bilinearly-interpolated parent height.
        // Even×Even vertices are shared with the parent — delta is zero.
        // Odd vertices at the edge never occur (row/col 0 and RESOLUTION are always even).
        let mut morph_height_deltas = vec![0.0f32; vcount];
        if depth > 0 {
            for row in 0..=res {
                for col in 0..=res {
                    let idx      = row * verts_per_side + col;
                    let row_odd  = row & 1 != 0;
                    let col_odd  = col & 1 != 0;
                    if !row_odd && !col_odd { continue; }

                    let parent_h = if row_odd && !col_odd {
                        0.5 * (heights[(row - 1) * verts_per_side + col]
                             + heights[(row + 1) * verts_per_side + col])
                    } else if !row_odd && col_odd {
                        0.5 * (heights[row * verts_per_side + col - 1]
                             + heights[row * verts_per_side + col + 1])
                    } else {
                        0.25 * (heights[(row - 1) * verts_per_side + col - 1]
                              + heights[(row - 1) * verts_per_side + col + 1]
                              + heights[(row + 1) * verts_per_side + col - 1]
                              + heights[(row + 1) * verts_per_side + col + 1])
                    };
                    morph_height_deltas[idx] = (parent_h - heights[idx]) as f32;
                }
            }
        }

        // ── normals via central differences ──────────────────────────────
        for row in 0..=res {
            for col in 0..=res {
                let idx = row * verts_per_side + col;

                let left  = if col > 0   { vertices[row * verts_per_side + col - 1] } else { vertices[idx] };
                let right = if col < res { vertices[row * verts_per_side + col + 1] } else { vertices[idx] };
                let down  = if row > 0   { vertices[(row - 1) * verts_per_side + col] } else { vertices[idx] };
                let up    = if row < res { vertices[(row + 1) * verts_per_side + col] } else { vertices[idx] };

                let dx = right - left;
                let dy = up - down;
                normals[idx] = dx.cross(dy).normalized();
            }
        }

        // ── index buffer: two CCW triangles per quad ──────────────────────
        let mut indices = Vec::with_capacity(res * res * 6);
        for row in 0..res {
            for col in 0..res {
                let tl = (row * verts_per_side + col) as i32;
                let tr = tl + 1;
                let bl = ((row + 1) * verts_per_side + col) as i32;
                let br = bl + 1;

                indices.extend_from_slice(&[tl, bl, tr,  tr, bl, br]);
            }
        }

        Self { vertices, normals, uvs, morph_height_deltas, indices }
    }
}
