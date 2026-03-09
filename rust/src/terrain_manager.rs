use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use godot::classes::{ArrayMesh, INode3D, MeshInstance3D, Node, Node3D, ShaderMaterial};
use godot::classes::mesh::PrimitiveType;
use godot::prelude::*;

use crate::chunk::ChunkMeshData;
use crate::noise_gen::PlanetNoise;
use crate::planet_math::{chunk_arc_len, chunk_center, to_v3};

// ── Chunk identification ──────────────────────────────────────────────────────

#[derive(Hash, Eq, PartialEq, Clone, Copy, Debug)]
pub struct ChunkKey {
    pub face: u8,
    pub depth: u8,
    pub cx: u32,
    pub cy: u32,
}

// ── Internal state per chunk ──────────────────────────────────────────────────

enum ChunkState {
    /// Mesh is being computed on a rayon thread.
    Generating,
    /// Mesh is live in the scene tree.
    Active(Gd<MeshInstance3D>),
}

struct MeshResult {
    key: ChunkKey,
    data: ChunkMeshData,
}

// ── Godot node ────────────────────────────────────────────────────────────────

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct TerrainManager {
    base: Base<Node3D>,

    /// Base radius of the planet sphere (metres).
    #[export]
    planet_radius: f64,

    /// Maximum LOD depth.  4^max_depth chunks per face at full detail.
    #[export]
    max_depth: u8,

    /// A chunk splits when its arc-length > split_distance_factor × player distance.
    #[export]
    split_distance_factor: f64,

    /// Noise seed — must match FoliageSystem.
    #[export]
    noise_seed: u32,

    /// Maximum terrain height above base radius (metres).
    #[export]
    noise_amplitude: f64,

    /// Spatial scale of the noise (higher = more "zoomed in" detail).
    #[export]
    noise_scale: f64,

    /// NodePath to the player node (any Node3D).
    #[export]
    player_path: NodePath,

    /// Optional shader applied to every chunk mesh.
    #[export]
    terrain_shader: Option<Gd<ShaderMaterial>>,

    /// Chunks at this depth or deeper get a trimesh StaticBody3D for collision.
    /// Depth 5 ≈ 980 m chunk size at R=20 km — good coverage around the player.
    #[export]
    min_collision_depth: u8,

    // ── internal ──
    noise: Option<Arc<PlanetNoise>>,
    chunks: HashMap<ChunkKey, ChunkState>,
    mesh_tx: Option<Sender<MeshResult>>,
    mesh_rx: Option<Receiver<MeshResult>>,

    /// Throttle: only re-evaluate LOD every N seconds.
    lod_timer: f64,
    lod_interval: f64,

    /// World position of player at last LOD evaluation.
    last_player_pos: Vector3,
    lod_moved_threshold: f32,
}

#[godot_api]
impl INode3D for TerrainManager {
    fn init(base: Base<Node3D>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            base,
            planet_radius: 20_000.0,
            max_depth: 8,
            split_distance_factor: 2.5,
            noise_seed: 12345,
            noise_amplitude: 600.0,
            noise_scale: 2.0,
            player_path: NodePath::default(),
            terrain_shader: None,
            min_collision_depth: 5,
            noise: None,
            chunks: HashMap::new(),
            mesh_tx: Some(tx),
            mesh_rx: Some(rx),
            lod_timer: 0.0,
            lod_interval: 0.5,
            last_player_pos: Vector3::ZERO,
            lod_moved_threshold: 100.0,
        }
    }

    fn ready(&mut self) {
        let noise = Arc::new(PlanetNoise::new(
            self.noise_seed,
            self.noise_scale,
            self.noise_amplitude,
        ));
        self.noise = Some(noise);

        // Seed the quadtree: one root chunk per cube face.
        // These appear fast (~100 ms) and stay visible until fine chunks replace them.
        for face in 0u8..6 {
            self.request_chunk(ChunkKey { face, depth: 0, cx: 0, cy: 0 });
        }

        // Also start generating the correct fine-detail chunks immediately,
        // based on the player's actual spawn position.
        let player_pos = self.player_position();
        self.last_player_pos = player_pos;
        self.update_lod(player_pos);
    }

    fn process(&mut self, delta: f64) {
        self.apply_pending_meshes();

        self.lod_timer += delta;
        if self.lod_timer >= self.lod_interval {
            self.lod_timer = 0.0;
            let player_pos = self.player_position();
            let moved = player_pos.distance_to(self.last_player_pos);
            if moved > self.lod_moved_threshold {
                self.last_player_pos = player_pos;
                self.update_lod(player_pos);
            }
        }
    }
}

#[godot_api]
impl TerrainManager {
    /// True once all 6 root-face chunks are active (collision covers the whole planet).
    /// Used by world.gd to gate player spawn — prevents landing before collision exists.
    #[func]
    pub fn is_terrain_ready(&self) -> bool {
        (0u8..6).all(|face| {
            let key = ChunkKey { face, depth: 0, cx: 0, cy: 0 };
            matches!(self.chunks.get(&key), Some(ChunkState::Active(_)))
        })
    }

