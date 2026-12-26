-- Round plaza with a compass inlay; the spawn point is its centre.
fill(-20, 64, -20, 20, 64, 20, function(x, y, z)
	local d = math.sqrt(x * x + z * z)
	if d > 19.4 then return nil end
	if d > 18.2 then return "polished_deepslate" end
	local a = math.atan2(z, x)
	-- Eight-pointed star: long points on the axes, short ones between.
	local function star(points, turn, long, short)
		local s = (a + turn) / (2 * math.pi) * points
		local f = math.abs(s - round(s)) * 2
		return d < lerp(long, short, f ^ 0.55)
	end
	if d < 2.6 then return d < 1.5 and "sea_lantern" or "gold_block" end
	if star(4, 0, 14.5, 3.2) then return math.abs(x) > math.abs(z) and "dark_prismarine" or "prismarine_bricks" end
	if star(4, math.pi / 4, 9.5, 3.5) then return "oxidized_cut_copper" end
	if d > 14.6 and d < 15.7 then return "chiseled_stone_bricks" end
	if d > 9.6 and d < 10.4 then return "polished_diorite" end
	if d < 14.6 then return ramp({ "calcite", "polished_diorite", "diorite" }, d / 15, x, y, z, 1.2) end
	return ramp({ "stone_bricks", "polished_andesite", "stone_bricks", "cracked_stone_bricks" }, 0.4, x, y, z, 2.6)
end)
fill(-20, 65, -20, 20, 80, 20, function(x, _, z) return x * x + z * z < 392 and "air" or nil end)

-- Low balustrade, open at the four roads.
for i = 0, 719 do
	local a = i / 720 * 2 * math.pi
	local x, z = round(math.cos(a) * 19), round(math.sin(a) * 19)
	if math.abs(x) > 5 and math.abs(z) > 5 then
		set(x, 65, z, (x + z) % 5 == 0 and "stone_bricks" or "stone_brick_wall")
		if (x + z) % 5 == 0 then set(x, 66, z, "stone_brick_slab") end
	end
end
for _, p in { { 7, 17 }, { -7, 17 }, { 17, 7 }, { 17, -7 }, { -17, 7 }, { -17, -7 }, { 7, -17 }, { -7, -17 } } do
	kit.lamp(p[1], 65, p[2])
end

-- Grand stair up to the cathedral terrace.
for i = 0, 6 do
	local z, y = -20 - i, 65 + i
	fill(-6, 60, z, 6, y - 1, z, "stone_bricks")
	fill(-5, y, z, 5, y, z, "stone_brick_stairs[facing=north]")
	fill(-1, y, z, 1, y, z, "polished_diorite_stairs[facing=north]")
	fill(-6, y + 1, z, 6, y + 14, z, "air")
	for s = -1, 1, 2 do
		fill(s * 6, 60, z, s * 7, y, z, kit.base)
		set(s * 6, y + 1, z, "deepslate_tile_wall")
		if i % 3 == 0 then
			set(s * 6, y + 1, z, "polished_deepslate")
			set(s * 6, y + 2, z, "lantern")
		end
	end
end
fill(-5, 71, -31, 5, 71, -27, function(x, y, z) return math.abs(x) <= 1 and "polished_diorite" or ramp({ "stone_bricks", "andesite", "polished_andesite" }, 0.5, x, y, z, 2.5) end)
fill(-5, 72, -31, 5, 82, -27, "air")

-- Worn roads leading out: denser in the middle, breaking up into the grass.
local drift = noise { seed = 3, size = 6, octaves = 2 }
local paved = { grass_block = true, moss_block = true }
function road(points, width)
	-- Find each column's distance to the centre line first, so the wear pattern follows the road.
	local near = {}
	walk(points, function(x, _, z)
		for bx = round(x) - width - 2, round(x) + width + 2 do
			for bz = round(z) - width - 2, round(z) + width + 2 do
				bx, bz = round(bx), round(bz)
				local d = math.sqrt((bx - x) ^ 2 + (bz - z) ^ 2) + drift(bx, bz) * 1.3
				local key = bx * 1000 + bz
				if d < width and (not near[key] or d < near[key][3]) then near[key] = { bx, bz, d } end
			end
		end
	end)
	for _, c in near do
		local y = top(c[1], c[2], 80)
		if y and paved[get(c[1], y, c[2]) or ""] then
			set(c[1], y, c[2], ramp({ "stone_bricks", "andesite", "cobblestone", "gravel" }, c[3] / width, c[1], y, c[2], 1.3))
		end
	end
end
road({ { 0, 0, 18 }, { 1, 0, 30 }, { -2, 0, 42 }, { 0, 0, 64 } }, 3.4)
road({ { 18, 0, 0 }, { 32, 0, 3 }, { 48, 0, -4 }, { 76, 0, -4 } }, 3.2)
road({ { -18, 0, 0 }, { -32, 0, -3 }, { -48, 0, 4 }, { -76, 0, 2 } }, 3.2)
road({ { -28, 0, -2 }, { -33, 0, 14 }, { -28, 0, 27 }, { -12, 0, 34 }, { 1, 0, 34 } }, 2.4)
road({ { 28, 0, 2 }, { 35, 0, 16 }, { 28, 0, 28 }, { 12, 0, 34 }, { 1, 0, 34 } }, 2.4)
