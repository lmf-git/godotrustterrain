// Terrain surface shader — triplanar texture sampling by biome altitude/slope.
shader_type spatial;
render_mode diffuse_burley, specular_schlick_ggx;

uniform float planet_radius : hint_range(100.0, 200000.0) = 20000.0;

// Altitude thresholds (metres above base radius)
uniform float alt_sea       : hint_range(0.0, 5000.0) = 400.0;
uniform float alt_beach     : hint_range(0.0, 5000.0) = 470.0;
uniform float alt_grass_end : hint_range(0.0, 5000.0) = 1000.0;
uniform float alt_rock_end  : hint_range(0.0, 5000.0) = 1600.0;
uniform float alt_snow      : hint_range(0.0, 5000.0) = 1800.0;

// Slope steepness at which rock overrides altitude biome
uniform float slope_rock_start : hint_range(0.0, 1.0) = 0.35;
uniform float slope_rock_full  : hint_range(0.0, 1.0) = 0.65;

// Fallback water colour (ocean sphere handles visible water, this is for terrain below sea level)
uniform vec4 color_shallow_water : source_color = vec4(0.06, 0.28, 0.60, 1.0);

// Biome textures (satellite/aerial photos tiled over the surface)
uniform sampler2D tex_sand  : hint_default_white, repeat_enable;
uniform sampler2D tex_grass : hint_default_white, repeat_enable;
uniform sampler2D tex_rock  : hint_default_white, repeat_enable;
uniform sampler2D tex_snow  : hint_default_white, repeat_enable;

// Tiling scale: 0.001 ≈ 1000 m tile, 0.002 ≈ 500 m tile at R=20 km.
uniform float tex_scale : hint_range(0.0001, 0.05) = 0.01;

// CDLOD geomorphing: set per MeshInstance3D via set_instance_shader_parameter().
// morph_t ramps 0→1 as camera distance goes morph_range_start→morph_range_end.
// At t=1 the chunk's odd vertices sit at their parent-LOD interpolated heights,
// making the swap between LOD levels visually seamless.
instance uniform float morph_range_start = 0.0;
instance uniform float morph_range_end   = 1.0;

varying vec3 world_pos;
varying vec3 world_normal;

void vertex() {
    // Pre-morph world position — used for texture sampling so triplanar
    // coordinates don't swim as the morph_t changes each frame.
    vec3 pre_world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;

    // morph_t: 0 = full detail (close), 1 = matches parent LOD (at split threshold).
    float cam_dist = length(CAMERA_POSITION_WORLD - pre_world);
    float morph_t  = clamp(
        (cam_dist - morph_range_start) / max(morph_range_end - morph_range_start, 1.0),
        0.0, 1.0);

    // UV2.x holds the pre-baked radial height delta toward the parent LOD.
    VERTEX += morph_t * UV2.x * normalize(VERTEX);

    // Anchor texture coords to pre-morph position to prevent texture swimming.
    world_pos    = pre_world;
    world_normal = normalize((MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz);
}

// Triplanar: blend XY/XZ/YZ projections of world_pos to avoid UV seams.
vec3 triplanar(sampler2D tex, vec3 pos, vec3 nrm, float scale) {
    vec3 blend = pow(abs(nrm), vec3(4.0));
    blend /= blend.x + blend.y + blend.z;
    return texture(tex, pos.yz * scale).rgb * blend.x
         + texture(tex, pos.xz * scale).rgb * blend.y
         + texture(tex, pos.xy * scale).rgb * blend.z;
}

void fragment() {
    float radius   = length(world_pos);
    float altitude = radius - planet_radius;
    vec3  sphere_up = normalize(world_pos);
    float slope = 1.0 - clamp(dot(world_normal, sphere_up), 0.0, 1.0);

    // Sample all four biome textures via triplanar projection.
    vec3 s_sand  = triplanar(tex_sand,  world_pos, world_normal, tex_scale);
    vec3 s_grass = triplanar(tex_grass, world_pos, world_normal, tex_scale);
    vec3 s_rock  = triplanar(tex_rock,  world_pos, world_normal, tex_scale);
    vec3 s_snow  = triplanar(tex_snow,  world_pos, world_normal, tex_scale);

    // Altitude blend: water color → sand → grass → rock → snow
    float t0 = smoothstep(-200.0, alt_sea,   altitude);
    vec3 albedo = mix(color_shallow_water.rgb, s_sand.rgb, t0);

    float t1 = smoothstep(alt_sea,       alt_beach,     altitude);
    albedo = mix(albedo, s_grass.rgb, t1);

    float t2 = smoothstep(alt_grass_end, alt_rock_end,  altitude);
    albedo = mix(albedo, s_rock.rgb, t2);

    float t3 = smoothstep(alt_rock_end,  alt_snow,      altitude);
    albedo = mix(albedo, s_snow.rgb, t3);

    // Slope override: steep faces show rock regardless of altitude.
    float slope_t = smoothstep(slope_rock_start, slope_rock_full, slope);
    albedo = mix(albedo, s_rock.rgb, slope_t);

    // Polar ice caps: latitude-driven snow regardless of altitude.
    // |sphere_up.y| = 1 at poles, 0 at equator.
    float latitude   = abs(sphere_up.y);
    float polar_snow = smoothstep(0.70, 0.92, latitude);
    albedo = mix(albedo, s_snow.rgb, polar_snow);

    float ao = 1.0 - slope * 0.3;
    ALBEDO    = albedo * ao;
    ROUGHNESS = 0.85;
    METALLIC  = 0.0;
}
