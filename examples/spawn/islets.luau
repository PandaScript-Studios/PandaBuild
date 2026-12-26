-- Three satellite islands, each holding a broken ring portal, reached by arched bridges.
local spur = noise { seed = 71, size = 14, octaves = 2, kind = "ridged" }
local wob = noise { seed = 72, size = 12, octaves = 2 }

local function islet(cx, y, cz, r, cover)
	fill(cx - r - 4, y - 44, cz - r - 4, cx + r + 4, y + 2, cz + r + 4, function(x, by, z)
		local dx, dz = x - cx, z - cz
		local e = math.sqrt(dx * dx + dz * dz) / (r + wob(x, z) * 3.5)
		if e >= 1 then return nil end
		local top = y - round(2 * smoothstep(0.8, 1, e))
		local bottom = y - 4 - 32 * (1 - e) ^ 1.1 * (0.5 + 0.6 * (spur(x, z) + 1) / 2)
		if by > top or by < bottom then return nil end
		if by == top then return cover[1] end
		if by > top - 3 then return cover[2] end
		return ramp(ground.rock, (by - y + 36) / 34, x, by, z, 1.6)
	end)
end

-- The ring stands across the road (in the x/y plane), 9 blocks in radius, crumbling at one shoulder.
local function portal(glass, accent, light)
	return part(function()
		fill(-13, 0, -2, 13, 24, 2, function(x, y, z)
			local dx, dy = x, y - 10
			local d = math.sqrt(dx * dx + dy * dy)
			local a = math.atan2(dy, dx)
			local broken = a > 0.55 and a < 0.95 + 0.12 * math.abs(z)
			if d < 8.4 and z == 0 and not broken or d < 7.5 and z == 0 then
				local swirl = math.sin(a * 3 + d * 0.9)
				return swirl > 0.35 and glass[1] or swirl > -0.4 and glass[2] or glass[3]
			end
			if d < 8.4 or d > 11.4 or broken then return nil end
			if math.abs(z) == 2 and (d < 9.4 or d > 10.6) then return nil end
			local block = math.floor((a / math.pi * 8) % 1 * 8)
			if math.abs(z) == 2 then return block == 0 and light or accent end
			if d > 10.5 and block < 2 then return "chiseled_stone_bricks" end
			return ramp({ "deepslate_bricks", "tuff_bricks", "stone_bricks", "polished_diorite" }, y / 22, x, y, z, 1.2)
		end)
		-- Fallen pieces hang where the ring broke.
		kit.rock(10, 19, 0, 1.4, 1, "stone_bricks")
		kit.rock(13, 22, 1, 1, 1, "tuff_bricks")
		fill(-9, 0, -4, 9, 0, 6, function(x, y, z) return math.abs(x) + math.abs(z - 1) < 12 and "polished_deepslate" or nil end)
		fill(-6, 1, -2, 6, 1, 3, "stone_brick_slab")
		fill(-6, 1, -1, 6, 1, 1, "stone_bricks")
		for s = -1, 1, 2 do kit.lamp(s * 9, 1, 6) end
	end)
end

-- Stone bridge: humped deck, arch below, parapet and lamps. Runs from (0,0,0) towards +z.
local function bridge(length, rise)
	return part(function()
		for z = 0, length do
			local t = z / length
			local deck = math.sin(t * math.pi) * 4 + rise * smoothstep(0, 1, t)
			local y = math.floor(deck)
			local belly = y - 1 - round(7 * math.abs(2 * t - 1) ^ 2.2)
			for x = -3, 3 do
				local side = math.abs(x) == 3
				fill(x, belly, z, x, y, z, side and kit.masonry(-10, 6) or { "stone_bricks", 4, "andesite", 1, "mossy_stone_bricks", 1 })
				if not side then set(x, y, z, x == 0 and "polished_diorite" or ramp({ "andesite", "stone_bricks", "polished_andesite" }, 0.5, x, y, z, 2)) end
				if not side and deck - y >= 0.5 then set(x, y + 1, z, "stone_brick_slab") end
			end
			for s = -1, 1, 2 do
				set(s * 3, y + 1, z, "stone_bricks")
				set(s * 3, y + 2, z, z % 6 == 0 and "polished_andesite" or "stone_brick_wall")
				if z % 12 == 6 then
					fill(s * 3, y + 2, z, s * 3, y + 3, z, "polished_deepslate_wall")
					set(s * 3, y + 4, z, "lantern")
				end
				set(s * 4, belly, z, "stone_brick_stairs[half=top,facing=" .. (s > 0 and "west" or "east") .. "]")
				set(s * 4, y, z, "stone_brick_stairs[half=top,facing=" .. (s > 0 and "west" or "east") .. "]")
			end
		end
	end)
end

local routes = {
	-- start of the bridge, turn (+z turned clockwise), length, look
	{ x = 73, z = -4, turn = 3, cover = { "red_sand", "red_sandstone" }, glass = { "yellow_stained_glass", "orange_stained_glass", "red_stained_glass" }, accent = "cut_copper", light = "ochre_froglight" },
	{ x = -73, z = 3, turn = 1, cover = { "moss_block", "dirt" }, glass = { "pink_stained_glass", "magenta_stained_glass", "purple_stained_glass" }, accent = "purpur_block", light = "pearlescent_froglight" },
	{ x = 0, z = 58, turn = 0, cover = { "snow_block", "packed_ice" }, glass = { "white_stained_glass", "light_blue_stained_glass", "blue_stained_glass" }, accent = "prismarine_bricks", light = "sea_lantern" },
}
for _, r in routes do
	local dx = r.turn == 3 and 1 or r.turn == 1 and -1 or 0
	local dz = r.turn == 0 and 1 or 0
	local y, length = round(ground.height(r.x, r.z)), 34
	local ex, ez = r.x + dx * (length + 14), r.z + dz * (length + 14)
	islet(ex, y + 3, ez, 17, r.cover)
	bridge(length, 3):paste(r.x, y, r.z, { turn = r.turn })
	portal(r.glass, r.accent, r.light):paste(ex + dx * 3, y + 3, ez + dz * 3, { turn = (r.turn + 2) % 4 })
end

-- Small rocks drifting around the main island.
for i = 0, 15 do
	local a = i / 16 * 2 * math.pi + hash(i, 1, 0)
	local d = 98 + hash(i, 2, 0) * 26
	local x, y, z = math.cos(a) * d, 30 + hash(i, 3, 0) * 44, -16 + math.sin(a) * d
	if math.abs(x) > 12 and math.abs(z) > 12 then
		local r = 2 + hash(i, 4, 0) * 3.5
		kit.rock(x, y, z, r, 0.9, ground.rock[4])
		repaint(function(bx, by, bz, name)
			if name == "tuff" and get(bx, by + 1, bz) == nil then return "grass_block" end
			return ramp(ground.rock, (by - y) / r * 0.5 + 0.5, bx, by, bz, 1.5)
		end, x - 7, y - 7, z - 7, x + 7, y + 7, z + 7)
	end
end
