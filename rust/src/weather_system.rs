/// WeatherSystem — noise-driven weather with CpuParticles3D precipitation.
///
/// Samples PlanetNoise slowly over time to evolve cloud coverage globally.
/// Drives the cloud shell shader uniform and spawns rain/snow particle systems
/// parented to the player so they always fall around the player regardless of
/// position on the planet.
use std::sync::Arc;

use godot::classes::{
    CpuParticles3D, INode3D, Node3D, ShaderMaterial,
    cpu_particles_3d::{EmissionShape, Parameter},
};
use godot::prelude::*;

use crate::noise_gen::PlanetNoise;

// Noise sample point for weather evolution — slowly drifts over time.
const WEATHER_DRIFT_SCALE: f64 = 0.00003;

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct WeatherSystem {
    base: Base<Node3D>,

    /// NodePath to the player (Node3D) — particles follow this node.
    #[export]
    player_path: NodePath,

    /// ShaderMaterial on the cloud SphereMesh — receives cloud_coverage uniform.
    #[export]
    cloud_material: Option<Gd<ShaderMaterial>>,

    /// Must match TerrainManager planet_radius.
    #[export]
    planet_radius: f64,

    /// Noise seed — weather pattern uses the same PlanetNoise infrastructure.
    #[export]
    weather_seed: u32,

    /// How quickly cloud coverage changes (higher = more volatile weather).
    #[export]
    weather_speed: f32,

    // ── internal ──
    noise: Option<Arc<PlanetNoise>>,
    time: f64,
    coverage: f32,            // smoothed coverage [0..1]
    rain: Option<Gd<CpuParticles3D>>,
    snow: Option<Gd<CpuParticles3D>>,
}

#[godot_api]
impl INode3D for WeatherSystem {
    fn init(base: Base<Node3D>) -> Self {
        Self {
            base,
            player_path: NodePath::default(),
            cloud_material: None,
            planet_radius: 20_000.0,
            weather_seed: 99999,
            weather_speed: 0.04,
            noise: None,
            time: 0.0,
            coverage: 0.3,
            rain: None,
            snow: None,
        }
    }

    fn ready(&mut self) {
        // Light noise just for weather sampling — amplitude/scale chosen for
        // slow gentle variation, not terrain-like features.
        let noise = Arc::new(PlanetNoise::new(self.weather_seed, 1.5, 1.0));
        self.noise = Some(noise);

        // Spawn rain particles as a child of WeatherSystem (which will be placed
        // at the player each frame so local -Y points toward planet centre).
        let rain = build_rain();
        let rain_child = rain.clone().upcast::<godot::classes::Node>();
        self.base_mut().add_child(&rain_child);
        self.rain = Some(rain);

        let snow = build_snow();
        let snow_child = snow.clone().upcast::<godot::classes::Node>();
        self.base_mut().add_child(&snow_child);
        self.snow = Some(snow);
    }

    fn process(&mut self, delta: f64) {
        self.time += delta * self.weather_speed as f64;

        // ── follow player ────────────────────────────────────────────────────
        // Copy the player's global transform so particle local-space is aligned
        // to the surface (local -Y = toward planet centre = "down").
        let player_transform = self.player_global_transform();
        self.base_mut().set_global_transform(player_transform);

        // ── evolve weather via noise ─────────────────────────────────────────
        let sample = [
            self.time * WEATHER_DRIFT_SCALE,
            0.0,
            0.0,
        ];
        let raw_coverage = if let Some(noise) = &self.noise {
            // height_at returns [0, amplitude]; we use amplitude=1 so range is [0,1].
            noise.height_at(sample) as f32
        } else {
            0.4
        };

        // Smooth toward target coverage to avoid sudden transitions.
        let smooth_rate = (delta as f32) * 0.3;
        self.coverage += (raw_coverage - self.coverage) * smooth_rate;
        self.coverage = self.coverage.clamp(0.0, 1.0);

        // ── push coverage to cloud shell shader ──────────────────────────────
        if let Some(mat) = &mut self.cloud_material {
            mat.set_shader_parameter(
                "cloud_coverage",
                &self.coverage.to_variant(),
            );
        }

        // ── derive precipitation intensities ─────────────────────────────────
        // Rain when coverage > 0.55 (moderate clouds), fades in over [0.55, 0.80].
        let rain_intensity = smoothstep(0.55, 0.80, self.coverage);

        // Snow when coverage > 0.70 (heavy overcast); used in addition to rain
        // (blizzard) or alone (high altitude / polar).
        let snow_intensity = smoothstep(0.70, 0.95, self.coverage);

        self.update_particles(rain_intensity, snow_intensity);
    }
}

