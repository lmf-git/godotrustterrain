## World bootstrap — holds the player frozen until terrain collision is ready,
## then places it 3 m above the actual terrain surface.
##
## Uses call() for TerrainManager-specific methods so that static typing on
## Node3D doesn't cause a compile error for methods unknown to the base class.
extends Node3D

func _ready() -> void:
	$Player.set_physics_process(false)
	$Player.visible = false

func _process(_delta: float) -> void:
	# Wait until all 6 root chunks have collision meshes built.
	if not $TerrainManager.call("is_terrain_ready"):
		return

	# Query the actual noise height at the spawn point (north pole) so the
	# player always starts above the surface, never inside the terrain mesh.
	var planet_r : float = $TerrainManager.get("planet_radius")
	var surface_h : float = $TerrainManager.call("height_at_world",
			Vector3(0.0, planet_r, 0.0))
	$Player.global_position = Vector3(0.0, planet_r + surface_h + 5000.0, 0.0)

	$Player.set_physics_process(true)
	$Player.visible = true
	$LoadingUI/Label.visible = false
	set_process(false)
