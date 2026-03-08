## World bootstrap — holds the player frozen until terrain collision is ready.
extends Node3D

@onready var terrain  : Node3D  = $TerrainManager
@onready var player   : Node3D  = $Player
@onready var label    : Label   = $LoadingUI/Label

func _ready() -> void:
	# Keep player frozen so it can't fall through ungenerated terrain.
	player.set_physics_process(false)
	player.visible = false

func _process(_delta: float) -> void:
	if terrain.is_terrain_ready():
		player.set_physics_process(true)
		player.visible = true
		label.visible = false
		set_process(false)   # stop polling once ready
