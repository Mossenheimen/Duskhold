extends CanvasLayer
## What's drawn over the world (VISUALS.md §10): the status and your body down the top left
## (zones A and B, the body diagram beside the bars); the news, and Zomboid's moodle column under it as tiles, down the top right
## (D, E);
## the one thing you must answer now at the top centre (C: held, paused, asleep); just under you,
## the act under way, else what you can do there (F, the whole list while E is held); and the
## keys in their groups, on F1 (I). Then a red flash when the dead hurt you, a
## dark veil while you sleep, how you died, and who comes next. Every colour and size is a
## Look token.

const Look = preload("res://look.gd")
const BodyView = preload("res://body_view.gd")
const Prompts = preload("res://prompts.gd")

## A line of zone F's list was clicked (E held): its place in the list.
signal chose(index: int)
## A button of the death screen: "restart" (the next survivor, in this world) or "new_world".
signal death_chose(what: String)

const LINE_LIFE := 6.0  # seconds a line of news stays
const FLASH_LIFE := 0.6
const NEWS_LINES := 6
const NEWS_WIDTH := 620.0
const LINE_HEIGHT := 28.0  # a line of BODY text, for the news's room
const CARD_WIDTH := 400.0  # a thing's card: its numbers line up at the right, its notes wrap

## Every key, for the F1 panel (zone I), in its groups: [the group, its rows, each [its keys, what
## they do]]. "{action}" is the key an action is on, read from the InputMap (prompts.gd's
## `keyed`), so a remapped key shows here too, in either. The mouse's buttons aren't remapped.
const KEYS := [
	["Move and fight", [
		["{walk_up}{walk_left}{walk_down}{walk_right}", "walk; into an open window or a fence, climb it"],
		["{run}", "walk or run: running from the start"],
		["{sneak}", "sneak, or stand"],
		["click", "walk there; beside one of the dead, swing"],
		["{swing}", "swing; at a shut window, smash it"],
		["{run}+{swing}", "a heavy swing (or {run}-click): slower, and it may knock down"],
		["{shove}", "shove"],
		["{dodge}", "roll two tiles your way, or toward the mouse: out of a blow's reach"],
		["hold right-click", "on guard: face the cursor, slower; a click swings that way, or shoots a bow; a shield braces"],
		["wheel, {zoom_in} {zoom_out}", "zoom in and out"],
	]],
	["Here", [
		["{use}", "the likeliest thing beside you: a door, a body, a plant, an altar, a fire"],
		["hold {use}", "all you can do here: board up, pry a board off, ward, put a fire out, drink"],
		["{light}", "hold up a light, or put it away; dead, the next survivor"],
		["{sleep}", "sleep, or get up"],
	]],
	["Your powers", [
		["{power_1} {power_2} {power_3} {power_4}", "a Cleric's turning and Mending, a Fighter's Second Wind, a Wizard's spells (then click the spot; right-click lets it go); on the bar, drag one onto another to swap them"],
		["{belt_1} {belt_2} {belt_3} {belt_4}", "drink the potion in that loop of your belt: a potion you take goes on it first"],
	]],
	["Panels", [
		["{pack|all}", "the inventory: your pack, and what's within reach, as grids"],
		["{craft}", "making"],
		["{skills}", "Strength, Fitness, skills and talents"],
		["{spells}", "spells"],
		["{keys}", "these keys"],
	]],
	["The game", [
		["{speed_1} {speed_2} {speed_3}", "speed: 1×, 2×, 5×"],
		["{low_walls}", "low walls"],
		["{loot_names}", "held: every name on the ground (a click takes it)"],
		["{gui_smaller} {gui_larger}", "a smaller or larger GUI"],
		["{save}", "save"],
		["{settings}", "settings: colour, flashes, numbers, every key"],
		["{new_world}", "a new world (it asks twice)"],
		["{quit}", "close what's open, else the menu: the game waits"],
	]],
]
## The keys panel's three columns, by KEYS' groups: moving and fighting; what you do here and your
## powers; the panels and the game.
const KEY_COLUMNS := [[0], [1, 2], [3, 4]]
const LEGEND := "Over the dead: ? heard something  ·  ! sees you  ·  red lines: the dead on you.\nThe settings ({settings}) can draw how far each sound carries, and what the dead can see, on the ground."

