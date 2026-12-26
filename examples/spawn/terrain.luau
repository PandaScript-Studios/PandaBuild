local outline = noise { seed = 11, size = 60, octaves = 3 }
local hills = noise { seed = 5, size = 46, octaves = 2 }
local ridges = noise { seed = 8, size = 30, octaves = 3, kind = "ridged" }
local strata = noise { seed = 21, size = 26, octaves = 2 }
local patch = noise { seed = 31, size = 13, octaves = 2 }
local CX, CZ = 0, -16

-- 0 in the middle of the island, 1 on its rim.
local function edge(x, z)
	local dx, dz = x - CX, z - CZ
	local d = math.sqrt(dx * dx + dz * dz)
	local a = math.atan2(dz, dx)
	return d / (78 + 15 * outline(math.cos(a) * 55, math.sin(a) * 55))
end

-- Level ground for the houses; village.luau builds on these.
local pads = {
	{ x = -46, z = 17, turn = 3 }, { x = -40, z = -21, turn = 0 }, { x = -21, z = 44, turn = 2 },
	{ x = 22, z = 44, turn = 2 }, { x = 46, z = 19, turn = 1 }, { x = 43, z = -19, turn = 0 },
}

local function rolling(x, z)
	return 64.4 + (hills(x, z) * 4.5 + 1) * smoothstep(20, 44, math.sqrt(x * x + z * z))
end
for _, p in pads do p.y = round(rolling(p.x, p.z)) end

local function height(x, z)
	local plaza = math.sqrt(x * x + z * z)
	local h = plaza < 21 and 64 or rolling(x, z)
	for _, p in pads do
		local d = math.max(math.abs(x - p.x), math.abs(z - p.z))
		h = lerp(p.y, h, smoothstep(8, 15, d))
	end
	-- The cathedral stands on a raised crag behind the plaza.
	local ex, ez = x / 33, (z + 50) / 33
	local crag = math.sqrt(ex * ex + ez * ez) + strata(x, z) * 0.1
	h = lerp(71, h, smoothstep(0.93, 1.08, crag))
	return h - 5 * smoothstep(0.84, 1, edge(x, z))
end

local rock = { "deepslate", "tuff", "tuff", "tuff", "andesite", "stone", "stone" }
for x = -100, 100 do
	for z = -116, 84 do
		local e = edge(x, z)
		if e < 1 then
			local top = round(height(x, z))
			-- A thick rim, then rock spurs hanging towards a deep keel.
			local spur = (ridges(x, z) + 1) / 2
			local depth = 9 * (1 - e ^ 6) + 96 * (1 - e) ^ 1.35 * (0.6 + 0.6 * spur ^ 1.5) + 16 * (1 - e ^ 3) * spur ^ 2 + 2
			local bottom = round(64 - depth)
			local slope = math.max(math.abs(height(x + 1, z) - height(x - 1, z)), math.abs(height(x, z + 1) - height(x, z - 1)))
			fill(x, bottom, z, x, top, z, function(bx, y, bz)
				local below = top - y
				if below < 3 and slope < 2.2 and e < 0.985 then
					if below > 0 then return "dirt" end
					local p = patch(bx, bz)
					if p > 0.5 then return "moss_block" end
					return "grass_block"
				end
				-- Tilted bands of rock, darker towards the keel, with moss on the upper ledges.
				local t = (y + 6 * strata(bx, bz) + 6) / 66
				if below < 7 and patch(bx + y * 2, bz) > 0.3 then return "mossy_cobblestone" end
				if math.floor(y + 5 * strata(bx, bz)) % 9 == 0 then return ramp({ "deepslate", "cobbled_deepslate", "tuff", "cobblestone" }, t, bx, y, bz, 1.5) end
				return ramp(rock, t, bx, y, bz, 1.6)
			end)
		end
	end
end

return { edge = edge, height = height, pads = pads, rock = rock }
