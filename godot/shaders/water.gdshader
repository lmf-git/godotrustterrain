// Ocean sphere shader.
// Applied to a SphereMesh at radius = planet_radius + sea_level.
// Renders from both sides (cull_disabled) so it looks correct from underwater.
shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_disabled, diffuse_burley, specular_schlick_ggx;

uniform float planet_radius : hint_range(100.0, 200000.0) = 20000.0;
uniform float sea_level     : hint_range(0.0, 2000.0)     = 50.0;

uniform vec4  color_deep    : source_color = vec4(0.02, 0.10, 0.36, 0.88);
uniform vec4  color_shallow : source_color = vec4(0.04, 0.26, 0.58, 0.72);

// Wave normal animation speed and scale
uniform float wave_speed    : hint_range(0.0, 2.0) = 0.4;
uniform float wave_scale    : hint_range(0.0, 10.0) = 3.0;
uniform float roughness     : hint_range(0.0, 1.0) = 0.05;
uniform float metallic      : hint_range(0.0, 1.0) = 0.0;

varying vec3  world_pos;
varying vec3  world_normal;

// ── Vertex ───────────────────────────────────────────────────────────────────
void vertex() {
    world_pos    = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
    world_normal = normalize((MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz);
}

// ── Helpers ───────────────────────────────────────────────────────────────────
// Simple hash for procedural wave normals (no texture needed)
vec2 hash2(vec2 p) {
    p = vec2(dot(p, vec2(127.1, 311.7)), dot(p, vec2(269.5, 183.3)));
    return -1.0 + 2.0 * fract(sin(p) * 43758.5453123);
}

float smoothnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(dot(hash2(i + vec2(0,0)), f - vec2(0,0)),
                   dot(hash2(i + vec2(1,0)), f - vec2(1,0)), u.x),
               mix(dot(hash2(i + vec2(0,1)), f - vec2(0,1)),
                   dot(hash2(i + vec2(1,1)), f - vec2(1,1)), u.x), u.y);
}

// ── Fragment ──────────────────────────────────────────────────────────────────
void fragment() {
    // Spherical UV from world position for wave animation
    vec3 sphere_up = normalize(world_pos);

    // Two-layer wave offset using TIME
    float t = TIME * wave_speed;
    // Build two orthogonal tangent vectors on the sphere
    vec3 ref_v = abs(sphere_up.y) < 0.99 ? vec3(0,1,0) : vec3(1,0,0);
    vec3 tang1 = normalize(cross(sphere_up, ref_v));
    vec3 tang2 = cross(sphere_up, tang1);

    vec2 uv1 = vec2(dot(world_pos, tang1), dot(world_pos, tang2)) * wave_scale * 0.0001;
    vec2 uv2 = uv1 * 1.4 + vec2(0.2, 0.3);

    float w1 = smoothnoise(uv1 + t * vec2(1.0, 0.7));
    float w2 = smoothnoise(uv2 - t * vec2(0.8, 1.1));

    // Perturb the surface normal slightly for micro-waves
    vec3 wave_normal = normalize(world_normal
        + tang1 * w1 * 0.06
        + tang2 * w2 * 0.06);

    // Fresnel: look straight down = shallow colour, glancing angle = deep colour
    vec3 view_dir = normalize(CAMERA_POSITION_WORLD - world_pos);
    float fresnel = pow(1.0 - clamp(dot(wave_normal, view_dir), 0.0, 1.0), 3.0);

    vec4 water_color = mix(color_shallow, color_deep, fresnel);

    ALBEDO    = water_color.rgb;
    ALPHA     = water_color.a;
    NORMAL    = normalize((VIEW_MATRIX * vec4(wave_normal, 0.0)).xyz);
    ROUGHNESS = roughness;
    METALLIC  = metallic;
    // Specular highlight from the sun
    SPECULAR  = 0.9;
}
