local soft = { grass_block = true, moss_block = true }
local rag = noise { seed = 90, size = 4, octaves = 2 }

local function foliage(x, y, z, r, squash, leaves)
	sphere(x, y, z, { r * 1.3, r * squash * 1.3, r * 1.3 }, function(bx, by, bz)
		if get(bx, by, bz) then return nil end
		local d = math.sqrt(((bx - x) / r) ^ 2 + ((by - y) / (r * squash)) ^ 2 + ((bz - z) / r) ^ 2)
		return d + rag(bx, by, bz) * 0.35 < 0.95 and leaves or nil
	end)
end

-- Leaning trunk, spreading limbs, flat clouds of blossom.
local function cherry(x, z, size, seed)
	local y = top(x, z, 110)
	if not y then return end
	local lean = hash(seed, 1, 0) * 6.28
	local tx, tz = x + math.cos(lean) * size * 0.35, z + math.sin(lean) * size * 0.35
	local crown = y + size
	curve({ { x, y - 1, z }, { x + (tx - x) * 0.2, y + size * 0.4, z + (tz - z) * 0.2 }, { tx, crown, tz } }, { size * 0.14 + 0.4, 0.6 }, "cherry_wood")
	for i = 1, 4 do
		local a = i * 1.57 + hash(seed, i, 1)
		curve({ { x, y + 1, z }, { x + math.cos(a) * size * 0.2, y, z + math.sin(a) * size * 0.2 } }, { 0.9, 0.5 }, "cherry_wood")
	end
	local limbs = 6
	for i = 1, limbs do
		local a = lean + i / limbs * 6.28 + hash(seed, i, 2) * 0.6
		local reach = size * (0.5 + 0.35 * hash(seed, i, 3))
		local ly = crown + size * (0.3 * hash(seed, i, 4) - 0.1)
		local ex, ez = tx + math.cos(a) * reach, tz + math.sin(a) * reach
		curve({ { lerp(x, tx, 0.6), y + size * 0.6, lerp(z, tz, 0.6) }, { lerp(tx, ex, 0.5), lerp(crown, ly, 0.5) - 1, lerp(tz, ez, 0.5) }, { ex, ly, ez } }, { 0.8, 0.5 }, "cherry_wood")
		foliage(ex, ly + 1, ez, size * (0.3 + 0.1 * hash(seed, i, 5)), 0.55, "cherry_leaves")
	end
	foliage(tx, crown + size * 0.25, tz, size * 0.5, 0.55, "cherry_leaves")
	-- Petals on the ground below.
	for i = 1, size * 5 do
		local a, d = hash(seed, i, 6) * 6.28, math.sqrt(hash(seed, i, 7)) * size
		local px, pz = round(x + math.cos(a) * d), round(z + math.sin(a) * d)
		local py = top(px, pz, y + 3)
		if py and soft[get(px, py, pz) or ""] and not get(px, py + 1, pz) then
			set(px, py + 1, pz, "pink_petals[flower_amount=" .. (1 + math.floor(hash(seed, i, 8) * 3.99)) .. "]")
		end
	end
end

-- Tall spruce: ragged tiers that droop towards the tips.
local function spruce(x, z, h, seed)
	local y = top(x, z, 110)
	if not y then return end
	fill(x, y - 1, z, x, y + h - 2, z, "spruce_log")
	for i = 3, h do
		local t = (i - 3) / (h - 3)
		local tier = 1 - ((i + seed) % 4) / 4 * 0.5
		local r = (h * 0.24 * (1 - t) + 0.6) * tier
		fill(x - r - 1, y + i, z - r - 1, x + r + 1, y + i, z + r + 1, function(bx, by, bz)
			local dx, dz = bx - x, bz - z
			local d = math.sqrt(dx * dx + dz * dz) + rag(bx * 1.7, by, bz * 1.7) * 1.1
			if d <= r and not get(bx, by, bz) then return "spruce_leaves" end
		end)
	end
	set(x, y + h + 1, z, "spruce_leaves")
end

