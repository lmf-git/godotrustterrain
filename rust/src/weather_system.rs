/// WeatherSystem — noise-driven weather with CpuParticles3D precipitation.
///
/// Samples PlanetNoise slowly over time to evolve cloud coverage globally.
/// Drives the cloud shell shader uniforms (cloud_coverage, sun_direction,
/// moon_direction) and spawns rain/snow particle systems parented to the player
/// so they always fall around the player regardless of planet position.
use std::sync::Arc;

use godot::classes::{
    CpuParticles3D, DirectionalLight3D, INode3D, Node3D, ShaderMaterial,
    cpu_particles_3d::{EmissionShape, Parameter},
};
use godot::prelude::*;

use crate::noise_gen::PlanetNoise;

const WEATHER_DRIFT_SCALE: f64 = 0.00003;

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct WeatherSystem {
    base: Base<Node3D>,

    /// NodePath to the player (Node3D) — particles follow this node.
    #[export]
    player_path: NodePath,

    /// ShaderMaterial on the cloud SphereMesh.
    #[export]
    cloud_material: Option<Gd<ShaderMaterial>>,

    /// NodePath to the DirectionalLight3D acting as the sun.
    #[export]
    sun_path: NodePath,

    /// Must match TerrainManager planet_radius.
    #[export]
    planet_radius: f64,

    /// Noise seed.
    #[export]
    weather_seed: u32,

    /// How quickly cloud coverage changes.
    #[export]
    weather_speed: f32,

    // ── internal ──
    noise: Option<Arc<PlanetNoise>>,
    time: f64,
    coverage: f32,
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
            sun_path: NodePath::default(),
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
        let noise = Arc::new(PlanetNoise::new(self.weather_seed, 1.5, 1.0));
        self.noise = Some(noise);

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

        // Follow player so particles fall around them anywhere on the planet.
        let player_transform = self.player_global_transform();
        self.base_mut().set_global_transform(player_transform);

        // ── sun / moon directions ────────────────────────────────────────────
        // In Godot a DirectionalLight3D shines along its local -Z axis, so the
        // world-space direction TOWARD the light is +global_basis.z.
        let sun_dir = self.sun_world_direction();
        // Moon is modelled as the antipodal light source.
        let moon_dir = -sun_dir;

        if let Some(mat) = &mut self.cloud_material {
            mat.set_shader_parameter("sun_direction",  &sun_dir.to_variant());
            mat.set_shader_parameter("moon_direction", &moon_dir.to_variant());
        }

        // ── evolve coverage via noise ────────────────────────────────────────
        let sample = [self.time * WEATHER_DRIFT_SCALE, 0.0, 0.0];
        let raw_coverage = if let Some(noise) = &self.noise {
            noise.height_at(sample) as f32
        } else {
            0.4
        };

        let smooth_rate = (delta as f32) * 0.3;
        self.coverage += (raw_coverage - self.coverage) * smooth_rate;
        self.coverage = self.coverage.clamp(0.0, 1.0);

        if let Some(mat) = &mut self.cloud_material {
            mat.set_shader_parameter("cloud_coverage", &self.coverage.to_variant());
        }

        // ── precipitation ────────────────────────────────────────────────────
        let rain_intensity = smoothstep(0.55, 0.80, self.coverage);
        let snow_intensity = smoothstep(0.70, 0.95, self.coverage);
        self.update_particles(rain_intensity, snow_intensity);
    }
}

impl WeatherSystem {
    fn player_global_transform(&self) -> Transform3D {
        if !self.player_path.is_empty() {
            if let Some(node) = self.base().get_node_or_null(&self.player_path) {
                if let Ok(n3d) = node.try_cast::<Node3D>() {
                    return n3d.get_global_transform();
                }
            }
        }
        Transform3D::IDENTITY.translated(Vector3::new(0.0, self.planet_radius as f32 + 2.0, 0.0))
    }

    /// Returns the normalised world-space direction pointing TOWARD the sun.
    /// Falls back to (0, 1, 0) (noon) if the sun node isn't set or found.
    fn sun_world_direction(&self) -> Vector3 {
        if !self.sun_path.is_empty() {
            if let Some(node) = self.base().get_node_or_null(&self.sun_path) {
                if let Ok(light) = node.try_cast::<DirectionalLight3D>() {
                    // DirectionalLight3D shines along local -Z, so toward-light = +global Z.
                    return light.get_global_transform().basis.col_c().normalized();
                }
            }
        }
        Vector3::new(0.0, 1.0, 0.0)
    }

    fn update_particles(&mut self, rain_t: f32, snow_t: f32) {
        if let Some(rain) = &mut self.rain {
            let emitting = rain_t > 0.01;
            rain.set_emitting(emitting);
            if emitting {
                rain.set_amount((rain_t * 600.0).max(1.0) as i32);
            }
        }
        if let Some(snow) = &mut self.snow {
            let emitting = snow_t > 0.01;
            snow.set_emitting(emitting);
            if emitting {
                snow.set_amount((snow_t * 200.0).max(1.0) as i32);
            }
        }
    }
}

fn build_rain() -> Gd<CpuParticles3D> {
    let mut p = CpuParticles3D::new_alloc();
    p.set_emitting(false);
    p.set_amount(400);
    p.set_lifetime(2.5);
    p.set_fixed_fps(0);
    p.set_use_local_coordinates(false);

    p.set_emission_shape(EmissionShape::BOX);
    p.set_emission_box_extents(Vector3::new(30.0, 0.5, 30.0));
    p.set_position(Vector3::new(0.0, 20.0, 0.0));

    p.set_direction(Vector3::new(0.0, -1.0, 0.0));
    p.set_spread(5.0);
    p.set_gravity(Vector3::ZERO);

    p.set_param_min(Parameter::INITIAL_LINEAR_VELOCITY, 18.0);
    p.set_param_max(Parameter::INITIAL_LINEAR_VELOCITY, 24.0);
    p.set_param_min(Parameter::SCALE, 0.04);
    p.set_param_max(Parameter::SCALE, 0.07);
    p.set_color(Color::from_rgba(0.5, 0.65, 0.9, 0.7));

    p
}

fn build_snow() -> Gd<CpuParticles3D> {
    let mut p = CpuParticles3D::new_alloc();
    p.set_emitting(false);
    p.set_amount(150);
    p.set_lifetime(10.0);
    p.set_use_local_coordinates(false);

    p.set_emission_shape(EmissionShape::SPHERE);
    p.set_emission_sphere_radius(25.0);
    p.set_position(Vector3::new(0.0, 15.0, 0.0));

    p.set_direction(Vector3::new(0.0, -1.0, 0.0));
    p.set_spread(60.0);
    p.set_gravity(Vector3::ZERO);

    p.set_param_min(Parameter::INITIAL_LINEAR_VELOCITY, 0.5);
    p.set_param_max(Parameter::INITIAL_LINEAR_VELOCITY, 2.0);
    p.set_param_min(Parameter::ANGULAR_VELOCITY, -60.0);
    p.set_param_max(Parameter::ANGULAR_VELOCITY, 60.0);
    p.set_param_min(Parameter::SCALE, 0.08);
    p.set_param_max(Parameter::SCALE, 0.18);
    p.set_color(Color::from_rgba(0.92, 0.95, 1.0, 0.85));

    p
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
