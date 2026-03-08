// Terrain surface shader.
// Vertices are pre-placed on the sphere by Rust — no vertex displacement here.
// Fragment stage blends colours by altitude and slope.
shader_type spatial;
render_mode diffuse_burley, specular_schlick_ggx;

// ── Tuning ──────────────────────────────────────────────────────────────────
uniform float planet_radius : hint_range(100.0, 200000.0) = 20000.0;

// Altitude thresholds (metres above base radius)
uniform float alt_sea       : hint_range(0.0, 2000.0) = 0.0;
uniform float alt_beach     : hint_range(0.0, 2000.0) = 60.0;
uniform float alt_grass_end : hint_range(0.0, 2000.0) = 200.0;
uniform float alt_rock_end  : hint_range(0.0, 2000.0) = 380.0;
uniform float alt_snow      : hint_range(0.0, 2000.0) = 420.0;

// Slope steepness at which rock overrides grass (0=flat, 1=vertical)
uniform float slope_rock_start : hint_range(0.0, 1.0) = 0.35;
uniform float slope_rock_full  : hint_range(0.0, 1.0) = 0.65;

// Biome colours
uniform vec4 color_deep_water   : source_color = vec4(0.03, 0.12, 0.38, 1.0);
uniform vec4 color_shallow_water: source_color = vec4(0.06, 0.28, 0.60, 1.0);
uniform vec4 color_sand         : source_color = vec4(0.76, 0.70, 0.50, 1.0);
uniform vec4 color_grass        : source_color = vec4(0.18, 0.48, 0.10, 1.0);
uniform vec4 color_rock         : source_color = vec4(0.40, 0.36, 0.30, 1.0);
uniform vec4 color_snow         : source_color = vec4(0.92, 0.96, 1.00, 1.0);

// ── Varyings ─────────────────────────────────────────────────────────────────
varying vec3 world_pos;
varying vec3 world_normal;

// ── Vertex ───────────────────────────────────────────────────────────────────
void vertex() {
    world_pos    = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
    world_normal = normalize((MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz);
}

// ── Fragment ──────────────────────────────────────────────────────────────────
void fragment() {
    float radius   = length(world_pos);
    float altitude = radius - planet_radius;

    // "sphere outward" normal at this fragment
    vec3 sphere_up = normalize(world_pos);

    // Slope: 0 = flat ground (normal == sphere_up), 1 = cliff
    float slope = 1.0 - clamp(dot(world_normal, sphere_up), 0.0, 1.0);

    // ── Altitude-based biome blend ────────────────────────────────────────
    // Deep water → shallow water
    float t0 = smoothstep(-100.0, alt_sea, altitude);
    vec3 albedo = mix(color_deep_water.rgb, color_shallow_water.rgb, t0);

    // Shallow water → sand
    float t1 = smoothstep(alt_sea, alt_beach, altitude);
    albedo = mix(albedo, color_sand.rgb, t1);

    // Sand → grass
    float t2 = smoothstep(alt_beach, alt_beach + 30.0, altitude);
    albedo = mix(albedo, color_grass.rgb, t2);

    // Grass → rock (high altitude)
    float t3 = smoothstep(alt_grass_end, alt_rock_end, altitude);
    albedo = mix(albedo, color_rock.rgb, t3);

    // Rock → snow
    float t4 = smoothstep(alt_rock_end, alt_snow, altitude);
    albedo = mix(albedo, color_snow.rgb, t4);

    // ── Slope override: steep faces show rock regardless of altitude ──────
    float slope_t = smoothstep(slope_rock_start, slope_rock_full, slope);
    albedo = mix(albedo, color_rock.rgb, slope_t);

    // Small ambient occlusion hint from slope (valleys slightly darker)
    float ao = 1.0 - slope * 0.3;

    ALBEDO    = albedo * ao;
    ROUGHNESS = 0.9;
    METALLIC  = 0.0;
}
