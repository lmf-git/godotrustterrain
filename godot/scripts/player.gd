## FPS player for a spherical planet.
## Gravity always points toward planet_center.
## Mouse look uses rotate_object_local so yaw is always around the local UP axis.
## P key toggles spectator / orbit mode.
extends CharacterBody3D

# ── Settings ──────────────────────────────────────────────────────────────────
const WALK_SPEED    : float = 10.0
const SPRINT_SPEED  : float = 22.0
const JUMP_IMPULSE  : float = 8.0
const GRAVITY       : float = 9.8
const MOUSE_SENS    : float = 0.002
const ALIGN_SPEED   : float = 15.0

const ORBIT_SENS    : float = 0.004   # radians per pixel in spectator
const ZOOM_FACTOR   : float = 0.10    # fractional radius change per scroll tick

# ── Planet reference ──────────────────────────────────────────────────────────
@export var planet_center : Vector3 = Vector3.ZERO
@export var planet_radius : float   = 20000.0

# ── Node references ───────────────────────────────────────────────────────────
@onready var head   : Node3D   = $Head
@onready var camera : Camera3D = $Head/Camera3D

# ── FPS state ─────────────────────────────────────────────────────────────────
var pitch : float = 0.0

# ── Spectator / orbit state ───────────────────────────────────────────────────
var spectator     : bool  = false
var spec_radius   : float = 0.0   # metres from planet_center
var spec_yaw      : float = 0.0   # longitude (radians)
var spec_pitch    : float = 0.0   # latitude  (radians)

# =============================================================================
func _ready() -> void:
	Input.set_mouse_mode(Input.MOUSE_MODE_CAPTURED)

func _unhandled_input(event: InputEvent) -> void:
	# P key: toggle spectator mode
	if event is InputEventKey and event.pressed and not event.echo \
			and event.keycode == KEY_P:
		_toggle_spectator()
		return

	if spectator:
		_spectator_input(event)
		return

	# ── FPS mouse look ────────────────────────────────────────────────────────
	if event is InputEventMouseMotion and \
	   Input.get_mouse_mode() == Input.MOUSE_MODE_CAPTURED:
		rotate_object_local(Vector3.UP, -event.relative.x * MOUSE_SENS)
		pitch = clamp(pitch - event.relative.y * MOUSE_SENS, -PI * 0.45, PI * 0.45)
		head.rotation.x = pitch

	if event.is_action_pressed("ui_cancel"):
		Input.set_mouse_mode(Input.MOUSE_MODE_VISIBLE)

func _spectator_input(event: InputEvent) -> void:
	if event is InputEventMouseMotion and \
	   Input.get_mouse_mode() == Input.MOUSE_MODE_CAPTURED:
		spec_yaw   -= event.relative.x * ORBIT_SENS
		spec_pitch  = clamp(spec_pitch - event.relative.y * ORBIT_SENS,
							-PI * 0.49, PI * 0.49)

	if event is InputEventMouseButton and event.pressed:
		match event.button_index:
			MOUSE_BUTTON_WHEEL_UP:
				spec_radius = max(spec_radius * (1.0 - ZOOM_FACTOR),
								  planet_radius * 1.05)
			MOUSE_BUTTON_WHEEL_DOWN:
				spec_radius *= (1.0 + ZOOM_FACTOR)

	if event.is_action_pressed("ui_cancel"):
		Input.set_mouse_mode(Input.MOUSE_MODE_VISIBLE)

func _physics_process(delta: float) -> void:
	if spectator:
		_spectator_process()
		return

	var planet_up := _planet_up()
	up_direction = planet_up
	_align_to_surface(planet_up, delta)

	if not is_on_floor():
		velocity -= planet_up * GRAVITY * delta

	if is_on_floor() and Input.is_action_just_pressed("jump"):
		velocity += planet_up * JUMP_IMPULSE

	var speed : float = SPRINT_SPEED if Input.is_action_pressed("sprint") else WALK_SPEED
	var input := Vector2(
		Input.get_action_strength("move_right") - Input.get_action_strength("move_left"),
		Input.get_action_strength("move_back")  - Input.get_action_strength("move_forward")
	)

	var move_dir := Vector3.ZERO
	if input != Vector2.ZERO:
		input = input.normalized()
		var cam_fwd   := -head.global_transform.basis.z
		var cam_right :=  head.global_transform.basis.x
		cam_fwd   = (cam_fwd   - planet_up * cam_fwd.dot(planet_up)).normalized()
		cam_right = (cam_right - planet_up * cam_right.dot(planet_up)).normalized()
		move_dir  = (cam_fwd * -input.y + cam_right * input.x).normalized()

	var vert  := planet_up * velocity.dot(planet_up)
	var horiz := velocity - vert
	if move_dir != Vector3.ZERO:
		horiz = horiz.lerp(move_dir * speed, clamp(delta * 14.0, 0.0, 1.0))
	else:
		horiz = horiz.lerp(Vector3.ZERO,     clamp(delta * 18.0, 0.0, 1.0))
	velocity = horiz + vert

	move_and_slide()

# ── Spectator mode ────────────────────────────────────────────────────────────

func _toggle_spectator() -> void:
	spectator = !spectator
	if spectator:
		velocity = Vector3.ZERO
		# Convert current world position to spherical coordinates relative to planet.
		var offset := global_position - planet_center
		spec_radius = offset.length()
		spec_yaw    = atan2(offset.x, offset.z)
		spec_pitch  = asin(clamp(offset.y / max(spec_radius, 0.001), -1.0, 1.0))
	else:
		# Restore FPS head tilt.
		head.rotation.x = pitch

func _spectator_process() -> void:
	velocity = Vector3.ZERO

	# Spherical → Cartesian.
	var x := spec_radius * cos(spec_pitch) * sin(spec_yaw)
	var y := spec_radius * sin(spec_pitch)
	var z := spec_radius * cos(spec_pitch) * cos(spec_yaw)
	global_position = planet_center + Vector3(x, y, z)

	# Point the camera toward the planet center.
	head.rotation = Vector3.ZERO
	var to_planet := planet_center - global_position
	var up_hint   := Vector3.UP \
		if abs(to_planet.normalized().dot(Vector3.UP)) < 0.98 \
		else Vector3.RIGHT
	look_at(planet_center, up_hint)

# ── Helpers ───────────────────────────────────────────────────────────────────

func _planet_up() -> Vector3:
	return (global_position - planet_center).normalized()

func _align_to_surface(target_up: Vector3, delta: float) -> void:
	var current_up := global_transform.basis.y
	var axis := current_up.cross(target_up)
	if axis.length_squared() < 1e-6:
		return
	var angle   := current_up.angle_to(target_up)
	var max_rot := ALIGN_SPEED * delta
	rotate(axis.normalized(), min(angle, max_rot))
