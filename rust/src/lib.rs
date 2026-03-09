use godot::prelude::*;

mod chunk;
mod foliage_system;
mod noise_gen;
mod planet_math;
mod terrain_manager;
mod weather_system;

// Classes are registered automatically by #[derive(GodotClass)] in each module.

struct GodotTerrainExt;

#[gdextension]
unsafe impl ExtensionLibrary for GodotTerrainExt {}