## The moodles, by DuskWorld.character_moodles() code: a name for each level; what it does to you
## and what eases it (shown on hover, a line for each part between "  ·  "); how bad its first
## level already is (0 mild, 1 bad, 2 dire; -1 a restful one); and its glyph, in icons/moodles/.
const MOODLES := [
	[["Peckish", "Hungry", "Starving"],
		["eat something soon: {pack}", "your stamina comes back slower  ·  eat something: {pack}",
			"losing health  ·  eat something: {pack}"], 0, "hungry"],
	[["Thirsty", "Parched", "Dying of thirst"],
		["drink something soon: {use} at water, or {pack}", "your stamina comes back slower  ·  {use} at water, or {pack}",
			"losing health  ·  {use} at water, or {pack}"], 0, "thirsty"],
	[["Drowsy", "Tired", "Falling asleep"],
		["{sleep} to sleep", "slower swings  ·  {sleep} to sleep", "much slower swings  ·  {sleep} to sleep"], 0, "tired"],
	[["Hurt", "Badly hurt", "Near death"],
		["fed, watered and not bleeding, you heal", "sleep heals fastest", "sleep heals fastest"], 0, "hurt"],
	[["Bleeding", "Bleeding badly", "Bleeding heavily"],
		["bandage it: {pack}  ·  ghouls smell it", "bandage them: {pack}  ·  ghouls smell them",
			"bandage them: {pack}  ·  ghouls smell them"], 1, "bleeding"],
	[["Out of stamina"], ["no running, weak swings  ·  it comes back fastest standing still"], 1, "breath"],
	[["Heavy load"], ["no running  ·  drop something, or carry it in a bag on your back"], 0, "load"],
	[["Held", "Held by two", "Held by three"], ["{swing} struggle  ·  {shove} shove", "{swing} struggle  ·  {shove} shove", "{swing} struggle  ·  {shove} shove"], 2, "held"],
	[["Asleep"], ["{sleep} to get up"], -1, "asleep"],
	[["Ghoul fever", "Weak with fever", "Dying of fever"],
		["thirstier, and nothing heals  ·  find a cure", "your stamina comes back slowly  ·  find a cure",
			"the cure, today, or death"], 1, "fever"],
	[["Sore", "In pain", "Agony"],
		["a bandage on the wound eases it: {pack}", "everything costs more stamina  ·  dress your wounds: {pack}",
			"everything costs far more stamina, and no sleep  ·  dress your wounds: {pack}"], 0, "pain"],
	[["Uneasy", "Afraid", "Frightened"],
		["your aim shakes  ·  light, food and rest ease it", "your aim shakes more  ·  get into the light",
			"you can't step nearer the dead  ·  back away, get to the light"], 0, "dread"],
	[["Hurt arm", "Badly hurt arm"],
		["swings a little slower and less sure  ·  dress it: {pack}",
			"swings slower and less sure  ·  dress it: {pack}"], 0, "arm"],
	[["Limping", "Lame"],
		["slower on your feet, and running costs more  ·  dress it: {pack}",
			"much slower: a ghoul will run you down  ·  dress it: {pack}"], 0, "leg"],
	[["Head wound", "Bad head wound"],
		["your aim, and how far you see, a little worse  ·  dress it: {pack}",
			"your aim and how far you see, worse  ·  dress it: {pack}"], 0, "head"],
	[["Sneaking"], ["slower, quieter, seen only from nearer  ·  from behind, a sneak attack  ·  {sneak} to stand"], -1, "sneaking"],
	[["Bracing"], ["blows from ahead may be blocked, for stamina  ·  slower, no running  ·  let go of the right mouse button"], -1, "bracing"],
	[["Chilly", "Cold", "Freezing"],
		["get under a roof, or by a fire, before it's worse",
			"shivering: your aim is worse, and everything costs more stamina  ·  a roof, a fire",
			"nothing heals, health drains, no sleep  ·  get to a fire"], 0, "cold"],
	[["Damp", "Wet", "Soaked"],
		["wet makes you colder  ·  dry off under a roof",
			"wet makes you colder  ·  dry off under a roof, faster by a fire",
			"much colder, and your clothes keep half their warmth  ·  dry off by a fire"], 0, "wet"],
	# A potion working (potion.rs): good ones.
	[["Reviving"], ["a potion of life: your health coming back, a little each moment"], -1, "reviving"],
	[["Mana rising"], ["a potion of mana: your mana coming back, a little each moment"], -1, "mana_rising"],
	[["Quickened"], ["a potion of haste: faster on your feet, walking and running"], -1, "quickened"],
	[["Iron skin"], ["a potion of iron skin: blows do less harm  ·  their wounds bleed less"], -1, "iron_skin"],
	[["Vigorous"], ["a potion of vigour: running and swings cost less stamina"], -1, "vigorous"],
	[["Fearless"], ["a potion of courage: no dread rises, whatever's in the dark"], -1, "fearless"],
	[["On guard"], ["you face the cursor, slower, no running  ·  a click swings where you face, or shoots  ·  let go of the right mouse button"], -1, "guarding"],
]
## The moodle column's width: the tiles stay in one line down the screen, however long the names.
const MOODLE_WIDTH := 250.0
## How many of the dead have hold of you, in words, for the held banner.
const HOW_MANY := ["", "One", "Two", "Three", "Four", "Five"]

## When set (--news), every line of news is printed too: for runs with no window.
var echo := false

var _state: Label
var _news: Label
var _paused: Label
var _problem: Label
var _flash: ColorRect
var _veil: ColorRect
var _dread: ColorRect  # dread darkening the screen's edges
var _dread_shown := 0.0  # how much it shows now, eased toward your dread
var _asleep: Label
var _lines: Array[String] = []
var _ages: Array[float] = []
var _flash_left := 0.0
var _health: ProgressBar
var _endurance: ProgressBar
var _faith: ProgressBar  # a Cleric's (DuskWorld.faith()): hidden for a class without any
var _mana: ProgressBar  # a Wizard's mana (DuskWorld.character_mana()): hidden without
var _choice: Label  # who comes into the world: the classes to choose from
var _choice_title: Label  # over it, in the serif: "Who comes to the abbey?"
var _breath: Label
var _pace: Label  # "Walking", once Shift has switched you to it (running is the default)
var _wounds: Label
var _level: Label
var _gold_left := 0.0  # the level-up glow
var _death: Label
var _death_title: Label  # the name of the one who died, in the serif
var _death_panel: PanelContainer  # the death screen: who, how, how long, and the two ways on
var _held: Label
var _doing: Label
var _doing_bar: ProgressBar
var _prompt_box: VBoxContainer  # zone F: the act's bar, then the prompts
var _prompts: Array[Label] = []  # zone F's prompts, under the act's bar: more as the list needs
var _prompts_shown := []  # as last given (show_prompts)
var _listing := false  # E is held: each prompt is a choice, and takes a click
var _moodles: VBoxContainer
var _right_column: VBoxContainer  # zones D and E: the news over the moodles
var _room := 0.0  # how far zones D and E stand off the right edge (`make_room`)
var _shown_moodles := PackedInt32Array()
var _glyphs: Array[Texture2D] = []  # each moodle's glyph, by code
var _detail: PanelContainer  # a hovered moodle's or body part's detail, or a thing's card
var _detail_style  # its ground (art.gd's Frame, a panel_style): a card's solid (_build_card)
var _detail_name: Label
var _title_plate: PanelContainer  # a card's title on its plate (art.gd's banner), in its rarity's colour
var _plate_style: StyleBox
var _detail_lines: Label
var _card_rows: VBoxContainer  # a thing's card: its lines (DuskWorld.card_lines()), as drawn
var _card_built := PackedStringArray()  # the lines _card_rows was last built from
var _hovered: Control  # what's under the mouse with a detail: a moodle's row, or the body
var _hover_text := []  # its detail: [a title, its lines, a card's lines (none for a moodle)]
var _hover_right := false  # the detail opens to its right (the body, at the left edge), else left
var _hover_colour := Color(0, 0, 0, 0)  # its title's colour (a magic thing's card); none: the text's
var _body: BodyView  # the body diagram, beside the bars
var _body_part := -1  # the part of it hovered, -1 none
var _hover_for := 0.0  # how long it's been there
var _keys: PanelContainer  # every key, on F1 (zone I)
var _bars: Array[ProgressBar] = []  # the body's bars, each with its numbers (§11)
var _numbers: Array[Label] = []  # by _bars: shown on hover, or always (Look.show_numbers)
var _look := -1  # Look.version the labels in a signal's colour were coloured at
var _keys_hint: Label  # "F1: every key", for a world's first game hour