// ── private implementation ────────────────────────────────────────────────────

impl WeatherSystem {
    fn player_global_transform(&self) -> Transform3D {
        if !self.player_path.is_empty() {
            if let Some(node) = self.base().get_node_or_null(&self.player_path) {
                if let Ok(n3d) = node.try_cast::<Node3D>() {
                    return n3d.get_global_transform();
                }
            }
        }
        // Fallback: north pole
        Transform3D::IDENTITY.translated(Vector3::new(
            0.0,
            self.planet_radius as f32 + 2.0,
            0.0,
        ))
    }

    fn update_particles(&mut self, rain_t: f32, snow_t: f32) {
        let min_rate = 1;

        if let Some(rain) = &mut self.rain {
            let emitting = rain_t > 0.01;
            rain.set_emitting(emitting);
            if emitting {
                let amount = (rain_t * 600.0).max(min_rate as f32) as i32;
                rain.set_amount(amount);
            }
        }

        if let Some(snow) = &mut self.snow {
            let emitting = snow_t > 0.01;
            snow.set_emitting(emitting);
            if emitting {
                let amount = (snow_t * 200.0).max(min_rate as f32) as i32;
                snow.set_amount(amount);
            }
        }
    }
}

// ── particle constructors ─────────────────────────────────────────────────────

fn build_rain() -> Gd<CpuParticles3D> {
    let mut p = CpuParticles3D::new_alloc();
    p.set_emitting(false);
    p.set_amount(400);
    p.set_lifetime(2.5);
    p.set_fixed_fps(0);           // 0 = match display FPS
    p.set_use_local_coordinates(false);    // particles exist in world space

    // Emit from a box above the player (60 m wide, 1 m tall, centred 20 m up).
    p.set_emission_shape(EmissionShape::BOX);
    p.set_emission_box_extents(Vector3::new(30.0, 0.5, 30.0));

    // Position emitter 20 m above origin (player head), which in local space is
    // along local +Y (up = away from planet centre, because we copied the player
    // transform in process()).
    p.set_position(Vector3::new(0.0, 20.0, 0.0));

    // Fall straight down in local space (local -Y = toward planet surface).
    p.set_direction(Vector3::new(0.0, -1.0, 0.0));
    p.set_spread(5.0);
    p.set_gravity(Vector3::ZERO);           // velocity provides the fall

    // Initial speed 18–24 m/s
    p.set_param_min(Parameter::INITIAL_LINEAR_VELOCITY, 18.0);
    p.set_param_max(Parameter::INITIAL_LINEAR_VELOCITY, 24.0);

    // Very thin streaks via scale.
    p.set_param_min(Parameter::SCALE, 0.04);
    p.set_param_max(Parameter::SCALE, 0.07);

    // Blue-grey colour.
    p.set_color(Color::from_rgba(0.5, 0.65, 0.9, 0.7));

    p
}

fn build_snow() -> Gd<CpuParticles3D> {
    let mut p = CpuParticles3D::new_alloc();
    p.set_emitting(false);
    p.set_amount(150);
    p.set_lifetime(10.0);
    p.set_use_local_coordinates(false);

    // Emit from a sphere centred above the player.
    p.set_emission_shape(EmissionShape::SPHERE);
    p.set_emission_sphere_radius(25.0);
    p.set_position(Vector3::new(0.0, 15.0, 0.0));

    // Drift gently downward (local -Y).
    p.set_direction(Vector3::new(0.0, -1.0, 0.0));
    p.set_spread(60.0);         // wide spread for drifting effect
    p.set_gravity(Vector3::ZERO);

    // Slow drift 0.5–2.0 m/s.
    p.set_param_min(Parameter::INITIAL_LINEAR_VELOCITY, 0.5);
    p.set_param_max(Parameter::INITIAL_LINEAR_VELOCITY, 2.0);

    // Gentle spin.
    p.set_param_min(Parameter::ANGULAR_VELOCITY, -60.0);
    p.set_param_max(Parameter::ANGULAR_VELOCITY, 60.0);

    // Slightly larger flakes.
    p.set_param_min(Parameter::SCALE, 0.08);
    p.set_param_max(Parameter::SCALE, 0.18);

    // White, semi-transparent.
    p.set_color(Color::from_rgba(0.92, 0.95, 1.0, 0.85));

    p
}

// Pure float smoothstep (not in std).
#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
