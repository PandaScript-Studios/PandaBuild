-- Shapes shared by the buildings, so the whole spawn speaks one language.
local kit = {}

kit.wall = { "calcite", 5, "diorite", 2, "polished_diorite", 1 }
kit.base = { "deepslate_bricks", 4, "deepslate_tiles", 2, "cracked_deepslate_bricks", 1, "polished_deepslate", 1 }
kit.trim = "polished_andesite"
kit.roof = { "dark_prismarine", "dark_prismarine", "warped_planks", "warped_planks", "oxidized_cut_copper" }
local stairs = {
	dark_prismarine = "dark_prismarine_stairs", warped_planks = "warped_stairs",
	oxidized_cut_copper = "oxidized_cut_copper_stairs", weathered_cut_copper = "weathered_cut_copper_stairs",
	dark_oak_planks = "dark_oak_stairs", spruce_planks = "spruce_stairs",
}

function kit.oct(x, z)
	x, z = math.abs(x), math.abs(z)
	return math.max(x, z, (x + z) * 0.7071)
end

-- Darker at the foot and lighter towards the top, like weathered masonry.
function kit.masonry(y0, y1)
	local tones = { "tuff_bricks", "polished_andesite", "polished_diorite", "calcite", "calcite", "calcite" }
	return function(x, y, z)
		if hash(x, y, z, 9) < 0.07 then return "diorite" end
		return ramp(tones, (y - y0) / (y1 - y0) * 1.6, x, y, z, 0.8)
	end
end

function kit.oct_fill(cx, y1, y2, cz, r, block, inner)
	fill(cx - r, y1, cz - r, cx + r, y2, cz + r, function(x, y, z)
		local d = kit.oct(x - cx, z - cz)
		if d <= r + 0.2 and (not inner or d > inner + 0.2) then
			return type(block) == "function" and block(x, y, z) or block
		end
	end)
end

-- A ring of stairs around an octagon: a moulding when upside down.
function kit.moulding(cx, y, cz, r, name, half)
	fill(cx - r, y, cz - r, cx + r, y, cz + r, function(x, _, z)
		local dx, dz = x - cx, z - cz
		local d = kit.oct(dx, dz)
		if d <= r + 0.2 and d > r - 0.8 then
			local f = math.abs(dx) > math.abs(dz) and (dx > 0 and "west" or "east") or (dz > 0 and "north" or "south")
			return name .. "[facing=" .. f .. ",half=" .. half .. "]"
		end
	end)
end

-- Concave spire with a flared skirt, a colour ramp and a gilded finial.
function kit.spire(cx, y, cz, r, h, tones)
	tones = tones or kit.roof
	for i = 0, h do
		local t = i / h
		local rr = (r + 1.4) * (1 - t) ^ 1.3 + 0.35 * (1 - t)
		fill(cx - r - 2, y + i, cz - r - 2, cx + r + 2, y + i, cz + r + 2, function(x, yy, z)
			local dx, dz = x - cx, z - cz
			local d = kit.oct(dx, dz)
			if d <= rr then
				-- Raised ribs along the eight corners catch the light.
				local rib = math.abs(math.abs(dx) - math.abs(dz) * 2.4) < 0.6 or math.abs(math.abs(dz) - math.abs(dx) * 2.4) < 0.6
				if rib and d > rr - 1.2 and r > 5 then return "dark_prismarine" end
				return ramp(tones, t, x, yy, z, 0.9)
			end
		end)
	end
	set(cx, y + h, cz, "weathered_cut_copper")
	set(cx, y + h + 1, cz, "gold_block")
	set(cx, y + h + 2, cz, "polished_blackstone_wall")
	set(cx, y + h + 3, cz, "end_rod")
	set(cx, y + h + 4, cz, "lightning_rod")
end

-- Pointed window on a wall that faces +z: recessed glass, stone surround, sill.
function kit.window(x, y, z, w, h, glass)
	fill(x - w - 1, y - 1, z, x + w + 1, y + h + 1, z, function(bx, by)
		local dx, up = math.abs(bx - x), by - y
		local arch = h - math.max(0, dx - 0) * 1.0
		if dx <= w and up >= 0 and up <= arch then
			set(bx, by, z + 1, "air")
			set(bx, by, z, "air")
			set(bx, by, z - 1, glass or ((dx == 0 and w > 0) and "polished_deepslate_wall" or "light_blue_stained_glass"))
			return nil
		end
	end)
	for dx = -w - 1, w + 1 do
		local a = math.abs(dx)
		local top = y + h - a + 1
		if a <= w then
			set(x + dx, top, z + 1, dx == 0 and "chiseled_stone_bricks" or ("stone_brick_stairs[half=top,facing=" .. (dx < 0 and "west" or "east") .. "]"))
		else
			fill(x + dx, y, z + 1, x + dx, top + 1, z + 1, "stone_bricks")
		end
	end
	fill(x - w - 1, y - 1, z + 1, x + w + 1, y - 1, z + 1, "stone_brick_stairs[half=top,facing=north]")
end

-- Gable roof with its ridge along z. slope(i) is the height above the eave, i blocks in from it.
function kit.gable(x, y, z1, z2, half, slope, tones, verge)
	local last = slope(half)
	for i = -1, half do
		local lo, hi = slope(i), slope(math.min(i + 1, half))
		local n = math.max(hi - lo, 1)
		for s = -1, 1, 2 do
			local bx = x + s * (half - i)
			for z = z1, z2 do
				local rim = z == z1 or z == z2
				for k = 0, n - 1 do
					local t = (lo + k) / last
					local block = rim and verge or ramp(tones, t, bx, y + lo + k, z, 0.8)
					if k == n - 1 and i < half then
						block = (stairs[block] or block) .. (stairs[block] and ("[facing=" .. (s < 0 and "east" or "west") .. "]") or "")
					end
					set(bx, y + lo + k, z, block)
				end
				if rim or i < 0 then
					set(bx, y + lo - 1, z, (stairs[verge] or verge) .. (stairs[verge] and ("[half=top,facing=" .. (s < 0 and "west" or "east") .. "]") or ""))
				elseif i >= 0 and n > 1 then
					set(bx, y + lo - 1, z, tones[1])
				end
			end
		end
	end
	return y + last
end

-- Stone post with a hanging lantern on each arm.
function kit.lamp(x, y, z)
	set(x, y, z, "polished_deepslate")
	fill(x, y + 1, z, x, y + 3, z, "polished_deepslate_wall")
	set(x, y + 4, z, "chiseled_deepslate")
	set(x, y + 5, z, "polished_deepslate_slab")
	for _, d in { { 1, 0, "west" }, { -1, 0, "east" }, { 0, 1, "north" }, { 0, -1, "south" } } do
		set(x + d[1], y + 4, z + d[2], "polished_deepslate_stairs[half=top,facing=" .. d[3] .. "]")
		set(x + d[1], y + 3, z + d[2], "lantern[hanging=true]")
	end
end

-- Boulders and floating islands: a lumpy ball, wider than tall.
local lump = noise { seed = 44, size = 7, octaves = 2 }
function kit.rock(x, y, z, r, squash, block)
	sphere(x, y, z, { r * 1.3, r * squash * 1.3, r * 1.3 }, function(bx, by, bz)
		local d = math.sqrt(((bx - x) / r) ^ 2 + ((by - y) / (r * squash)) ^ 2 + ((bz - z) / r) ^ 2)
		return d + lump(bx, by, bz) * 0.3 < 1 and block or nil
	end)
end

return kit