func _ready() -> void:
	# First, so it's under everything else the HUD draws.
	_dread = ColorRect.new()
	_dread.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var shade := ShaderMaterial.new()
	shade.shader = preload("res://shaders/dread.gdshader")
	shade.set_shader_parameter("tint", Look.DREAD)
	_dread.material = shade
	add_child(_dread)
	_dread.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_flash = ColorRect.new()
	_flash.color = Color(Look.HURT, 0.0)
	_flash.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_flash)
	_flash.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_veil = ColorRect.new()
	_veil.color = Look.VEIL
	_veil.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_veil.visible = false
	add_child(_veil)
	_veil.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	# MOODLES is in the core's order (codes.gd's Moodle): a moodle added there needs its words here.
	assert(MOODLES.size() == preload("res://codes.gd").Moodle.size(), "hud.gd's MOODLES and codes.gd's Moodle differ")
	for moodle: Array in MOODLES:
		_glyphs.append(load("res://icons/moodles/%s.svg" % moodle[3]))
	_build_left_column()
	_build_right_column()
	# Zone C: the one thing you must answer now, at the top centre.
	_paused = _label(Look.BANNER, Control.PRESET_CENTER_TOP)
	_paused.text = "Paused"
	_paused.position.y += 110.0
	_paused.visible = false
	_asleep = _label(Look.BANNER, Control.PRESET_CENTER_TOP, Look.REST)  # above the sleeper
	_asleep.position.y += 150.0
	_held = _label(Look.BANNER, Control.PRESET_CENTER_TOP, Look.DANGER_TEXT)
	_held.position.y += 190.0
	_problem = _label(Look.HEADING, Control.PRESET_CENTER)
	# The death screen and the class choice: a title in the serif over their lines.
	_build_death()
	var choice := _screen()
	_choice_title = choice[0]
	_choice = choice[1]
	_build_action_bar()
	_build_keys()
	_build_detail()  # last: over everything


func _process(delta: float) -> void:
	for i in range(_lines.size() - 1, -1, -1):
		_ages[i] += delta
		if _ages[i] > LINE_LIFE:
			_lines.remove_at(i)
			_ages.remove_at(i)
	_news.text = "\n".join(_lines)
	_flash_left = maxf(0.0, _flash_left - delta)
	_gold_left = maxf(0.0, _gold_left - delta)
	if _gold_left > 0.0:
		_flash.color = Color(Look.GOLD, 0.25 * _gold_left / FLASH_LIFE)
	else:
		_flash.color = Color(Look.HURT, 0.35 * _flash_left / FLASH_LIFE)
	# Text in a signal's colour, again when a setting changes it (colour-blind mode).
	if _look != Look.version:
		_look = Look.version
		_held.add_theme_color_override("font_color", Look.DANGER_TEXT)
		_breath.add_theme_color_override("font_color", Look.ALERT)
	# The bars' numbers: on hover, or always with them on.
	for i in _bars.size():
		var bar := _bars[i]
		_numbers[i].visible = Look.show_numbers or bool(bar.get_meta("hovered", false))
		if _numbers[i].visible:
			_numbers[i].text = "%d / %d" % [roundi(bar.value), roundi(bar.max_value)]
	# A moodle's detail, once the mouse has rested on it; placed each frame it shows, so a late
	# layout can't leave it astray.
	if _hovered != null and not is_instance_valid(_hovered):
		_unhover()  # its row was rebuilt under the mouse (the pack's, as it changed)
	if _hovered != null:
		_hover_for += delta
		if _hover_for >= Look.HOVER:
			_show_detail()


## Zone A (VISUALS.md §10), one line: the region (DuskWorld.region_name()), the clock
## (DuskWorld.clock()), the speed dial (1, 2, 5; more while you sleep), the region's pressure
## (DuskWorld.pressure(): how many of the dead the patch holds, against how many it began with;
## bodies that get up raise it, burning them lowers it), the Tolling's countdown
## (DuskWorld.tolling()), so you can build for it, the rain (DuskWorld.rain(): 0 dry, 1 rain,
## 2 heavy), and the building you're in (DuskWorld.place(), "" out of doors). `world_seed` is
## said only when it's 0 or more: a trial run's, for pictures and bugs.
func show_state(region: String, clock: PackedInt32Array, speed: int, paused: bool,
		pressure: PackedInt32Array, tolling: PackedInt32Array, rain: int, place: String,
		world_seed := -1) -> void:
	var parts := PackedStringArray([region, time_of_day(clock), "%d×" % speed])
	if pressure.size() >= 3 and pressure[0] > 0:
		parts.append("the dead %d%%" % roundi(pressure[0] / 10.0))
	parts.append(_countdown(tolling))
	parts.append(["", "rain", "heavy rain"][clampi(rain, 0, 2)])
	parts.append("" if place.is_empty() else "in %s" % place)
	parts.append("seed %d" % world_seed if world_seed >= 0 else "")
	_state.text = "  ·  ".join(Array(parts).filter(func(part: String) -> bool: return part != ""))
	_paused.visible = paused


## "the Tolling in 2 days", "the Tolling in 3h 20m", "THE TOLLING, till dawn" (or "" with none),
## from DuskWorld.tolling()'s minutes until it begins, and whether it's on.
static func _countdown(tolling: PackedInt32Array) -> String:
	if tolling.size() < 2:
		return ""
	if tolling[1] == 1:
		return "THE TOLLING, till dawn"
	var minutes := tolling[0]
	if minutes < 24 * 60:
		return "the Tolling in %dh %02dm" % [minutes / 60, minutes % 60]
	var days := ceili(minutes / 1440.0)
	return "the Tolling in %d days" % days


## "Day 2  ·  06:45", from DuskWorld.clock().
static func time_of_day(clock: PackedInt32Array) -> String:
	if clock.size() < 3:
		return ""
	return "Day %d  ·  %02d:%02d" % [clock[0], clock[1], clock[2]]


## A line of news, at the top right; the newest last.
func say(line: String) -> void:
	if echo:
		print(line)
	_lines.append(line)
	_ages.append(0.0)
	if _lines.size() > NEWS_LINES:
		_lines.remove_at(0)
		_ages.remove_at(0)


## A red flash at the screen's edge when you're hurt; none with fewer flashes (Look.reduce_motion).
func flash() -> void:
	if Look.reduce_motion:
		return
	_flash_left = FLASH_LIFE
	_gold_left = 0.0


## A warm glow, for something good: a level gained. None with fewer flashes.
func flash_good() -> void:
	if Look.reduce_motion:
		return
	_gold_left = FLASH_LIFE * 2.0


## Your level and its XP, and the most health you can have (DuskWorld.character_deeds()).
func show_deeds(deeds: PackedInt32Array) -> void:
	if deeds.size() < 5:
		return
	_health.max_value = deeds[4] / 10.0
	var home := "" if deeds[5] >= 0 else "  ·  no home yet"
	if deeds[3] < 0:
		_level.text = "Level %d  ·  %d XP%s" % [deeds[0], deeds[1], home]
	else:
		_level.text = "Level %d  ·  %d / %d XP%s" % [deeds[0], deeds[1], deeds[3], home]


