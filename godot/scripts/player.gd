## FPS player for a spherical planet.
## Gravity always points toward planet_center.
## Mouse look uses rotate_object_local so yaw is always around the local UP axis.
extends CharacterBody3D

# ── Settings ──────────────────────────────────────────────────────────────────
const WALK_SPEED    : float = 10.0
const SPRINT_SPEED  : float = 22.0
const JUMP_IMPULSE  : float = 8.0
const GRAVITY       : float = 9.8
const MOUSE_SENS    : float = 0.002
const ALIGN_SPEED   : float = 15.0   # How fast the body snaps upright (rad/s)

# ── Planet reference ──────────────────────────────────────────────────────────
## World-space position of the planet centre (origin by default).
@export var planet_center : Vector3 = Vector3.ZERO
## Must match TerrainManager.planet_radius.
@export var planet_radius : float = 20000.0

# ── Node references ───────────────────────────────────────────────────────────
@onready var head   : Node3D  = $Head
@onready var camera : Camera3D = $Head/Camera3D

# ── State ─────────────────────────────────────────────────────────────────────
var pitch : float = 0.0

# =============================================================================
func _ready() -> void:
	Input.set_mouse_mode(Input.MOUSE_MODE_CAPTURED)
	# Spawn on north-pole surface, slightly above ground.
	global_position = Vector3(0.0, planet_radius + 3.0, 0.0)

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventMouseMotion and \
	   Input.get_mouse_mode() == Input.MOUSE_MODE_CAPTURED:
		# Yaw: rotate the whole body around its local UP (always aligned to sphere).
		rotate_object_local(Vector3.UP, -event.relative.x * MOUSE_SENS)
		# Pitch: tilt the head only.
		pitch = clamp(pitch - event.relative.y * MOUSE_SENS,
					  -PI * 0.45, PI * 0.45)
		head.rotation.x = pitch

	if event.is_action_pressed("ui_cancel"):
		Input.set_mouse_mode(Input.MOUSE_MODE_VISIBLE)

func _physics_process(delta: float) -> void:
	var planet_up := _planet_up()

	# Tell CharacterBody3D which way is "up" so is_on_floor() works on a sphere.
	up_direction = planet_up

	# ── 1. Align body's local Y to the planet surface normal ─────────────
	_align_to_surface(planet_up, delta)

	# ── 2. Gravity ────────────────────────────────────────────────────────
	if not is_on_floor():
		velocity -= planet_up * GRAVITY * delta

	# ── 3. Jump ───────────────────────────────────────────────────────────
	if is_on_floor() and Input.is_action_just_pressed("jump"):
		velocity += planet_up * JUMP_IMPULSE

	# ── 4. Horizontal movement ────────────────────────────────────────────
	var speed : float = SPRINT_SPEED if Input.is_action_pressed("sprint") else WALK_SPEED

	var input := Vector2(
		Input.get_action_strength("move_right") - Input.get_action_strength("move_left"),
		Input.get_action_strength("move_back")  - Input.get_action_strength("move_forward")
	)

	var move_dir := Vector3.ZERO
	if input != Vector2.ZERO:
		input = input.normalized()
		# Forward/right from camera, projected onto the surface tangent plane.
		var cam_fwd   := -head.global_transform.basis.z
		var cam_right :=  head.global_transform.basis.x
		cam_fwd   = (cam_fwd   - planet_up * cam_fwd.dot(planet_up)).normalized()
		cam_right = (cam_right - planet_up * cam_right.dot(planet_up)).normalized()
		move_dir  = (cam_fwd * -input.y + cam_right * input.x).normalized()

	# Smoothly accelerate/decelerate horizontal velocity.
	var vert  := planet_up * velocity.dot(planet_up)
	var horiz := velocity - vert
	if move_dir != Vector3.ZERO:
		horiz = horiz.lerp(move_dir * speed, clamp(delta * 14.0, 0.0, 1.0))
	else:
		horiz = horiz.lerp(Vector3.ZERO,     clamp(delta * 18.0, 0.0, 1.0))
	velocity = horiz + vert

	move_and_slide()

# ── Helpers ───────────────────────────────────────────────────────────────────

func _planet_up() -> Vector3:
	return (global_position - planet_center).normalized()

func _align_to_surface(target_up: Vector3, delta: float) -> void:
	var current_up := global_transform.basis.y
	var axis := current_up.cross(target_up)
	if axis.length_squared() < 1e-6:
		return
	var angle := current_up.angle_to(target_up)
	var max_rot := ALIGN_SPEED * delta
	rotate(axis.normalized(), min(angle, max_rot))
