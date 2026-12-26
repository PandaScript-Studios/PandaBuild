-- Entrance faces +z. Local origin is the middle of the crossing floor.
local function tower(cx, cz, r, h, spire)
	local wall = kit.masonry(0, h)
	kit.oct_fill(cx, -3, 2, cz, r + 1, function(x, y, z) return ramp({ "deepslate_bricks", "polished_deepslate", "tuff_bricks" }, (y + 3) / 6, x, y, z) end)
	kit.moulding(cx, 3, cz, r + 1, "deepslate_brick_stairs", "bottom")
	kit.oct_fill(cx, 3, h, cz, r, wall, r - 2)
	-- Corner ribs run the full height so the tower never reads as a flat tube.
	local c = round(r * 0.42)
	for y = 3, h do
		for sx = -1, 1, 2 do
			for sz = -1, 1, 2 do
				set(cx + sx * c, y, cz + sz * (r + 1), y % 9 == 0 and "chiseled_stone_bricks" or "polished_andesite")
				set(cx + sx * (r + 1), y, cz + sz * c, y % 9 == 0 and "chiseled_stone_bricks" or "polished_andesite")
			end
		end
	end
	for y = 14, h - 6, 13 do
		kit.moulding(cx, y, cz, r + 1, "stone_brick_stairs", "top")
		kit.oct_fill(cx, y + 1, y + 1, cz, r + 1, "stone_brick_slab", r)
	end
	-- Corbelled gallery under the spire.
	kit.moulding(cx, h - 1, cz, r + 1, "stone_brick_stairs", "top")
	kit.moulding(cx, h, cz, r + 2, "deepslate_brick_stairs", "top")
	kit.oct_fill(cx, h, h, cz, r + 1, "deepslate_bricks")
	kit.oct_fill(cx, h + 1, h + 1, cz, r + 2, "polished_deepslate")
	fill(cx - r - 2, h + 2, cz - r - 2, cx + r + 2, h + 3, cz + r + 2, function(x, y, z)
		local d = kit.oct(x - cx, z - cz)
		if d <= r + 2.2 and d > r + 1.2 then
			if y == h + 2 then return "deepslate_brick_wall" end
			if (x + z) % 3 == 0 then return "deepslate_brick_wall" end
		end
	end)
	-- Open belfry: eight piers, lit from inside.
	kit.oct_fill(cx, h + 2, h + 7, cz, r, function(x, y, z)
		local dx, dz = math.abs(x - cx), math.abs(z - cz)
		if y == h + 7 then return "polished_deepslate" end
		if math.min(dx, dz) < r * 0.36 then return nil end
		return "calcite"
	end, r - 1.5)
	kit.oct_fill(cx, h + 2, h + 2, cz, r - 3, "shroomlight")
	kit.moulding(cx, h + 8, cz, r + 1, "deepslate_brick_stairs", "top")
	kit.oct_fill(cx, h + 8, h + 8, cz, r, "deepslate_bricks")
	kit.spire(cx, h + 9, cz, r, spire)
end

local function slope(i) return i <= 2 and i + 1 or round(3 + (i - 2) * 1.9) end