func reset() -> void:
	_lines.clear()
	_ages.clear()
	_flash_left = 0.0
	hide_death()
	show_choice("", "")
	_veil.visible = false
	_asleep.text = ""
	_shown_moodles = PackedInt32Array()
	show_moodles(PackedInt32Array())
	_unhover()
	_body.show_wounds(PackedInt32Array())


func show_problem(text: String) -> void:
	_problem.text = text


## Every key, on F1 (zone I), or not; and for a world's first game hour, a line saying so.
func show_keys(shown: bool, hint: bool) -> void:
	_keys.visible = shown
	_prompt_box.visible = not shown  # zone F would show through the panel's ground
	_keys_hint.visible = hint and not shown


func keys_shown() -> bool:
	return _keys.visible


## The keys were remapped (settings.gd): the keys panel and its line are built again, to say them.
func rebuild_keys() -> void:
	var shown := _keys.visible
	_keys.queue_free()
	_keys_hint.queue_free()
	_build_keys()
	_keys.visible = shown


## Outlined text straight on the world, pinned to a corner or the middle of the screen and
## growing away from it as its text changes. Centred ones are centred line by line.
func _label(size: int, preset: Control.LayoutPreset, colour := Look.TEXT) -> Label:
	var label := Look.text(Label.new(), size, colour, true)
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(label)
	label.set_anchors_and_offsets_preset(preset, Control.PRESET_MODE_MINSIZE, Look.MARGIN)
	var centre := preset in [Control.PRESET_CENTER, Control.PRESET_CENTER_TOP]
	if centre:
		label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.grow_horizontal = Control.GROW_DIRECTION_BOTH if centre else Control.GROW_DIRECTION_END
	label.grow_vertical = Control.GROW_DIRECTION_BOTH if preset == Control.PRESET_CENTER \
		else Control.GROW_DIRECTION_END
	return label


## A screen's words in the middle, centred line by line: a title in the serif (TITLE), and under
## it its lines. Both empty, it takes no room; an empty title is hidden.
func _screen() -> Array[Label]:
	var box := VBoxContainer.new()
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	box.add_theme_constant_override("separation", 14)
	add_child(box)
	var title := Look.text(Label.new(), Look.TITLE, Look.TEXT, true)
	var lines := Look.text(Label.new(), Look.HEADING, Look.TEXT, true)
	for label: Label in [title, lines]:
		label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		label.mouse_filter = Control.MOUSE_FILTER_IGNORE
		box.add_child(label)
	title.visible = false
	box.set_anchors_and_offsets_preset(Control.PRESET_CENTER, Control.PRESET_MODE_MINSIZE)
	box.grow_horizontal = Control.GROW_DIRECTION_BOTH
	box.grow_vertical = Control.GROW_DIRECTION_BOTH
	return [title, lines]


## Your body, from DuskWorld.character_body() and character_wounds(). `can_shove` is the core's
## answer (DuskWorld.can_shove()): held with both hands full, there's only the struggle.
func show_body(body: PackedInt32Array, wounds: PackedStringArray, can_shove := true) -> void:
	if body.size() < 5:
		return
	_health.value = body[0] / 10.0
	_endurance.value = body[1] / 10.0
	_breath.text = "Out of stamina" if body[2] == 1 else ""
	_wounds.text = "\n".join(wounds)
	var holding := body[5] if body.size() > 5 and body[3] == 0 else 0
	var shove := "Q shove it off" if holding == 1 else "Q shove one off"
	if not can_shove:
		shove = "no hand free to shove (weapon and light)"
	match holding:
		0:
			_held.text = ""
		1:
			_held.text = "It has hold of you\nF struggle  ·  %s" % shove
		_:
			var many: String = HOW_MANY[holding] if holding < HOW_MANY.size() else str(holding)
			_held.text = "%s of them have hold of you\nF struggle  ·  %s  ·  three drag you down" % [
				many, shove]


## Your faith (DuskWorld.faith(): [now, the most], in points): a bar under endurance, for a class
## that has any.
func show_faith(faith: PackedInt32Array) -> void:
	var most := faith[1] if faith.size() > 1 else 0
	# The globe says it now (hotbar.gd): no bar at the top left (the second playtest's).
	_faith.get_parent().visible = false
	if most > 0:
		_faith.max_value = most
		_faith.value = faith[0]


## Your mana (DuskWorld.character_mana(): [now, the most, back a second]): a bar under
## endurance, for a class that casts.
func show_mana(mana: PackedInt32Array) -> void:
	var most := mana[1] if mana.size() > 1 else 0
	_mana.get_parent().visible = false
	if most > 0:
		_mana.max_value = most
		_mana.value = mana[0]


## Who comes into the world: a title, and the classes to choose from; both "" once one's chosen.
func show_choice(title: String, text: String) -> void:
	_choice_title.text = title
	_choice_title.visible = title != ""
	_choice.text = text


## The moodle column (zone E), from DuskWorld.character_moodles(): worst first, rebuilt only when
## it changes. One that's new, or worse than it was, pops.
func show_moodles(moodles: PackedInt32Array) -> void:
	if moodles == _shown_moodles:
		return
	var before := {}  # code: level, as last shown
	for i in range(0, _shown_moodles.size() - 1, 2):
		before[_shown_moodles[i]] = _shown_moodles[i + 1]
	_shown_moodles = moodles
	if _hovered != null and _hovered != _body:
		_unhover()
	for child in _moodles.get_children():
		child.queue_free()
	var rows := []  # [how bad, its place in the core's order, code, level, pops]
	for i in range(0, moodles.size() - 1, 2):
		var code := moodles[i]
		if code < 0 or code >= MOODLES.size():
			continue
		var level := clampi(moodles[i + 1], 1, (MOODLES[code][0] as Array).size())
		rows.append([_how_bad(code, level), i, code, level, moodles[i + 1] > before.get(code, 0)])
	# Worst first; alike, in the core's order (sort_custom isn't stable by itself).
	rows.sort_custom(func(a: Array, b: Array) -> bool:
		return a[0] > b[0] or (a[0] == b[0] and a[1] < b[1]))
	for row: Array in rows:
		_moodle(row[2], row[3], row[4])


## How bad a moodle is at `level`: 0 mild, 1 bad, 2 the worst; -1 a restful one.
static func _how_bad(code: int, level: int) -> int:
	var first: int = MOODLES[code][2]
	return -1 if first < 0 else mini(level - 1 + first, 2)