-- Stream: falls off the crag into a pool, then runs west and pours off the rim.
local level = 72
local course = { { -21, 0, -40 }, { -24, 0, -30 }, { -27, 0, -23 }, { -26, 0, -12 }, { -38, 0, -10 }, { -52, 0, -14 }, { -66, 0, -26 }, { -94, 0, -38 } }
local last
walk(course, function(x, _, z, t)
	local bx, bz = round(x), round(z)
	if ground.edge(x, z) > 0.985 then return end
	level = math.min(level, math.floor(ground.height(x, z)) - 0)
	local pool = math.max(0, 1 - math.abs(t - 0.36) * 9)
	local w = 2 + pool * 3.2
	for dx = -w - 2, w + 2 do
		for dz = -w - 2, w + 2 do
			local px, pz = round(bx + dx), round(bz + dz)
			local d = math.sqrt(dx * dx + dz * dz) + rag(px, pz) * 0.8
			if d < w then
				fill(px, level + 1, pz, px, level + 5, pz, function(a, b, c)
					return get(a, b, c) ~= "water" and "air" or nil
				end)
				set(px, level, pz, "water")
				if get(px, level - 1, pz) ~= "water" then set(px, level - 1, pz, { "gravel", 2, "clay", 1, "sand", 1 }) end
				if get(px, level - 1, pz) == nil then set(px, level - 1, pz, "stone") end
			elseif d < w + 1.6 and get(px, level, pz) ~= "water" then
				local under = get(px, level, pz)
				if not under then fill(px, level - 1, pz, px, level, pz, "moss_block") elseif hash(px, 0, pz, 4) < 0.35 then set(px, level, pz, { "mossy_cobblestone", "andesite", "moss_block" }) end
			end
		end
	end
	last = { bx, level, bz }
end, 0.4)
-- Curtains where the level drops, and the long fall from the rim.
repaint(function(x, y, z, name)
	if name ~= "water" then return nil end
	for _, d in { { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 } } do
		for drop = 1, 9 do
			if get(x + d[1], y, z + d[2]) or get(x + d[1], y - drop + 1, z + d[2]) then break end
			if get(x + d[1], y - drop, z + d[2]) == "water" then
				fill(x + d[1], y - drop + 1, z + d[2], x + d[1], y, z + d[2], "water[level=8]")
				break
			end
		end
	end
end, -100, 55, -60, 0, 80, 0)
if last then
	fill(last[1] - 4, last[2], last[3] - 1, last[1], last[2], last[3] + 1, "water")
	fill(last[1] - 4, last[2] + 1, last[3] - 2, last[1] + 1, last[2] + 4, last[3] + 2, "air")
	fill(last[1] - 6, last[2] - 46, last[3] - 1, last[1] - 4, last[2], last[3] + 1, function(x, y, z)
		local fade = (last[2] - y) / 46
		if x == last[1] - 4 and y < last[2] - 1 and not get(x, y, z) and hash(x, y // 6, z) < fade * 0.7 then return nil end
		if not get(x, y, z) and hash(x, y // 5, z, 2) > fade * 0.9 then return "water[level=8]" end
	end)
end

for i, c in { { -27, 9, 12 }, { 26, 12, 12 }, { -28, -36, 11 }, { 27, -9, 11 }, { -37, 38, 12 }, { 38, 37, 12 }, { 23, -31, 10 }, { 62, 8, 12 }, { -63, 16, 12 }, { -60, -6, 10 } } do
	cherry(c[1], c[2], c[3], i)
end
local planted = 0
for i = 1, 400 do
	local x, z = round(hash(i, 0, 1) * 170 - 85), round(hash(i, 0, 2) * 170 - 100)
	local e = ground.edge(x, z)
	local back = z < -30 and math.abs(x) > 27
	if e < 0.93 and (back or e > 0.72 and math.abs(z) > 14 and math.abs(x) > 14) and planted < 46 then
		local y = top(x, z, 110)
		local clear = y and soft[get(x, y, z) or ""]
		for dx = -3, 3, 3 do
			for dz = -3, 3, 3 do if y and get(x + dx, y + 5, z + dz) then clear = false end end
		end
		if clear then
			spruce(x, z, round(13 + hash(i, 0, 3) * 13), i)
			planted += 1
		end
	end
end

-- Ivy over the rim.
for i = 1, 900 do
	local a = i / 900 * 6.283
	for r = 102, 40, -1 do
		local x, z = round(math.cos(a) * r), round(-16 + math.sin(a) * r)
		if ground.edge(x, z) < 1 then
			local y = top(x, z, 80)
			if y and rag(x * 0.6, z * 0.6) > 0 then
				local ox, oz = round(math.cos(a) * (r + 1)), round(-16 + math.sin(a) * (r + 1))
				for k = 0, round(2 + hash(i, 0, 5) * 7) do
					if not get(ox, y - k, oz) then set(ox, y - k, oz, { "azalea_leaves", 3, "oak_leaves", 2, "flowering_azalea_leaves", 1 }) end
				end
			end
			break
		end
	end
end

-- Undergrowth: flowers in drifts, grass elsewhere, the odd bush or boulder.
local meadow = noise { seed = 55, size = 11, octaves = 2 }
local drifts = { "azure_bluet", "oxeye_daisy", "cornflower", "pink_tulip", "allium" }
for x = -100, 100 do
	for z = -116, 84 do
		if ground.edge(x, z) < 0.97 then
			local y = top(x, z, 90)
			if y and soft[get(x, y, z) or ""] then
				local h, m = hash(x, y, z, 3), meadow(x, z)
				if h < 0.004 then
					foliage(x, y + 1, z, 2 + hash(x, 1, z) * 1.2, 0.75, { "azalea_leaves", 2, "oak_leaves", 2, "flowering_azalea_leaves", 1 })
				elseif h < 0.0055 then
					kit.rock(x, y + 0.5, z, 1.5 + hash(x, 2, z), 0.8, { "andesite", "stone", "mossy_cobblestone" })
				elseif m > 0.3 and h < 0.4 then
					set(x, y + 1, z, drifts[math.floor(meadow(x + 300, z) * 2.5 + 2.5) % 5 + 1])
				elseif h < 0.3 + m * 0.2 then
					set(x, y + 1, z, h < 0.03 and "tall_grass" or h < 0.09 and "fern" or "short_grass")
				end
			end
		end
	end
end
