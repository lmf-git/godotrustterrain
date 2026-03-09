/// FoliageSystem — deterministic grass and rock placement via MultiMeshInstance3D.
///
/// Uses the same spherified-cube coordinate system as TerrainManager but at a
/// fixed "foliage depth" (finer grid). Each patch has a deterministic seed so
/// the same patch always produces the same instances.
use std::collections::HashMap;
use std::sync::Arc;

use godot::classes::{
    BoxMesh, INode3D, MultiMesh, MultiMeshInstance3D, Node, Node3D, SphereMesh,
    StandardMaterial3D,
};
use godot::classes::multi_mesh::TransformFormat;
use godot::prelude::*;

use rand::{Rng, SeedableRng, rngs::SmallRng};

use crate::noise_gen::PlanetNoise;
use crate::planet_math::{chunk_uv_bounds, sphere_to_face_uv, spherify};
use crate::terrain_manager::ChunkKey;

// ── constants ─────────────────────────────────────────────────────────────────

/// Depth of the foliage grid (2^DEPTH patches per face axis).
/// At depth 10: 1024×1024 patches per face, each ~30 m wide for R=20 km.
const FOLIAGE_DEPTH: u8 = 10;

// ── Godot node ────────────────────────────────────────────────────────────────

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct FoliageSystem {
    base: Base<Node3D>,

    /// How far (metres) around the player foliage patches are activated.
    #[export]
    foliage_distance: f32,

    /// Grass blade instances per patch.
    #[export]
    grass_count: u32,

    /// Rock instances per patch.
    #[export]
    rock_count: u32,

    /// Sea level — no foliage below this altitude (metres above base radius).
    #[export]
    sea_level: f32,

    /// Noise seed — must match TerrainManager.
    #[export]
    noise_seed: u32,

    /// Noise amplitude — must match TerrainManager.
    #[export]
    noise_amplitude: f64,

    /// Noise scale — must match TerrainManager.
    #[export]
    noise_scale: f64,

    /// Planet radius (metres) — must match TerrainManager.
    #[export]
    planet_radius: f64,

    /// NodePath to the player node (any Node3D).
    #[export]
    player_path: NodePath,

    // ── internal ──
    noise: Option<Arc<PlanetNoise>>,
    /// Active foliage patches → their MultiMeshInstance3D nodes.
    patches: HashMap<ChunkKey, Vec<Gd<MultiMeshInstance3D>>>,

    lod_timer: f64,
    lod_interval: f64,
    last_player_pos: Vector3,
}

#[godot_api]
impl INode3D for FoliageSystem {
    fn init(base: Base<Node3D>) -> Self {
        Self {
            base,
            foliage_distance: 200.0,
            grass_count: 400,
            rock_count: 80,
            sea_level: 50.0,
            noise_seed: 12345,
            noise_amplitude: 600.0,
            noise_scale: 2.0,
            planet_radius: 20_000.0,
            player_path: NodePath::default(),
            noise: None,
            patches: HashMap::new(),
            lod_timer: 0.0,
            lod_interval: 0.5,
            last_player_pos: Vector3::ZERO,
        }
    }

    fn ready(&mut self) {
        let noise = Arc::new(PlanetNoise::new(
            self.noise_seed,
            self.noise_scale,
            self.noise_amplitude,
        ));
        self.noise = Some(noise);
    }

    fn process(&mut self, delta: f64) {
        self.lod_timer += delta;
        if self.lod_timer < self.lod_interval {
            return;
        }
        self.lod_timer = 0.0;

        let player_pos = self.player_position();
        if player_pos.distance_to(self.last_player_pos) < 20.0 {
            return;
        }
        self.last_player_pos = player_pos;
        self.refresh_patches(player_pos);
    }
}

// ── private implementation ────────────────────────────────────────────────────

impl FoliageSystem {
    fn player_position(&self) -> Vector3 {
        if !self.player_path.is_empty() {
            if let Some(node) = self.base().get_node_or_null(&self.player_path) {
                if let Ok(n3d) = node.try_cast::<Node3D>() {
                    return n3d.get_global_position();
                }
            }
        }
        Vector3::new(0.0, self.planet_radius as f32 + 2.0, 0.0)
    }