## One moodle (VISUALS.md §11): a tile in its severity's colour with its glyph in INK, and its name
## beside it; what it does and what eases it show on hover. `pop`: it's new, or worse.
func _moodle(code: int, level: int, pop: bool) -> void:
	var how_bad := _how_bad(code, level)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 10)
	row.mouse_filter = Control.MOUSE_FILTER_STOP  # hovered for its detail; a click here walks nowhere
	row.set_meta("moodle", [code, level])
	row.mouse_entered.connect(_hover.bind(row))
	row.mouse_exited.connect(_unhover.bind(row))
	# The tile sits in a plain Control, not straight in the row: a container sets its children's
	# scale back to 1 whenever it lays them out, which would cut a pop short.
	var slot := Control.new()
	slot.custom_minimum_size = Vector2(Look.TILE, Look.TILE)
	slot.mouse_filter = Control.MOUSE_FILTER_IGNORE
	row.add_child(slot)
	var tile := PanelContainer.new()
	tile.mouse_filter = Control.MOUSE_FILTER_IGNORE
	tile.add_theme_stylebox_override("panel",
		Look.tile_style(Look.REST if how_bad < 0 else Look.SEVERITY[how_bad]))
	tile.size = Vector2(Look.TILE, Look.TILE)
	tile.pivot_offset = tile.size / 2.0
	slot.add_child(tile)
	var glyph := TextureRect.new()
	glyph.texture = _glyphs[code]
	glyph.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	glyph.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	glyph.custom_minimum_size = Vector2(Look.GLYPH, Look.GLYPH)
	glyph.texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	glyph.self_modulate = Look.INK  # the white silhouette, inked
	glyph.mouse_filter = Control.MOUSE_FILTER_IGNORE
	tile.add_child(glyph)
	var called := Look.text(Label.new(), Look.BODY, Look.TEXT, true)
	called.text = MOODLES[code][0][level - 1]
	called.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	called.mouse_filter = Control.MOUSE_FILTER_IGNORE
	row.add_child(called)
	_moodles.add_child(row)
	if pop and not Look.reduce_motion:
		tile.scale = Vector2.ONE * Look.POP
		tile.create_tween().tween_property(tile, "scale", Vector2.ONE, Look.POP_TIME) \
			.set_trans(Tween.TRANS_QUAD).set_ease(Tween.EASE_OUT)


## The mouse came onto a moodle's row: its name, then what it does and what eases it, a line
## each, to the row's left.
func _hover(row: Control) -> void:
	var what: Array = row.get_meta("moodle")
	var moodle: Array = MOODLES[what[0]]
	_hover_on(row, [moodle[0][what[1] - 1],
		Prompts.keyed("\n".join((moodle[1][what[1] - 1] as String).split("  ·  ")))], false)


## A part of the body diagram under the mouse (-1: none now): its wounds, to the diagram's right.
func _hover_part(part: int) -> void:
	_body_part = part
	if part < 0:
		_unhover(_body)
	else:
		_hover_on(_body, _body.detail(part), true)


## The mouse came onto `control`, whose detail is `text` ([a title, its lines]): it shows once the
## mouse has rested there (Look.HOVER), or at once if that control's detail is up already (moving
## from one part of the body to the next). `colour`: the title's, if not the text's.
func _hover_on(control: Control, text: Array, right: bool, colour := Color(0, 0, 0, 0)) -> void:
	var showing := _detail.visible and _hovered == control
	_hovered = control
	_hover_text = text
	_hover_right = right
	_hover_colour = colour
	if not showing:
		_hover_for = 0.0


## A thing's card, from the pack or within reach (bag.gd): shown as a moodle's detail is, `title`
## in `colour` (its magic's) and its `rows` under it (DuskWorld.card_lines(), three words a line:
## `_card_line`), to the right of `control` or to its left. `now`: at once, not once the mouse
## has rested (a trial run's --do=S:card).
func hover_card(control: Control, title: String, rows: PackedStringArray, right: bool,
		colour: Color, now := false) -> void:
	_hover_on(control, [title, "", rows], right, colour)
	if now:
		_hover_for = Look.HOVER


func unhover_card(control: Control) -> void:
	_unhover(control)


## The mouse left `row` (if it's the hovered one), or, with none, the rows are being rebuilt.
func _unhover(row: Control = null) -> void:
	if row == null or row == _hovered:
		_hovered = null
		_detail.visible = false


## --do=S:moodle: the first (worst) moodle's detail, as if hovered, for a picture.
func hover_first_moodle() -> void:
	for row: Node in _moodles.get_children():
		if not row.is_queued_for_deletion():
			_hover(row as Control)
			_hover_for = Look.HOVER
			return


## --do=S:body: the worst-wounded part's detail, as if hovered, for a picture.
func hover_worst_part() -> void:
	var part := _body.worst_part()
	if part >= 0:
		_hover_part(part)
		_hover_for = Look.HOVER


## The hovered thing's detail (VISUALS.md §11, Tooltip): in a panel beside it, never over it (a
## moodle's to its left, the body's to its right). A thing's card is its lines, built again only
## when they change: this runs every frame it shows.
func _show_detail() -> void:
	_detail_name.text = _hover_text[0]
	_detail_lines.text = _hover_text[1]
	_detail_lines.visible = _hover_text[1] != ""
	var rows: PackedStringArray = _hover_text[2] if _hover_text.size() > 2 else PackedStringArray()
	if rows != _card_built:
		_build_card(rows)
	_card_rows.visible = not rows.is_empty()
	# Its title's colour after its face (a card's heading would be gold): its magic's, else plain.
	if _hover_colour.a > 0.0:
		_detail_name.add_theme_color_override("font_color", _hover_colour)
	else:
		_detail_name.remove_theme_color_override("font_color")
	# A card's title on its plate, the plate in its magic's colour (a plain thing's, bronze).
	if rows.is_empty():
		_title_plate.add_theme_stylebox_override("panel", StyleBoxEmpty.new())
		_detail_name.horizontal_alignment = HORIZONTAL_ALIGNMENT_LEFT
	else:
		_plate_style.modulate = _hover_colour if _hover_colour.a > 0.0 else Look.HEADING_GOLD
		_title_plate.add_theme_stylebox_override("panel", _plate_style)
		_detail_name.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_detail.visible = true
	_detail.reset_size()
	var rect := _hovered.get_global_rect()
	var bottom := get_viewport().get_visible_rect().size.y - Look.MARGIN
	var x := rect.end.x + 10.0 if _hover_right else rect.position.x - _detail.size.x - 10.0
	_detail.position = Vector2(x, minf(rect.position.y, bottom - _detail.size.y))


## The body diagram: your wounds (DuskWorld.character_wound_parts()), and, once a world is made,
## the names of the parts and the kinds of wound.
func show_wound_parts(wounds: PackedInt32Array) -> void:
	# A wound landing on the part hovered: its detail says so at once.
	if _body.show_wounds(wounds) and _hovered == _body and _body_part >= 0:
		_hover_text = _body.detail(_body_part)


func set_body_names(parts: PackedStringArray, kinds: PackedStringArray) -> void:
	_body.set_names(parts, kinds)