local half = part(function()
	-- Aisle: low side wing with buttresses.
	fill(-16, -3, -22, -9, 1, 2, kit.base)
	fill(-15, 2, -21, -15, 9, 1, kit.masonry(0, 14))
	fill(-15, 2, -21, -9, 9, -21, kit.masonry(0, 14))
	fill(-15, 2, 1, -9, 9, 1, kit.masonry(0, 14))
	fill(-14, 1, -20, -9, 1, 0, function(x, _, z) return (x + z) % 2 == 0 and "polished_andesite" or "polished_diorite" end)
	local arch = part(function() kit.window(0, 0, 0, 1, 5) end)
	for z = -17, -1, 5 do
		arch:paste(-16, 4, z - 1, { turn = 1 })
	end
	-- Stepped buttresses with flying arches up to the nave.
	for z = -21, 1, 5 do
		fill(-18, -3, z, -16, 5, z, kit.base)
		fill(-17, 6, z, -16, 10, z, "tuff_bricks")
		set(-18, 6, z, "deepslate_brick_stairs[facing=east]")
		set(-17, 11, z, "stone_brick_stairs[facing=east]")
		fill(-16, 11, z, -16, 13, z, "polished_andesite")
		set(-16, 14, z, "stone_brick_wall")
		set(-16, 15, z, "stone_brick_wall")
		for i = 0, 5 do
			local y = 12 + round(6 * math.sin(i / 5 * 1.3))
			set(-15 + i, y, z, "stone_bricks")
			set(-15 + i, y + 1, z, "stone_brick_stairs[facing=east]")
			set(-15 + i, y - 1, z, "stone_brick_stairs[facing=west,half=top]")
		end
	end
	for i = 0, 6 do
		fill(-16 + i, 10 + math.floor(i / 2), -22, -16 + i, 10 + math.floor(i / 2), 2, function(x, y, z)
			local tone = ramp(kit.roof, i / 7, x, y, z, 0.8)
			return i % 2 == 0 and ({ dark_prismarine = "dark_prismarine_slab", warped_planks = "warped_slab", oxidized_cut_copper = "oxidized_cut_copper_slab", weathered_cut_copper = "weathered_cut_copper_slab" })[tone] or tone
		end)
	end
	-- Nave wall with clerestory windows.
	fill(-9, -3, -22, -9, 22, 8, kit.masonry(0, 26))
	fill(-9, 2, -20, -9, 8, 0, function(_, y, z) return (z % 5 ~= 4 and y < 8) and "air" or nil end)
	local clerestory = part(function() kit.window(0, 0, 0, 1, 5) end)
	for z = -17, 3, 5 do
		clerestory:paste(-10, 15, z - 1, { turn = 1 })
	end
	fill(-10, 23, -22, -10, 23, 8, "stone_brick_stairs[half=top,facing=east]")
	fill(-9, 23, -22, -9, 23, 8, "polished_andesite")
	-- Rows of columns inside.
	for z = -21, 4, 5 do
		fill(-8, 2, z, -8, 20, z, "polished_andesite")
		set(-8, 21, z, "stone_brick_stairs[half=top,facing=west]")
		set(-7, 22, z, "stone_brick_stairs[half=top,facing=west]")
		set(-7, 9, z, "lantern[hanging=true]")
		set(-7, 10, z, "stone_brick_stairs[half=top,facing=west]")
	end
end)

local function front()
	fill(-9, -3, 8, 9, 23, 8, kit.masonry(0, 26))
	-- Gable wall, stepping with the roof.
	for x = -9, 9 do
		fill(x, 24, 8, x, 23 + slope(9 - math.abs(x)), 8, kit.masonry(0, 26))
	end
	-- Three nested arches pull the eye into the doorway.
	for ring = 0, 2 do
		local z, w = 11 - ring, 4 - ring
		fill(-w - 1, 1, z, w + 1, 13 - ring, z, function(x, y)
			local a = math.abs(x)
			local top = 11 - ring - math.max(0, a - 1) * 1.2 + (a == 0 and 1 or 0)
			if a <= w and y <= top then return "air" end
			if y <= top + 1.5 then return ring == 1 and "polished_deepslate" or "stone_bricks" end
		end)
	end
	fill(-2, 1, 8, 2, 8, 8, function(x, y) return y <= 8 - math.max(0, math.abs(x) - 1) and "air" or nil end)
	for s = -1, 1, 2 do
		fill(s * 6, -3, 9, s * 6, 12, 11, "polished_andesite")
		fill(s * 6, 13, 9, s * 6, 14, 10, "stone_bricks")
		set(s * 6, 13, 11, "stone_brick_wall")
		set(s * 6, 14, 11, "lantern")
		set(s * 6, 15, 10, "stone_brick_wall")
	end
	fill(-5, 13, 9, 5, 13, 10, "stone_brick_stairs[facing=north]")
	fill(-5, 12, 9, 5, 12, 11, function(x, y, z) return get(x, y, z) and "polished_andesite" or nil end)
	-- Rose window.
	local tints = { "yellow_stained_glass", "orange_stained_glass", "light_blue_stained_glass", "cyan_stained_glass", "blue_stained_glass" }
	fill(-6, 14, 8, 6, 26, 9, function(x, y, z)
		local dx, dy = x, y - 20
		local d = math.sqrt(dx * dx + dy * dy)
		if d > 6.3 then return nil end
		if d > 5.3 then return z == 9 and "stone_bricks" or "polished_andesite" end
		if z == 9 then return "air" end
		local a = math.atan2(dy, dx) / math.pi * 4
		if d > 1.5 and math.abs(a - round(a)) < 0.16 then return "polished_deepslate" end
		return tints[clamp(math.floor(d) + 1, 1, 5)]
	end)
	fill(-10, 13, 9, 10, 13, 9, function(x) return math.abs(x) > 6 and "stone_brick_stairs[half=top,facing=north]" or nil end)
	kit.window(0, 30, 9, 0, 5)