    /// Height (metres) at a world-space surface position.
    /// Used by FoliageSystem to query terrain height.
    #[func]
    pub fn height_at_world(&self, world_pos: Vector3) -> f32 {
        let Some(noise) = &self.noise else { return 0.0 };
        let unit = [
            world_pos.x as f64 / self.planet_radius,
            world_pos.y as f64 / self.planet_radius,
            world_pos.z as f64 / self.planet_radius,
        ];
        noise.height_at(unit) as f32
    }
    // NOTE: get_planet_radius / set_planet_radius are auto-generated by #[export].
}

// ── private implementation ────────────────────────────────────────────────────

impl TerrainManager {
    fn player_position(&self) -> Vector3 {
        if !self.player_path.is_empty() {
            if let Some(node) = self.base().get_node_or_null(&self.player_path) {
                if let Ok(n3d) = node.try_cast::<Node3D>() {
                    return n3d.get_global_position();
                }
            }
        }
        // Fallback: north-pole surface
        Vector3::new(0.0, self.planet_radius as f32 + 2.0, 0.0)
    }

    /// Drain the mpsc channel and promote Generating chunks to Active.
    /// Capped at 4 per frame so mesh-building never spikes the main thread.
    fn apply_pending_meshes(&mut self) {
        for _ in 0..4 {
            let Some(result) = self.mesh_rx.as_ref().and_then(|rx| rx.try_recv().ok()) else {
                break;
            };
            let key = result.key;

            // If cancelled while generating, discard.
            if !self.chunks.contains_key(&key) {
                continue;
            }

            let mi = self.build_mesh_instance(&result.data, key);
            self.chunks.insert(key, ChunkState::Active(mi));
        }
    }

    /// Build a MeshInstance3D from raw data and add it as a child.
    /// If the chunk is close enough (depth >= min_collision_depth), also
    /// generates a trimesh StaticBody3D so the player can walk on it.
    fn build_mesh_instance(&mut self, data: &ChunkMeshData, key: ChunkKey) -> Gd<MeshInstance3D> {
        // ── pack into Godot arrays ─────────────────────────────────────────
        let mut verts   = PackedVector3Array::new();
        let mut normals = PackedVector3Array::new();
        let mut uvs     = PackedVector2Array::new();
        let mut uv2s    = PackedVector2Array::new();   // UV2.x = CDLOD morph height delta
        let mut indices = PackedInt32Array::new();

        for &v in &data.vertices { verts.push(v); }
        for &n in &data.normals  { normals.push(n); }
        for &uv in &data.uvs     { uvs.push(uv); }
        for &d in &data.morph_height_deltas { uv2s.push(Vector2::new(d, 0.0)); }
        for &i in &data.indices  { indices.push(i); }

        // Surface array layout expected by ArrayMesh.add_surface_from_arrays:
        //   index 0 = ARRAY_VERTEX
        //   index 1 = ARRAY_NORMAL
        //   index 4 = ARRAY_TEX_UV
        //   index 5 = ARRAY_TEX_UV2  (CDLOD morph delta)
        //   index 12 = ARRAY_INDEX
        //   total size = 13 (ARRAY_MAX)
        let mut arrays = Array::<Variant>::new();
        arrays.resize(13, &Variant::nil());
        arrays.set(0,  &verts.to_variant());
        arrays.set(1,  &normals.to_variant());
        arrays.set(4,  &uvs.to_variant());
        arrays.set(5,  &uv2s.to_variant());
        arrays.set(12, &indices.to_variant());

        let mut mesh = ArrayMesh::new_gd();
        mesh.add_surface_from_arrays_ex(PrimitiveType::TRIANGLES, &arrays).done();

        // ── create MeshInstance3D ─────────────────────────────────────────
        let mut mi = MeshInstance3D::new_alloc();
        let mesh_gd: Gd<godot::classes::Mesh> = mesh.upcast();
        mi.set_mesh(&mesh_gd);

        if let Some(mat) = &self.terrain_shader {
            let mat_gd: Gd<godot::classes::Material> = mat.clone().upcast();
            mi.set_surface_override_material(0, &mat_gd);
        }

        // Add as child of TerrainManager (must be on main thread — we are).
        let child = mi.clone().upcast::<Node>();
        self.base_mut().add_child(&child);

        // ── CDLOD instance shader parameters ─────────────────────────────
        // morph_range_start/end are the camera distances between which this chunk's
        // odd vertices morph toward their parent-LOD positions (t=0→1).
        // Computed once per chunk; the vertex shader reads them via instance uniforms.
        let split_dist = chunk_arc_len(key.depth, self.planet_radius) as f32
            * self.split_distance_factor as f32;
        let morph_range_end   = split_dist;
        let morph_range_start = split_dist * 0.66;
        mi.call(
            "set_instance_shader_parameter",
            &[
                StringName::from("morph_range_start").to_variant(),
                (morph_range_start as f64).to_variant(),
            ],
        );
        mi.call(
            "set_instance_shader_parameter",
            &[
                StringName::from("morph_range_end").to_variant(),
                (morph_range_end as f64).to_variant(),
            ],
        );

        // Collision — only for close chunks so distant geometry doesn't waste physics budget.
        if key.depth >= self.min_collision_depth {
            mi.create_trimesh_collision();
        }

        mi
    }