## The detail's panel, hidden till something with one is hovered.
func _build_detail() -> void:
	_detail = PanelContainer.new()
	_detail.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_detail_style = Look.panel_style()
	_detail.add_theme_stylebox_override("panel", _detail_style)
	var lines := VBoxContainer.new()
	lines.add_theme_constant_override("separation", 2)
	lines.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_detail.add_child(lines)
	# A card's title stands on a plate, as Path of Exile's does (art.gd's banner, made its rarity's
	# colour); a moodle's or the body's detail has none.
	_title_plate = PanelContainer.new()
	_title_plate.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_title_plate.add_theme_stylebox_override("panel", StyleBoxEmpty.new())
	lines.add_child(_title_plate)
	_plate_style = Look.Art.Plate.new()
	_plate_style.texture = Look.Art.Paint.BANNER
	_plate_style.ends = true
	_plate_style.corner = 24.0
	_plate_style.content_margin_left = 34.0
	_plate_style.content_margin_right = 34.0
	_plate_style.content_margin_top = 6.0
	_plate_style.content_margin_bottom = 8.0
	_detail_name = Look.text(Label.new(), Look.BODY)
	_title_plate.add_child(_detail_name)
	_detail_lines = Look.text(Label.new(), Look.SMALL, Look.TEXT_DIM)
	lines.add_child(_detail_lines)
	_card_rows = VBoxContainer.new()
	_card_rows.add_theme_constant_override("separation", 2)
	_card_rows.mouse_filter = Control.MOUSE_FILTER_IGNORE
	lines.add_child(_card_rows)
	_detail.visible = false
	# Over every panel, the inventory's too (inventory.gd, layer 2): a card shows beside what it
	# describes, whatever that's in. Under the menu (9) and the settings (10).
	var top := CanvasLayer.new()
	top.layer = 3
	add_child(top)
	top.add_child(_detail)


## A card's lines (DuskWorld.card_lines()), built afresh; its title, in a heading's size, is the
## detail's name. None: the detail's a moodle's or the body's again.
func _build_card(rows: PackedStringArray) -> void:
	_card_built = rows
	for child in _card_rows.get_children():
		_card_rows.remove_child(child)
		child.queue_free()
	for i in range(0, rows.size() - 2, 3):
		_card_rows.add_child(_card_line(rows[i], rows[i + 1], rows[i + 2]))
	# A card is dense numbers over the world: its ground is solid, as Path of Exile's and
	# Diablo's are (high contrast's PANEL_SOLID); a moodle's detail keeps the panels' own.
	if rows.is_empty():
		_detail_name.add_theme_font_size_override("font_size", Look.BODY)
		_detail_name.remove_theme_font_override("font")
		_detail_style.bg_color = Look.PANEL
	else:
		Look.sized(_detail_name, Look.HEADING)
		_detail_style.bg_color = Look.PANEL_SOLID


## One of a card's lines (VISUALS.md §11, Tooltip), by its style: a rule between the card's parts;
## what it is, dim; a number, its name dim and its value at the right, white, or CHANGED where its
## quality or magic changed it (FIRE and HOLY for those harms); a property, its numbers in LORE
## (a curse's in CURSED), its word and tier dim at the right; a unique's effect and its story in
## UNIQUE; a note, dim. Words wrap at the card's width.
func _card_line(style: String, text: String, value: String) -> Control:
	match style:
		"rule":
			return Look.rule()
		"stat", "changed", "fire", "holy":
			var shown: Color = {"stat": Look.TEXT, "changed": Look.CHANGED, "fire": Look.FIRE,
				"holy": Look.HOLY}[style]
			return _card_pair(text, Look.TEXT_DIM, value, shown)
		"mod", "curse":
			return _card_pair(text, Look.CURSED if style == "curse" else Look.LORE, value,
				Look.TEXT_DIM)
	var colour: Color = Look.UNIQUE if style in ["effect", "lore"] else Look.TEXT_DIM
	var line := Look.text(Label.new(), Look.SMALL, colour)
	line.text = text
	line.custom_minimum_size = Vector2(CARD_WIDTH, 0)
	line.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	return line


## A card's line in two: `left` in `left_colour`, and `right` in `right_colour` at its far right.
func _card_pair(left: String, left_colour: Color, right: String, right_colour: Color) -> Control:
	var row := HBoxContainer.new()
	row.custom_minimum_size = Vector2(CARD_WIDTH, 0)
	row.add_theme_constant_override("separation", 16)
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var words := Look.text(Label.new(), Look.SMALL, left_colour)
	words.text = left
	words.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(words)
	var said := Look.text(Label.new(), Look.SMALL, right_colour)
	said.text = right
	said.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	row.add_child(said)
	return row


## Your dread (DuskWorld.character_dread(), per mille) darkens the screen's edges. It's eased
## toward, so a jump creeps in rather than snaps; dead, it lifts.
func show_dread(per_mille: int, delta: float) -> void:
	_dread_shown = move_toward(_dread_shown, per_mille / 1000.0, delta * 0.5)
	var shade := _dread.material as ShaderMaterial
	shade.set_shader_parameter("amount", _dread_shown)
	shade.set_shader_parameter("breathe", 0.0 if Look.reduce_motion else 1.0)


## Asleep, the world is veiled and the clock runs fast; awake, the veil lifts.
func show_asleep(asleep: bool, clock: PackedInt32Array) -> void:
	_veil.visible = asleep
	_asleep.text = Prompts.keyed("Asleep\n%s\n\n{sleep} to get up") % time_of_day(clock) if asleep else ""


## Walking or running (main.gd's: Shift switches, running from the start): a dim line under the
## bars while you walk.
func show_pace(walking: bool) -> void:
	_pace.text = Prompts.keyed("Walking  ·  {run} to run") if walking else ""


## The end, as a recap (CONCEPT.md, death and legacy): who, how they died, how long they lasted
## in game time (DuskWorld.character_lasted()), and what becomes of the body. Plain words: the
## playtest found the old ones corny, and had no use for what the body carried.
func show_death(name: String, how: String, minutes: int, rises: bool) -> void:
	var days := floori(minutes / 1440.0)
	var hours := floori((minutes % 1440) / 60.0)
	var lasted := "%d hours %d minutes" % [hours, minutes % 60]
	if days == 0 and hours == 0:
		lasted = "%d minutes" % minutes
	if days > 0:
		lasted = "%d day%s %d hours" % [days, "" if days == 1 else "s", hours]
	var lines := [how, "Lasted %s." % lasted]
	if rises:
		lines.append("At midnight, the body gets up.")
	_death_title.text = name if name != "" else "You died"
	_death.text = "\n".join(lines)
	_death_panel.visible = true
	_veil.visible = false
	_asleep.text = ""


