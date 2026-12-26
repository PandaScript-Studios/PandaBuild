-- Stacked sugar cane farm. Each level has two rows that share one water channel.
-- An observer watches where the third cane grows. It powers a line of dust, which fires the whole row's pistons.
local LENGTH, LEVELS, HEIGHT = 16, 4, 6
local TOP = 1 + LEVELS * HEIGHT

-- `z` is the row of canes and `out` points away from the water.
local function row(y, z, out)
	local facing = if out < 0 then "south" else "north"
	for x = 1, LENGTH do
		-- Mud is lower than a full block, so the hoppers underneath can reach items lying on it.
		set(x, y, z, "hopper[facing=west]")
		set(x, y + 1, z, "mud")
		set(x, y + 2, z, "sugar_cane")

		set(x, y, z + out, "polished_deepslate")
		set(x, y + 1, z + out, "polished_deepslate")
		set(x, y + 2, z + out, "deepslate_tiles")
		set(x, y + 3, z + out, `piston[facing={facing}]`)
		set(x, y + 4, z + out, `observer[facing={facing}]`)
		set(x, y + 5, z + out, "polished_deepslate")
		set(x, y + 3, z + out * 2, "polished_deepslate")
		set(x, y + 4, z + out * 2, "redstone_wire")
	end
end

for level = 0, LEVELS - 1 do
	local y = 1 + level * HEIGHT
	row(y, 0, -1)
	row(y, 2, 1)
	fill(1, y, 1, LENGTH, y, 1, "polished_deepslate")
	fill(1, y + 1, 1, LENGTH, y + 1, 1, "water")
	fill(1, y + 2, 1, LENGTH, y + 4, 1, "glass")
	-- Mobs fit between the canes, so the wall between the rows also lights them.
	for x = 2, LENGTH, 4 do
		set(x, y + 3, 1, "ochre_froglight")
	end
	fill(1, y + 5, 0, LENGTH, y + 5, 2, "glass")
end

-- End walls. Hopper columns inside the west one bring every level down to the storage.
for _, x in { 0, LENGTH + 1 } do
	fill(x, 0, -1, x, TOP - 1, 3, "deepslate_tiles")
	for _, z in { -2, 4 } do
		fill(x, 0, z, x, TOP - 1, z, "polished_basalt")
	end
end
-- Endermen would spawn on dark ledges too and carry the mud away, so every ledge is lit and the roof is slabs.
fill(0, TOP, -2, LENGTH + 1, TOP, 4, "deepslate_tile_slab")
for level = 0, LEVELS - 1 do
	for x = 2, LENGTH, 5 do
		local ceiling = if level == LEVELS - 1 then TOP else 1 + (level + 1) * HEIGHT + 3
		set(x, ceiling - 1, -2, "lantern[hanging=true]")
		set(x, ceiling - 1, 4, "lantern[hanging=true]")
	end
end
for _, z in { 0, 2 } do
	fill(0, 1, z, 0, TOP - HEIGHT, z, "hopper[facing=down]")
	set(0, 0, z, "barrel[facing=west]")
	output(0, 0, z, "storage")
end

watch(1, 5, -2, "dust")
watch(1, 4, -1, "first piston")
-- Grows one cane by hand to show the wiring in the trace.
at(20, "setblock ~1 ~4 ~0 sugar_cane")
at(40, "setblock ~1 ~5 ~0 sugar_cane")
