extends Node3D
## What lies on the ground, as Diablo's and Path of Exile's loot (the playtests: "I like to see the
## loot on the ground. I also want a button that will show loot names on the ground"; "If its
## something on the ground ... show the item name at it's location on screen when you are near"):
##
## - each thing drawn where it lies, as its own look (looks.gd's item_mesh, what its icon is drawn
##   from), laid down flat, several on one tile set a little apart;
## - its name over it on the screen, in its rarity's colour on a dark plate: within NEAR tiles of
##   you, or every one within FAR while Alt is held (the "loot_names" key). Names on one tile stack
##   up. A click on one takes it: DuskWorld.take, and the core walks you there first.
##
## What's in a chest, a crate or a counter is the inventory's grid; what's on the ground is only
## here (VISUALS.md §11, Loot on the ground).

const Look = preload("res://look.gd")
const Looks = preload("res://looks.gd")

## Tiles from you within which names show without Alt, and with it.
const NEAR := 2.5
const FAR := 18.0
## Metres from a tile's middle that the stacks on one are laid apart.
const SPREAD := 0.26
## Pixels between names stacked on one tile.
const STACKED := 24.0

## Asked to take a thing: (x, y, slot, def). main.gd's, through DuskWorld.take.
var take: Callable

var _things := PackedInt32Array()  # as last shown: DuskWorld.floor_things()' six numbers each
var _labels := PackedStringArray()
var _meshes: Array[MeshInstance3D] = []
var _names: CanvasLayer
var _plates: Array[Button] = []
var _ids := PackedStringArray()  # each item definition's id, for its look
var _material := ShaderMaterial.new()


func _init() -> void:
	_material.shader = preload("res://shaders/looks.gdshader")
	_material.set_shader_parameter("cuts", false)
	_material.set_shader_parameter("local", true)
	_names = CanvasLayer.new()
	_names.layer = 0  # under every HUD panel: never over the inventory
	add_child(_names)


## The item ids, by definition (DuskWorld.item_ids()).
func start(ids: PackedStringArray) -> void:
	_ids = ids


## Shows what lies on the ground: `things` and `labels` as DuskWorld.floor_things() and
## floor_labels() give them; `me` where you stand (in the world), `camera` to put the names on the
## screen, `all` whether Alt is held, `seen(x, y)` whether you see a tile now.
func show_floors(things: PackedInt32Array, labels: PackedStringArray, me: Vector3, camera: Camera3D,
		all: bool, seen: Callable) -> void:
	if things != _things or labels != _labels:
		_things = things
		_labels = labels
		_lay_out()
	_place_names(me, camera, all, seen)


## Each stack's look, laid down on its tile: its depth now its height, resting on the floor,
## turned by its place.
func _lay_out() -> void:
	var n := _things.size() / 6
	var on_tile := {}  # "x,y" -> how many laid there so far
	for k in n:
		var i := k * 6
		var x := _things[i]
		var y := _things[i + 1]
		var def := _things[i + 3]
		while _meshes.size() <= k:
			var mesh := MeshInstance3D.new()
			mesh.material_override = _material
			add_child(mesh)
			_meshes.append(mesh)
		var shown := _meshes[k]
		var look: ArrayMesh = Looks.item_mesh(_ids[def]) if def < _ids.size() else null
		shown.mesh = look
		shown.visible = look != null
		if look == null:
			continue
		var key := "%d,%d" % [x, y]
		var nth: int = on_tile.get(key, 0)
		on_tile[key] = nth + 1
		var turn := float((x * 7 + y * 13 + nth * 5) % 12) * 0.52
		var apart := Vector3.ZERO if nth == 0 else Vector3(cos(nth * 2.4), 0.0, sin(nth * 2.4)) * SPREAD
		# Laid down: its up (y) along the ground and its depth (z) up, then turned about.
		var basis := Basis(Vector3.UP, turn) * Basis(Vector3.RIGHT, -PI / 2.0)
		var box := look.get_aabb()
		shown.transform = Transform3D(basis, Vector3(x + 0.5, -box.position.z + 0.01, y + 0.5) + apart)
	for k in range(n, _meshes.size()):
		_meshes[k].visible = false
	# A plate a name.
	for k in n:
		while _plates.size() <= k:
			var plate := Button.new()
			plate.focus_mode = Control.FOCUS_NONE
			plate.add_theme_font_size_override("font_size", Look.SMALL)
			var ground := StyleBoxFlat.new()
			ground.bg_color = Color(0.04, 0.03, 0.02, 0.82)
			ground.set_content_margin_all(4.0)
			ground.content_margin_left = 8.0
			ground.content_margin_right = 8.0
			var lit := ground.duplicate() as StyleBoxFlat
			lit.bg_color = Color(0.16, 0.12, 0.08, 0.92)
			lit.border_color = Look.GOLD
			lit.set_border_width_all(1)
			plate.add_theme_stylebox_override("normal", ground)
			plate.add_theme_stylebox_override("hover", lit)
			plate.add_theme_stylebox_override("pressed", lit)
			plate.pressed.connect(_on_plate.bind(k))
			_names.add_child(plate)
			_plates.append(plate)
		var i := k * 6
		var count := _things[i + 4]
		var called: String = _labels[k] if k < _labels.size() else "something"
		var first := called.left(1).to_upper() + called.substr(1)  # only its first letter raised
		_plates[k].text = first if count == 1 else "%d × %s" % [count, called]
		var colour := Look.TEXT
		var rarity := _things[i + 5]
		if rarity != 0:
			colour = [Look.UNCOMMON, Look.RARE, Look.UNIQUE][clampi(rarity % 10, 1, 3) - 1]
			if rarity >= 10:
				colour = colour.darkened(0.25)  # its magic not yet known
		for state in ["font_color", "font_hover_color", "font_pressed_color"]:
			_plates[k].add_theme_color_override(state, colour)
	for k in range(n, _plates.size()):
		_plates[k].visible = false


## Each name over its thing, where you'd see it: near you, or with Alt held, within FAR; those on
## one tile stacked up, so none hides another.
func _place_names(me: Vector3, camera: Camera3D, all: bool, seen: Callable) -> void:
	var n := _things.size() / 6
	var on_tile := {}
	var reach := FAR if all else NEAR
	for k in mini(n, _plates.size()):
		var i := k * 6
		var x := _things[i]
		var y := _things[i + 1]
		var middle := Vector3(x + 0.5, 0.0, y + 0.5)
		var plate := _plates[k]
		var near := Vector2(middle.x - me.x, middle.z - me.z).length() <= reach
		var over := middle + Vector3(0.0, 0.5, 0.0)
		plate.visible = near and seen.call(x, y) and not camera.is_position_behind(over)
		if not plate.visible:
			continue
		var key := "%d,%d" % [x, y]
		var nth: int = on_tile.get(key, 0)
		on_tile[key] = nth + 1
		var size := plate.get_combined_minimum_size()
		plate.size = size
		plate.position = camera.unproject_position(over) - Vector2(size.x / 2.0, size.y + nth * STACKED)


func _on_plate(k: int) -> void:
	var i := k * 6
	if i + 3 < _things.size() and take.is_valid():
		take.call(_things[i], _things[i + 1], _things[i + 2], _things[i + 3])