func hide_death() -> void:
	_death_title.text = ""
	_death_panel.visible = false
	_death.text = ""


## The death screen (the second playtest: "a panel and buttons for Restart / New World. No keybind
## shown"): who died, in Cinzel, then how, how long they lasted and what becomes of the body, then
## Restart (the next survivor comes to the abbey, in this world) and New World.
func _build_death() -> void:
	_death_panel = PanelContainer.new()
	var style := Look.panel_style()
	style.bg_color = Look.PANEL_SOLID
	style.remove_meta("panel")
	style.set_content_margin_all(32.0)
	_death_panel.add_theme_stylebox_override("panel", style)
	add_child(_death_panel)
	var rows := VBoxContainer.new()
	rows.add_theme_constant_override("separation", 14)
	_death_panel.add_child(rows)
	_death_title = Look.text(Label.new(), Look.TITLE)
	_death_title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	rows.add_child(_death_title)
	rows.add_child(Look.rule())
	_death = Look.text(Label.new(), Look.BODY)
	_death.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	rows.add_child(_death)
	var buttons := HBoxContainer.new()
	buttons.alignment = BoxContainer.ALIGNMENT_CENTER
	buttons.add_theme_constant_override("separation", 24)
	rows.add_child(buttons)
	for row: Array in [["Restart", "restart"], ["New World", "new_world"]]:
		var what: String = row[1]
		var button := Look.button(row[0], func() -> void: death_chose.emit(what), Vector2(200, 48))
		button.add_theme_font_size_override("font_size", Look.BODY)
		buttons.add_child(button)
	_death_panel.set_anchors_and_offsets_preset(Control.PRESET_CENTER, Control.PRESET_MODE_MINSIZE)
	_death_panel.grow_horizontal = Control.GROW_DIRECTION_BOTH
	_death_panel.grow_vertical = Control.GROW_DIRECTION_BOTH
	_death_panel.visible = false


## Zones A and B, down the top left: the status, then your level, and the body's bars, breath and
## wounds with the body diagram beside them.
func _build_left_column() -> void:
	var column := VBoxContainer.new()
	column.mouse_filter = Control.MOUSE_FILTER_IGNORE
	column.add_theme_constant_override("separation", 4)
	column.position = Vector2(Look.MARGIN, Look.MARGIN)
	add_child(column)
	_state = Look.text(Label.new(), Look.HEADING, Look.TEXT, true)
	column.add_child(_state)
	_level = Look.text(Label.new(), Look.BODY, Look.GOLD, true)
	column.add_child(_level)
	# The bars, and the body diagram beside them on a panel of its own.
	var body_row := HBoxContainer.new()
	body_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	body_row.add_theme_constant_override("separation", 16)
	column.add_child(body_row)
	var bars := VBoxContainer.new()
	bars.mouse_filter = Control.MOUSE_FILTER_IGNORE
	bars.add_theme_constant_override("separation", 4)
	body_row.add_child(bars)
	_health = _bar(bars, "Health", Look.HEALTH)
	_endurance = _bar(bars, "Endurance", Look.ENDURANCE)
	# The globes either side of the bar say these now (the second playtest: "get rid of the upper
	# left health/endurance, since we have the hot bar circles"); breath and XP are thin bars there.
	_health.get_parent().visible = false
	_endurance.get_parent().visible = false
	_faith = _bar(bars, "Faith", Look.FAITH)
	_faith.get_parent().visible = false
	_mana = _bar(bars, "Mana", Look.ARCANE)
	_mana.get_parent().visible = false
	var frame := PanelContainer.new()
	frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var style := Look.panel_style()
	style.set_content_margin_all(6.0)
	frame.add_theme_stylebox_override("panel", style)
	frame.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	body_row.add_child(frame)
	_body = BodyView.new()
	_body.hovered.connect(_hover_part)
	frame.add_child(_body)
	# Under the bars, beside the diagram: out of breath, and the wounds in words.
	_breath = Look.text(Label.new(), Look.BODY, Look.ALERT, true)
	bars.add_child(_breath)
	_pace = Look.text(Label.new(), Look.SMALL, Look.TEXT_DIM, true)
	bars.add_child(_pace)
	_wounds = Look.text(Label.new(), Look.SMALL, Look.HURT_TEXT, true)
	bars.add_child(_wounds)


## Zones D and E, down the top right: the news, with room kept for its lines so the moodles
## under it stay put (Zomboid's column), the text left-aligned in its box.
func _build_right_column() -> void:
	var column := VBoxContainer.new()
	_right_column = column
	column.mouse_filter = Control.MOUSE_FILTER_IGNORE
	column.add_theme_constant_override("separation", 12)
	add_child(column)
	column.set_anchors_and_offsets_preset(Control.PRESET_TOP_RIGHT, Control.PRESET_MODE_MINSIZE, Look.MARGIN)
	column.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	_news = Look.text(Label.new(), Look.BODY, Look.TEXT, true)
	_news.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_news.custom_minimum_size = Vector2(NEWS_WIDTH, NEWS_LINES * LINE_HEIGHT)
	_news.mouse_filter = Control.MOUSE_FILTER_IGNORE
	column.add_child(_news)
	_moodles = VBoxContainer.new()
	_moodles.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_moodles.add_theme_constant_override("separation", 6)
	_moodles.custom_minimum_size = Vector2(MOODLE_WIDTH, 0)
	_moodles.size_flags_horizontal = Control.SIZE_SHRINK_END
	column.add_child(_moodles)


## Zones D and E kept clear of a panel `width` pixels wide down the right (the inventory's): to
## its left while it's open, and under the status line (zone A), which reaches that far; back at
## the screen's edge when it shuts (0).
func make_room(width: float) -> void:
	if width == _room:
		return
	_room = width
	_right_column.set_anchors_and_offsets_preset(Control.PRESET_TOP_RIGHT,
		Control.PRESET_MODE_MINSIZE, Look.MARGIN)
	_right_column.offset_left -= width
	_right_column.offset_right -= width
	if width > 0.0:
		_right_column.offset_top += LINE_HEIGHT * 2


func _bar(parent: Control, name: String, colour: Color) -> ProgressBar:
	var row := HBoxContainer.new()
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	parent.add_child(row)
	var label := Look.text(Label.new(), Look.BODY, Look.TEXT, true)
	label.text = name
	label.custom_minimum_size = Vector2(110, 0)
	row.add_child(label)
	var bar := Look.bar(ProgressBar.new(), colour)
	bar.custom_minimum_size = Vector2(240, 18)
	bar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	bar.max_value = 100.0
	bar.value = 100.0
	row.add_child(bar)
	# Its numbers (§11), over the fill: on hover, or always with them on (_process). PASS: a
	# click still goes through to the world.
	bar.mouse_filter = Control.MOUSE_FILTER_PASS
	bar.mouse_entered.connect(func() -> void: bar.set_meta("hovered", true))
	bar.mouse_exited.connect(func() -> void: bar.set_meta("hovered", false))
	var number := Look.text(Label.new(), Look.SMALL, Look.TEXT, true)
	number.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	number.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	number.mouse_filter = Control.MOUSE_FILTER_IGNORE
	number.visible = false
	bar.add_child(number)
	number.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_bars.append(bar)
	_numbers.append(number)
	return bar