    // ── LOD quadtree ─────────────────────────────────────────────────────────

    fn update_lod(&mut self, player_pos: Vector3) {
        // Compute the desired leaf set (pure read, no mutation).
        let mut desired: HashSet<ChunkKey> = HashSet::new();
        for face in 0u8..6 {
            self.collect_leaves(face, 0, 0, 0, player_pos, &mut desired);
        }

        // Chunks to request (desired but not yet tracked).
        let to_request: Vec<ChunkKey> = desired
            .iter()
            .filter(|k| !self.chunks.contains_key(k))
            .cloned()
            .collect();

        // Active chunks no longer needed — but delay removal until replacements are ready
        // to prevent visual holes during LOD transitions.
        let to_remove: Vec<ChunkKey> = self.chunks
            .iter()
            .filter_map(|(k, v)| {
                if !desired.contains(k) && matches!(v, ChunkState::Active(_)) {
                    // SPLIT: this chunk is being replaced by its 4 children.
                    if k.depth < self.max_depth {
                        let any_child_desired = (0u32..2).any(|dy| (0u32..2).any(|dx| {
                            desired.contains(&ChunkKey {
                                face: k.face, depth: k.depth + 1,
                                cx: k.cx * 2 + dx, cy: k.cy * 2 + dy,
                            })
                        }));
                        if any_child_desired {
                            // Keep until all 4 children are active.
                            let all_active = (0u32..2).all(|dy| (0u32..2).all(|dx| {
                                matches!(self.chunks.get(&ChunkKey {
                                    face: k.face, depth: k.depth + 1,
                                    cx: k.cx * 2 + dx, cy: k.cy * 2 + dy,
                                }), Some(ChunkState::Active(_)))
                            }));
                            return if all_active { Some(*k) } else { None };
                        }
                    }
                    // MERGE: this chunk is being replaced by its parent.
                    if k.depth > 0 {
                        let parent = ChunkKey {
                            face: k.face, depth: k.depth - 1,
                            cx: k.cx / 2, cy: k.cy / 2,
                        };
                        if desired.contains(&parent) {
                            // Keep until parent is active.
                            return if matches!(self.chunks.get(&parent), Some(ChunkState::Active(_))) {
                                Some(*k)
                            } else {
                                None
                            };
                        }
                    }
                    // No pending replacement — remove immediately.
                    Some(*k)
                } else {
                    None
                }
            })
            .collect();

        // Apply changes.
        // Note: generating chunks are intentionally not cancelled — they complete
        // and become Active, then get cleaned up in the next LOD cycle.
        // This ensures coarse meshes are always visible while fine ones load.
        for key in to_request { self.request_chunk(key); }
        for key in to_remove {
            if let Some(ChunkState::Active(mut mi)) = self.chunks.remove(&key) {
                mi.queue_free();
            }
        }
    }

    /// Recursively determine which chunks should be leaves (rendered).
    fn collect_leaves(
        &self,
        face: u8, depth: u8, cx: u32, cy: u32,
        player_pos: Vector3,
        leaves: &mut HashSet<ChunkKey>,
    ) {
        let key = ChunkKey { face, depth, cx, cy };

        if depth >= self.max_depth || !self.should_split(face, depth, cx, cy, player_pos) {
            leaves.insert(key);
            return;
        }

        for sub_y in 0u32..2 {
            for sub_x in 0u32..2 {
                self.collect_leaves(
                    face, depth + 1,
                    cx * 2 + sub_x, cy * 2 + sub_y,
                    player_pos, leaves,
                );
            }
        }
    }

    /// True when a chunk needs further subdivision for the current player position.
    fn should_split(&self, face: u8, depth: u8, cx: u32, cy: u32, player_pos: Vector3) -> bool {
        let center_unit = chunk_center(face as usize, depth, cx, cy);
        let center_world = to_v3(center_unit).normalized() * self.planet_radius as f32;
        let dist = player_pos.distance_to(center_world).max(1.0);
        let arc = chunk_arc_len(depth, self.planet_radius) as f32;
        dist < arc * self.split_distance_factor as f32
    }

    /// Dispatch background mesh generation for a chunk.
    fn request_chunk(&mut self, key: ChunkKey) {
        if self.chunks.contains_key(&key) {
            return;
        }
        self.chunks.insert(key, ChunkState::Generating);

        let noise  = Arc::clone(self.noise.as_ref().unwrap());
        let tx     = self.mesh_tx.as_ref().unwrap().clone();
        let radius = self.planet_radius;

        rayon::spawn(move || {
            let data = ChunkMeshData::generate(
                key.face as usize,
                key.depth,
                key.cx,
                key.cy,
                radius,
                &noise,
            );
            let _ = tx.send(MeshResult { key, data });
        });
    }
}
