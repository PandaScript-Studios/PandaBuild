-- Hostile mob tower: dark floors, water channels to a central shaft, and a drop that kills on landing.
local LAYERS, FIRST, GAP = 3, 28, 4
local TOP = FIRST + LAYERS * GAP

-- Walls and roof keep every floor completely dark.
fill(-10, FIRST - 2, -10, 9, TOP, 9, "deepslate_bricks")
fill(-9, FIRST, -9, 8, TOP - 1, 8, "air")
fill(-2, 0, -2, 1, FIRST - 1, 1, "deepslate_bricks")

for layer = 0, LAYERS - 1 do
	local y = FIRST + layer * GAP
	fill(-9, y - 1, -9, 8, y, 8, "deepslate_tiles")
	for i = -9, 8 do
		for side = -1, 0 do
			set(i, y, side, "air")
			set(side, y, i, "air")
		end
	end
	-- Spiders are too wide for the shaft and would fill the mob cap. A carpet in every 3x3 leaves them no room to spawn.
	for _, x in { -8, -5, -2, 1, 4, 7 } do
		for _, z in { -8, -5, -2, 1, 4, 7 } do
			set(x, y + 1, z, "gray_carpet")
		end
	end
	-- Water runs eight blocks from a source, which ends exactly at the shaft.
	for side = -1, 0 do
		set(-9, y, side, "water")
		set(8, y, side, "water")
		set(side, y, -9, "water")
		set(side, y, 8, "water")
	end
end
fill(-1, 1, -1, 0, TOP - 1, 0, "air")

-- Four hoppers under the drop, all ending in one double chest.
set(-1, 0, -1, "hopper[facing=south]")
set(0, 0, -1, "hopper[facing=south]")
set(-1, 0, 0, "hopper[facing=south]")
set(0, 0, 0, "hopper[facing=south]")
set(-1, 0, 1, "chest[facing=south,type=right]")
set(0, 0, 1, "chest[facing=south,type=left]")
output(-1, 0, 1, "collection chest")
output(0, 0, 1, "collection chest")

-- Far enough for mobs to spawn on the top floor, close enough that they keep walking on the lowest.
player(0, TOP + 21, 0)