## What you're doing now, with how far along it is (Zomboid's progress bar): "" for nothing.
## While an act is under way, it has zone F to itself: the prompts wait.
func show_action(label: String, progress: float) -> void:
	_doing.text = label + "…" if label != "" else ""
	_doing.visible = label != ""
	_doing_bar.visible = label != ""
	_doing_bar.value = progress * 100.0
	for prompt in _prompts:
		prompt.visible = label == "" and prompt.text != ""


## Zone F's lines (prompts.gd's `lines`: each [its text, whether it's bright]). A dim one is a hint,
## or can't be done now and says why. `listing`: E is held, and each line but the last (which
## says how to pick) is a choice that takes a click too (`chose`). Printed too, with `echo`, when
## they change.
func show_prompts(prompts: Array, listing := false) -> void:
	if prompts == _prompts_shown and listing == _listing:
		return
	_prompts_shown = prompts
	_listing = listing
	while _prompts.size() < prompts.size():
		_add_prompt()
	for i in _prompts.size():
		var line := _prompts[i]
		line.text = prompts[i][0] if i < prompts.size() else ""
		var bright: bool = i < prompts.size() and prompts[i][1]
		line.add_theme_color_override("font_color", Look.TEXT if bright else Look.TEXT_DIM)
		var choice := listing and i < prompts.size() - 1
		line.mouse_filter = Control.MOUSE_FILTER_STOP if choice else Control.MOUSE_FILTER_IGNORE
		line.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND if choice else Control.CURSOR_ARROW
		line.visible = line.text != "" and not _doing.visible
		if echo and line.text != "":
			print("prompt: ", line.text)


## One more of zone F's lines, under the rest. A click on it, while E's list is up, picks it.
func _add_prompt() -> void:
	var line := Look.text(Label.new(), Look.BODY, Look.TEXT, true)
	line.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	line.mouse_filter = Control.MOUSE_FILTER_IGNORE
	line.visible = false
	var index := _prompts.size()
	line.gui_input.connect(func(event: InputEvent) -> void:
		var click := event as InputEventMouseButton
		if _listing and click and click.pressed and click.button_index == MOUSE_BUTTON_LEFT:
			chose.emit(index))
	_prompt_box.add_child(line)
	_prompts.append(line)


## Zone F: just under you, where your eyes already are: the act under way and its bar, or the
## prompts.
func _build_action_bar() -> void:
	var box := VBoxContainer.new()
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(box)
	box.set_anchors_and_offsets_preset(Control.PRESET_CENTER, Control.PRESET_MODE_MINSIZE)
	box.position.y += 90.0
	box.grow_horizontal = Control.GROW_DIRECTION_BOTH
	box.grow_vertical = Control.GROW_DIRECTION_END
	_doing = Look.text(Label.new(), Look.BODY, Look.TEXT, true)
	_doing.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	box.add_child(_doing)
	_doing_bar = Look.bar(ProgressBar.new(), Look.YOURS)
	_doing_bar.custom_minimum_size = Vector2(240, 10)
	_doing_bar.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	_doing_bar.visible = false
	box.add_child(_doing_bar)
	# Then what you can do here (prompts.gd): "[E] Pick the yarrow", and what holding E offers;
	# while it's held, everything here, numbered. Lines are added as they're needed.
	_prompt_box = box


## Zone I: every key in its groups, in three columns under the legend of what's drawn on the
## ground, over the middle of the screen while F1 has it open; and the line that says it's there.
func _build_keys() -> void:
	_keys_hint = _label(Look.SMALL, Control.PRESET_CENTER_BOTTOM, Look.TEXT_DIM)
	_keys_hint.text = Prompts.keyed("{keys} every key")
	_keys_hint.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_keys_hint.grow_horizontal = Control.GROW_DIRECTION_BOTH
	_keys_hint.grow_vertical = Control.GROW_DIRECTION_BEGIN
	# Above the bar (hotbar.gd), which has the bottom centre.
	_keys_hint.offset_top -= Look.SLOT + 40
	_keys_hint.offset_bottom -= Look.SLOT + 40
	_keys_hint.visible = false
	_keys = PanelContainer.new()
	_keys.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_keys.add_theme_stylebox_override("panel", Look.panel_style())
	var lines := VBoxContainer.new()
	lines.add_theme_constant_override("separation", 12)
	_keys.add_child(lines)
	var legend := Look.text(Label.new(), Look.SMALL, Look.TEXT_DIM)
	legend.text = Prompts.keyed(LEGEND)
	lines.add_child(legend)
	var columns := HBoxContainer.new()
	columns.add_theme_constant_override("separation", 32)
	lines.add_child(columns)
	for groups: Array in KEY_COLUMNS:
		var column := VBoxContainer.new()
		column.add_theme_constant_override("separation", 6)
		columns.add_child(column)
		for g: int in groups:
			var heading := Look.text(Label.new(), Look.BODY)
			heading.add_theme_font_override("font", Look.SANS_MEDIUM)
			heading.text = KEYS[g][0]
			column.add_child(heading)
			# Each row: its keys, then what they do (wrapped, dimmed).
			var grid := GridContainer.new()
			grid.columns = 2
			grid.add_theme_constant_override("h_separation", 12)
			grid.add_theme_constant_override("v_separation", 2)
			column.add_child(grid)
			for row: Array in KEYS[g][1]:
				var caps := Look.text(Label.new(), Look.SMALL)
				caps.text = Prompts.keyed(row[0], false)
				caps.custom_minimum_size = Vector2(80, 0)
				caps.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
				grid.add_child(caps)
				var does := Look.text(Label.new(), Look.SMALL, Look.TEXT_DIM)
				does.text = Prompts.keyed(row[1], false)
				does.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
				does.custom_minimum_size = Vector2(340, 0)
				grid.add_child(does)
	add_child(_keys)
	_keys.set_anchors_and_offsets_preset(Control.PRESET_CENTER, Control.PRESET_MODE_MINSIZE)
	_keys.grow_horizontal = Control.GROW_DIRECTION_BOTH
	_keys.grow_vertical = Control.GROW_DIRECTION_BOTH
	_keys.visible = false
