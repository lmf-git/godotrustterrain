// Animated volumetric cloud shell — spherical FBM noise layer orbiting the planet.
// Rendered on a SphereMesh slightly above max terrain height.
// render_mode: alpha blended, depth-tested but never writes depth, visible from inside.
shader_type spatial;
render_mode blend_mix, depth_draw_never, cull_disabled, unshaded;

uniform float planet_radius : hint_range(100.0, 200000.0) = 20000.0;
uniform float cloud_radius  : hint_range(100.0, 250000.0) = 22500.0;

// 0 = clear sky, 1 = fully overcast.
uniform float cloud_coverage : hint_range(0.0, 1.0) = 0.4;

// Animation speed (world-units per second of noise scroll).
uniform float cloud_speed : hint_range(0.0, 10.0) = 0.6;

// Overall cloud opacity at full coverage.
uniform float cloud_opacity : hint_range(0.0, 1.0) = 0.85;

// Base cloud colour (lit from sun direction approximated by a simple gradient).
uniform vec4  cloud_color_light : source_color = vec4(1.0, 1.0, 1.0, 1.0);
uniform vec4  cloud_color_dark  : source_color = vec4(0.55, 0.60, 0.65, 1.0);

// Godot built-in time.
uniform float time_offset = 0.0; // driven by WeatherSystem each frame

varying vec3 sphere_pos;  // unit-sphere surface point (for FBM input)

// ── helpers ──────────────────────────────────────────────────────────────────

float hash(vec3 p) {
    p = fract(p * vec3(443.8975, 397.2973, 491.1871));
    p += dot(p.zyx, p.xyz + 19.19);
    return fract(p.x * p.y * p.z);
}

float noise3(vec3 p) {
    vec3 i = floor(p);
    vec3 f = fract(p);
    vec3 u = f * f * (3.0 - 2.0 * f);

    return mix(
        mix(mix(hash(i),               hash(i + vec3(1,0,0)), u.x),
            mix(hash(i + vec3(0,1,0)), hash(i + vec3(1,1,0)), u.x), u.y),
        mix(mix(hash(i + vec3(0,0,1)), hash(i + vec3(1,0,1)), u.x),
            mix(hash(i + vec3(0,1,1)), hash(i + vec3(1,1,1)), u.x), u.y),
        u.z);
}

// 5-octave FBM on the sphere surface.
float fbm_clouds(vec3 p) {
    float v = 0.0;
    float a = 0.5;
    float freq = 1.0;
    for (int i = 0; i < 5; i++) {
        v += a * noise3(p * freq);
        freq *= 2.1;
        a    *= 0.48;
    }
    return v;
}

// ── vertex ────────────────────────────────────────────────────────────────────

void vertex() {
    // Unit sphere direction for this vertex (independent of shell radius).
    sphere_pos = normalize((MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz);
}

// ── fragment ──────────────────────────────────────────────────────────────────

void fragment() {
    // Animate noise by scrolling along one axis with time.
    float t  = (TIME + time_offset) * cloud_speed * 0.0001;
    vec3  sp = sphere_pos + vec3(t, t * 0.4, 0.0);

    float raw     = fbm_clouds(sp * 3.5);
    // Remap: coverage pushes the threshold down → more cloud visible.
    float density = smoothstep(1.0 - cloud_coverage, 1.0, raw);

    if (density < 0.01) discard;

    // Simple sun shading: brighter toward +Y (approximate sun direction).
    float sun_d = clamp(dot(sphere_pos, vec3(0.0, 1.0, 0.0)) * 0.5 + 0.7, 0.0, 1.0);
    vec3  col   = mix(cloud_color_dark.rgb, cloud_color_light.rgb, sun_d);

    ALBEDO   = col;
    ALPHA    = density * cloud_opacity;
}
