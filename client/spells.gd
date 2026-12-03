extends "res://book_panel.gd"
## Spells (P): the ones you know, each with what it costs, how long its words take, how far it
## reaches, and how long it lasts or what it harms (as your Arcana makes them), and a Ready button
## (or its number key: the bar's, hotbar.gd). A readied spell is cast on the next spot you click (main.gd);
## right-click lets it go. The core decides what can be cast and does it; this only shows it and
## asks.

const Prompts = preload("res://prompts.gd")
const Spell = preload("res://codes.gd").Spell

## The numbers a spell takes in DuskWorld.spell_info() (main.gd reads it too).
const INFO := 12

## Readies a spell, by its number (main.gd's).
var ready_spell: Callable
## The bar's slot a spell is on, -1 for none (hotbar.gd's slot_of_spell): its number key.
var slot_of: Callable

var _names := PackedStringArray()
var _lines := PackedStringArray()
var _items := PackedStringArray()


## A new world: the spells' names and lines come from the core.
func start(dusk: Node) -> void:
	super(dusk)
	_names = dusk.spell_names()
	_lines = dusk.spell_lines()
	_items = dusk.item_names()


## Each frame: redraw if anything changed (only while it's open): what you know, your mana,
## `readied` (the spell readied now, -1 none), and the bar's keys.
func refresh(dead: bool, readied: int) -> void:
	if not _awake(dead):
		return
	var known: PackedInt32Array = _dusk.character_spells()
	# And the keys they're on: a spell moved on the bar moves its key here too.
	var keys := []
	for spell in known:
		keys.append(slot_of.call(spell) if slot_of.is_valid() else -1)
	var now := [known, _dusk.character_mana(), _dusk.spell_info(), readied, keys]
	if _changed(now):
		_draw(now[0], now[1], now[2], readied)


## What a spell costs, its words, its range, and how long it lasts or what it harms, as yours:
## "20 mana and sulphur  ·  2.5 s  ·  8 tiles  ·  25 to 35 damage", "12 mana  ·  1.5 s  ·  6 tiles
## ·  lasts 30 s".
func describe(spell: int, info: PackedInt32Array) -> String:
	var i := spell * INFO
	if i + INFO > info.size():
		return ""
	var mana := info[i + 1]
	# What it costs you, in your own pool (shard.rs): a Wizard's mana, a Cleric's faith, stamina.
	var pool: String = ["mana", "faith", "stamina"][clampi(info[i + 11], 0, 2)]
	var cost := "no %s" % pool if mana == 0 else "%d %s" % [mana, pool]
	if info[i + 7] >= 0 and info[i + 7] < _items.size():
		cost += " and " + _items[info[i + 7]]
	var line := "%s  ·  %.1f s  ·  %d tiles" % [cost, info[i + 2] / 10.0, info[i + 3]]
	if info[i + 9] > 0:
		line += "  ·  %s to %s damage" % [_points(info[i + 8]), _points(info[i + 9])]
	if info[i] != Spell.FIREBALL and info[i + 6] > 0:
		line += "  ·  lasts " + _span(info[i + 6])
	return line


## Each spell you know as the panel calls it, a line each: its name and what `describe` says (for a
## script's news: main.gd prints them).
func rows() -> PackedStringArray:
	var out := PackedStringArray()
	var info: PackedInt32Array = _dusk.spell_info()
	for spell in _dusk.character_spells():
		out.append((_names[spell] if spell < _names.size() else "?") + "  ·  " + describe(spell, info))
	return out


## Mana back a second, from thousandths of a point: "0.4", "0.56".
static func regen(thousandths: int) -> String:
	return String.num(thousandths / 1000.0, 2)


## Tenths of a point, as the card writes them: "25", "33.7".
static func _points(tenths: int) -> String:
	return str(tenths / 10) if tenths % 10 == 0 else "%.1f" % (tenths / 10.0)


## Seconds, as a person says them: "30 s", "2 min", "3 min 24 s".
static func _span(seconds: int) -> String:
	if seconds < 60:
		return "%d s" % seconds
	if seconds % 60 == 0:
		return "%d min" % (seconds / 60)
	return "%d min %d s" % [seconds / 60, seconds % 60]


func _draw(known: PackedInt32Array, mana: PackedInt32Array, info: PackedInt32Array,
		readied: int) -> void:
	if known.is_empty():
		_list.add_child(Look.line("Spells  ·  only a Wizard casts them", Look.HEADING))
		return
	var now := mana[0] if mana.size() > 2 else 0
	var most := mana[1] if mana.size() > 2 else 0
	var back := mana[2] if mana.size() > 2 else 0
	if most > 0:
		_list.add_child(Look.line("Spells  ·  %d of %d mana  ·  %s back a second" % [now, most, regen(back)], Look.HEADING))
	else:
		_list.add_child(Look.line("Spells  ·  from your shards", Look.HEADING))
	for k in known.size():
		var spell := known[k]
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 8)
		_list.add_child(row)
		var lines := VBoxContainer.new()
		lines.add_theme_constant_override("separation", 0)
		lines.custom_minimum_size = Vector2(340, 0)
		row.add_child(lines)
		var key := _key_for(spell)
		var called := Look.line(key + (_names[spell] if spell < _names.size() else "?") + "  ·  " + describe(spell, info), Look.BODY)
		if spell == readied:
			called.add_theme_color_override("font_color", Look.ARCANE)
		lines.add_child(called)
		var what := Look.line(_lines[spell] if spell < _lines.size() else "", Look.SMALL)
		what.modulate = Look.TEXT_DIM
		what.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		lines.add_child(what)
		var word := "Readied" if spell == readied else "Ready"
		row.add_child(Look.button(word, func() -> void: ready_spell.call(spell)))
	var hint := Look.line("Ready one, then click the spot to cast it on. Right-click lets it go. A blow breaks the words.", Look.SMALL)
	hint.modulate = Look.TEXT_DIM
	_list.add_child(hint)


## The number key a spell is on, as its cap and a space ("[2] "), by the bar's order (hotbar.gd);
## "" if it's on none (a fifth spell, say).
func _key_for(spell: int) -> String:
	var k: int = slot_of.call(spell) if slot_of.is_valid() else -1
	return Prompts.keyed("{power_%d} " % (k + 1)) if k >= 0 else ""