    fn refresh_patches(&mut self, player_pos: Vector3) {
        let radius = self.planet_radius as f32;
        let Some(noise) = self.noise.clone() else { return };
        let unit_player = player_pos / radius;
        let (face, pu, pv) = sphere_to_face_uv([
            unit_player.x as f64,
            unit_player.y as f64,
            unit_player.z as f64,
        ]);

        let div = (1u32 << FOLIAGE_DEPTH) as f64;
        // Player's patch coordinates
        let pcx = ((pu + 1.0) / 2.0 * div).floor() as i64;
        let pcy = ((pv + 1.0) / 2.0 * div).floor() as i64;

        // Patch arc-length ≈ how many patches fit in foliage_distance
        let patch_arc = (std::f64::consts::FRAC_PI_2 * self.planet_radius
            / (1u32 << FOLIAGE_DEPTH) as f64) as f32;
        let search_radius = (self.foliage_distance / patch_arc).ceil() as i64 + 1;

        let max_coord = (1u32 << FOLIAGE_DEPTH) as i64;

        // ── determine which patches should be active ──────────────────────
        let mut desired: std::collections::HashSet<ChunkKey> = std::collections::HashSet::new();
        for dy in -search_radius..=search_radius {
            for dx in -search_radius..=search_radius {
                let cx = pcx + dx;
                let cy = pcy + dy;
                if cx < 0 || cy < 0 || cx >= max_coord || cy >= max_coord {
                    continue;
                }
                let key = ChunkKey {
                    face: face as u8,
                    depth: FOLIAGE_DEPTH,
                    cx: cx as u32,
                    cy: cy as u32,
                };

                // Distance check: use actual terrain surface height, not base sphere.
                let (u0, u1, v0, v1) = chunk_uv_bounds(FOLIAGE_DEPTH, cx as u32, cy as u32);
                let sp = spherify(face, (u0 + u1) * 0.5, (v0 + v1) * 0.5);
                let h = noise.height_at(sp);
                let patch_r = self.planet_radius + h;
                let patch_world = Vector3::new(
                    (sp[0] * patch_r) as f32,
                    (sp[1] * patch_r) as f32,
                    (sp[2] * patch_r) as f32,
                );
                if player_pos.distance_to(patch_world) <= self.foliage_distance {
                    desired.insert(key);
                }
            }
        }

        // ── remove patches no longer needed ──────────────────────────────
        let to_remove: Vec<ChunkKey> = self.patches
            .keys()
            .filter(|k| !desired.contains(k))
            .cloned()
            .collect();

        for key in to_remove {
            if let Some(nodes) = self.patches.remove(&key) {
                for mut node in nodes {
                    node.queue_free();
                }
            }
        }

        // ── spawn new patches ─────────────────────────────────────────────
        let to_add: Vec<ChunkKey> = desired
            .into_iter()
            .filter(|k| !self.patches.contains_key(k))
            .collect();

        for key in to_add {
            self.spawn_patch(key);
        }
    }

    fn spawn_patch(&mut self, key: ChunkKey) {
        let Some(noise) = self.noise.clone() else { return };

        let (u_min, u_max, v_min, v_max) =
            chunk_uv_bounds(key.depth, key.cx, key.cy);
        let radius = self.planet_radius;
        let sea_level = self.sea_level as f64;

        // Deterministic seed from patch coords
        let seed = hash_key(&key);
        let mut rng = SmallRng::seed_from_u64(seed);

        // ── sample grass positions ────────────────────────────────────────
        let grass_transforms = sample_transforms(
            &mut rng,
            self.grass_count,
            key.face as usize,
            u_min, u_max, v_min, v_max,
            radius, sea_level, 0.7, // max slope for grass
            &noise,
            0.4, 1.0, 1.5, // min/max scale
            0.4,            // surface_offset: half of grass mesh height (0.8/2)
        );

        // ── sample rock positions ─────────────────────────────────────────
        let rock_transforms = sample_transforms(
            &mut rng,
            self.rock_count,
            key.face as usize,
            u_min, u_max, v_min, v_max,
            radius, sea_level, 0.95, // rocks on steeper slopes too
            &noise,
            0.3, 0.8, 1.5,
            0.25,           // surface_offset: sphere radius
        );

        let mut nodes: Vec<Gd<MultiMeshInstance3D>> = Vec::new();

        if !grass_transforms.is_empty() {
            let mi = self.make_multimesh(
                &grass_transforms,
                Color::from_rgb(0.18, 0.55, 0.12),
                true, // thin box = grass
            );
            nodes.push(mi);
        }
        if !rock_transforms.is_empty() {
            let mi = self.make_multimesh(
                &rock_transforms,
                Color::from_rgb(0.45, 0.40, 0.35),
                false, // sphere = rock
            );
            nodes.push(mi);
        }

        self.patches.insert(key, nodes);
    }

