// Volumetric cloud layer — raymarched through a spherical shell between
// cloud_inner_radius and cloud_outer_radius. The hosting SphereMesh sits at
// cloud_outer_radius and acts as a bounding proxy; every fragment generates a
// ray from the camera through that surface point and integrates density through
// the cloud band.
shader_type spatial;
render_mode blend_mix, depth_draw_never, cull_disabled, unshaded;

uniform float cloud_inner_radius : hint_range(10000.0, 250000.0) = 22200.0;
uniform float cloud_outer_radius : hint_range(10000.0, 250000.0) = 23200.0;

uniform float cloud_coverage : hint_range(0.0, 1.0) = 0.40;
uniform float cloud_speed    : hint_range(0.0, 5.0) = 0.60;
uniform float cloud_opacity  : hint_range(0.0, 1.0) = 0.88;

uniform vec4 cloud_color_light : source_color = vec4(1.00, 1.00, 1.00, 1.0);
uniform vec4 cloud_color_dark  : source_color = vec4(0.38, 0.43, 0.52, 1.0);

// Driven each frame by WeatherSystem — direction FROM planet surface TOWARD the sun.
// Defaults to "noon" if not set.
uniform vec3 sun_direction  = vec3(0.0, 1.0, 0.0);
uniform vec4 sun_color      : source_color = vec4(1.00, 0.95, 0.85, 1.0);

// Direction toward the moon (for night-side ambient tinting).
uniform vec3 moon_direction = vec3(0.0, -1.0, 0.0);
uniform vec4 moon_color     : source_color = vec4(0.35, 0.40, 0.55, 1.0);

// World-space position of this mesh vertex — used to reconstruct the ray direction.
varying vec3 world_pos;

// ── Noise ─────────────────────────────────────────────────────────────────────

float hash3(vec3 p) {
    p = fract(p * vec3(443.8975, 397.2973, 491.1871));
    p += dot(p.zyx, p.xyz + 19.19);
    return fract(p.x * p.y * p.z);
}

float vnoise(vec3 p) {
    vec3 i = floor(p);
    vec3 f = fract(p);
    vec3 u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(hash3(i),               hash3(i+vec3(1,0,0)), u.x),
            mix(hash3(i+vec3(0,1,0)),   hash3(i+vec3(1,1,0)), u.x), u.y),
        mix(mix(hash3(i+vec3(0,0,1)),   hash3(i+vec3(1,0,1)), u.x),
            mix(hash3(i+vec3(0,1,1)),   hash3(i+vec3(1,1,1)), u.x), u.y),
        u.z);
}

float fbm(vec3 p) {
    float v = 0.0, a = 0.50;
    for (int i = 0; i < 5; i++) {
        v += a * vnoise(p);
        p *= 2.07; a *= 0.48;
    }
    return v;
}

// ── Ray / sphere ──────────────────────────────────────────────────────────────

vec2 ray_sphere(vec3 ro, vec3 rd, float r) {
    float b = dot(ro, rd);
    float c = dot(ro, ro) - r * r;
    float d = b * b - c;
    if (d < 0.0) return vec2(-1e9, -1e9);
    float s = sqrt(d);
    return vec2(-b - s, -b + s);
}

// ── Vertex ────────────────────────────────────────────────────────────────────

void vertex() {
    world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

// ── Fragment ──────────────────────────────────────────────────────────────────

void fragment() {
    vec3  ro    = CAMERA_POSITION_WORLD;
    vec3  rd    = normalize(world_pos - ro);
    float cam_r = length(ro);

    vec2 outer = ray_sphere(ro, rd, cloud_outer_radius);
    vec2 inner = ray_sphere(ro, rd, cloud_inner_radius);

    float t0, t1;

    if (cam_r < cloud_inner_radius) {
        // Camera below cloud layer.
        if (inner.y < 0.0 || outer.y < 0.0) discard;
        t0 = max(0.0, inner.y);
        t1 = outer.y;

    } else if (cam_r < cloud_outer_radius) {
        // Camera inside the cloud layer.
        t0 = 0.0;
        float t_inner_fwd = (inner.x > 0.0) ? inner.x : 1e9;
        t1 = min(outer.y, t_inner_fwd);

    } else {
        // Camera above cloud layer.
        if (outer.x < 0.0) discard;
        t0 = outer.x;
        t1 = (inner.x > 0.0 && inner.x < outer.y) ? inner.x : outer.y;
    }

    if (t0 >= t1 || t1 <= 0.0) discard;

    // Cap to 3× layer thickness to bound cost on tangent rays.
    float layer = cloud_outer_radius - cloud_inner_radius;
    t1 = min(t1, t0 + layer * 3.0);

    // ── Volumetric integration ────────────────────────────────────────────────
    const int STEPS = 16;
    float step_size = (t1 - t0) / float(STEPS);
    float extinction = 0.0;
    // Approximate in-scattering aligned with sun: brighter when ray aims toward sun.
    float sun_scatter = 0.0;
    float anim        = TIME * cloud_speed * 0.00004;

    for (int i = 0; i < STEPS; i++) {
        float t = t0 + (float(i) + 0.5) * step_size;
        vec3  p = ro + rd * t;

        // Height gradient: fades at top and bottom edges for rounded cloud shapes.
        float h = (length(p) - cloud_inner_radius) / layer;
        h = clamp(h, 0.0, 1.0);
        float height_fade = smoothstep(0.0, 0.25, h) * smoothstep(1.0, 0.72, h);

        vec3  sp  = normalize(p) * 3.8 + vec3(anim, anim * 0.37, 0.0);
        float raw = fbm(sp);
        float d   = smoothstep(1.0 - cloud_coverage, 1.0, raw) * height_fade;

        // Beer-Lambert: scale so a full 1000 m column gives ~90% opacity.
        float step_ext = d * step_size * 0.0035;
        extinction  += step_ext;
        // Henyey-Greenstein-ish forward scatter: more light where ray ≈ sun direction.
        float phase  = max(0.0, dot(rd, sun_direction));
        sun_scatter += d * step_ext * (0.5 + 1.5 * phase * phase);
    }

    float cloud_alpha = 1.0 - exp(-extinction);
    if (cloud_alpha < 0.02) discard;

    // ── Lighting from actual sun and moon ─────────────────────────────────────
    // sun_dot > 0: sun-lit side.  moon_dot > 0: moon-lit side.
    vec3 surf_normal = normalize(world_pos);

    float sun_dot  = dot(surf_normal, sun_direction);
    float moon_dot = dot(surf_normal, moon_direction);

    // Diffuse top-lighting from sun.
    float sun_diff  = clamp(sun_dot  * 0.7 + 0.3, 0.0, 1.0);
    // Faint moon ambient on the night side.
    float moon_diff = clamp(moon_dot * 0.5 + 0.15, 0.0, 1.0) * clamp(-sun_dot + 0.2, 0.0, 1.0);

    vec3 lit = cloud_color_light.rgb * sun_diff  * sun_color.rgb
             + cloud_color_dark.rgb  * moon_diff * moon_color.rgb;

    // Add in-scattered sun glow (silver lining / god rays).
    lit += sun_color.rgb * sun_scatter * 0.4;

    // Dark underside: cloud bases lit only by ambient skylight.
    float underside = 1.0 - clamp(sun_dot + 0.4, 0.0, 1.0);
    lit  = mix(lit, cloud_color_dark.rgb * 0.5, underside * 0.5);

    ALBEDO = clamp(lit, 0.0, 1.0);
    ALPHA  = clamp(cloud_alpha * cloud_opacity, 0.0, 1.0);
}