end

return function(ox, oy, oz)
	part(function()
		fill(-8, 0, -22, 8, 0, 8, "polished_andesite")
		fill(-8, 1, -21, 8, 22, 7, "air")
		half:paste(0, 0, 0)
		half:paste(0, 0, 0, { mirror = true })
		fill(-8, 1, -22, 8, 1, 7, function(x, _, z)
			if math.abs(x) <= 1 then return "cyan_terracotta" end
			if math.abs(x) == 2 then return "chiseled_stone_bricks" end
			return (math.floor(x / 2) + math.floor(z / 2)) % 2 == 0 and "polished_diorite" or "polished_andesite"
		end)
		fill(-8, 2, -22, 8, 23, -22, kit.masonry(0, 26))
		front()
		kit.gable(0, 23, -23, 10, 10, slope, kit.roof, "dark_oak_planks")
		for z = -20, 8, 4 do
			set(0, 24 + slope(10), z, "dark_prismarine_stairs[facing=" .. (z % 8 == 0 and "south" or "north") .. "]")
		end
		tower(0, -24, 9, 50, 38)
		tower(-14, 8, 5, 30, 24)
		tower(14, 8, 5, 30, 24)
		for _, w in { { -14, 13, 0 }, { 14, 13, 0 } } do
			kit.window(w[1], 18, w[2], 0, 6)
			kit.window(w[1], 6, w[2], 0, 5)
		end
		local slit = part(function() kit.window(0, 0, 0, 1, 9) end)
		for t = 0, 3 do
			local d = { { 0, 9 }, { -9, 0 }, { 0, -9 }, { 9, 0 } }
			slit:paste(d[t + 1][1], 36, -24 + d[t + 1][2], { turn = t })
		end
		-- Altar: a crystal on a stepped dais, the end of the view down the nave.
		for i = 0, 2 do
			fill(-5 + i, 2 + i, -14, 5 - i, 2 + i, -10 - i, "polished_deepslate")
			fill(-5 + i, 2 + i, -9 - i, 5 - i, 2 + i, -9 - i, "polished_deepslate_stairs[facing=north]")
		end
		fill(-1, 5, -13, 1, 5, -12, "chiseled_deepslate")
		kit.rock(0, 9, -13, 1.6, 2, { "amethyst_block", 3, "sea_lantern", 1 })
		for s = -1, 1, 2 do
			fill(s * 4, 3, -13, s * 4, 6, -13, "polished_blackstone_wall")
			set(s * 4, 7, -13, "soul_lantern")
			fill(s * 3, 14, -14, s * 3, 14, -14, "cyan_wall_banner[facing=south]")
		end
		-- Forecourt and steps.
		fill(-9, 0, 9, 9, 0, 16, function(x, _, z) return math.abs(x) <= 2 and "polished_diorite" or ramp({ "stone_bricks", "polished_andesite", "andesite" }, 0.5, x, 0, z, 3) end)
	end):paste(ox, oy, oz)
end