    fn make_multimesh(
        &mut self,
        transforms: &[Transform3D],
        color: Color,
        is_grass: bool,
    ) -> Gd<MultiMeshInstance3D> {
        // ── material ──────────────────────────────────────────────────────
        let mut mat = StandardMaterial3D::new_gd();
        mat.set_albedo(color);

        // ── mesh shape ────────────────────────────────────────────────────
        let mesh: Gd<godot::classes::Mesh> = if is_grass {
            let mut m = BoxMesh::new_gd();
            m.set_size(Vector3::new(0.04, 0.8, 0.04));
            m.upcast()
        } else {
            let mut m = SphereMesh::new_gd();
            m.set_radius(0.25);
            m.set_height(0.5);
            m.upcast()
        };

        // ── multimesh ─────────────────────────────────────────────────────
        let mut mm = MultiMesh::new_gd();
        mm.set_transform_format(TransformFormat::TRANSFORM_3D);
        mm.set_instance_count(transforms.len() as i32);
        mm.set_mesh(&mesh);

        for (i, &t) in transforms.iter().enumerate() {
            mm.set_instance_transform(i as i32, t);
        }

        // ── scene node ────────────────────────────────────────────────────
        let mut mmi = MultiMeshInstance3D::new_alloc();
        mmi.set_multimesh(&mm);
        let mat_gd: Gd<godot::classes::Material> = mat.upcast();
        mmi.set_material_override(&mat_gd);
        let child = mmi.clone().upcast::<Node>();
        self.base_mut().add_child(&child);
        mmi
    }
}

// ── helpers ───────────────────────────────────────────────────────────────────

/// Deterministic u64 hash for a ChunkKey.
fn hash_key(k: &ChunkKey) -> u64 {
    let a = k.face as u64;
    let b = k.depth as u64;
    let c = k.cx as u64;
    let d = k.cy as u64;
    // FNV-1a style mix
    let mut h: u64 = 0xcbf29ce484222325;
    for byte in a.to_le_bytes().iter()
        .chain(b.to_le_bytes().iter())
        .chain(c.to_le_bytes().iter())
        .chain(d.to_le_bytes().iter())
    {
        h ^= *byte as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Sample `count` transforms inside a face UV rect, keeping only valid ones.
fn sample_transforms(
    rng: &mut SmallRng,
    count: u32,
    face: usize,
    u_min: f64, u_max: f64,
    v_min: f64, v_max: f64,
    radius: f64,
    sea_level: f64,
    max_slope: f64,
    noise: &PlanetNoise,
    scale_min: f32, scale_max: f32,
    scale_y_mult: f32,
    surface_offset: f32,
) -> Vec<Transform3D> {
    let mut out = Vec::with_capacity(count as usize);

    for _ in 0..count {
        let u: f64 = rng.gen_range(u_min..u_max);
        let v: f64 = rng.gen_range(v_min..v_max);
        let sp  = spherify(face, u, v);
        let h   = noise.height_at(sp);

        if h < sea_level { continue; }

        // Slope = 1 - (surface_normal · sphere_outward)
        let n = noise.normal_at(sp, radius);
        let slope = 1.0 - (n[0] * sp[0] + n[1] * sp[1] + n[2] * sp[2]).abs();
        if slope > max_slope { continue; }

        let r = radius + h;
        let world_pos = Vector3::new((sp[0] * r) as f32, (sp[1] * r) as f32, (sp[2] * r) as f32);

        // Align Y-axis to sphere outward normal
        let up    = world_pos.normalized();
        let basis = basis_from_up(up, rng.gen_range(0.0..std::f32::consts::TAU));

        // Random scale
        let sx: f32 = rng.gen_range(scale_min..scale_max);
        let sy = sx * scale_y_mult;
        let scaled = Basis::from_scale(Vector3::new(sx, sy, sx)) * basis;
        // Lift origin so the mesh base sits on the surface instead of being half-buried.
        let origin = world_pos + up * (surface_offset * sy);
        out.push(Transform3D::new(scaled, origin));
    }
    out
}

/// Build a Basis whose Y axis is `up`, with a random yaw around it.
fn basis_from_up(up: Vector3, yaw: f32) -> Basis {
    // Rotation that takes Vector3::UP to the sphere-surface normal.
    let cross = Vector3::UP.cross(up);
    let align_q = if cross.length_squared() > 1e-6 {
        Quaternion::from_axis_angle(cross.normalized(), Vector3::UP.angle_to(up))
    } else if up.dot(Vector3::UP) > 0.0 {
        Quaternion::IDENTITY
    } else {
        // Directly downward — flip 180° around any horizontal axis.
        Quaternion::from_axis_angle(Vector3::RIGHT, std::f32::consts::PI)
    };

    // Additional yaw spin around the surface normal.
    let yaw_q = Quaternion::from_axis_angle(up, yaw);

    Basis::from_quaternion(yaw_q * align_q)
}
