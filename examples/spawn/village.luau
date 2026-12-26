-- Timber framed houses. Each is built facing +z and turned towards its road.
local plaster = { "smooth_sandstone", 5, "mushroom_stem", 3, "sandstone", 1 }
local stone = { "stone_bricks", 4, "cobblestone", 2, "andesite", 2, "mossy_stone_bricks", 1 }
local roofs = { { "dark_oak_planks" }, { "spruce_planks" } }
local function steep(i) return i <= 0 and i or round(i * 1.35) end

local function house(o)
	local w, d, h = o.w, o.d, 5 -- half width, half depth, ground floor height
	return part(function()
		fill(-w, -6, -d, w, 0, d, stone)
		fill(-w, 1, -d, w, h, d, stone)
		fill(-w + 1, 1, -d + 1, w - 1, h, d - 1, "air")
		fill(-w + 1, 0, -d + 1, w - 1, 0, d - 1, "spruce_planks")
		-- The upper floor juts out over the street on carved brackets.
		local ew, ed, y = w + 1, d + 1, h + 1
		fill(-ew, y, -ed, ew, y, ed, "dark_oak_planks")
		for x = -ew, ew do
			for s = -1, 1, 2 do
				set(x, y, s * ed, "stripped_dark_oak_log[axis=x]")
				if x % 3 == 0 then set(x, h, s * ed, "dark_oak_stairs[half=top,facing=" .. (s > 0 and "north" or "south") .. "]") end
			end
		end
		for z = -ed, ed do
			for s = -1, 1, 2 do
				set(s * ew, y, z, "stripped_dark_oak_log[axis=z]")
				if z % 3 == 0 then set(s * ew, h, z, "dark_oak_stairs[half=top,facing=" .. (s > 0 and "west" or "east") .. "]") end
			end
		end
		local up = y + 5
		fill(-ew, y + 1, -ed, ew, up, ed, function(x, _, z)
			if math.abs(x) < ew and math.abs(z) < ed then return "air" end
			return plaster
		end)
		for _, x in { -ew, -2, 2, ew } do
			for s = -1, 1, 2 do fill(x, y + 1, s * ed, x, up, s * ed, "dark_oak_log") end
		end
		for _, z in { -ed, -2, 2, ed } do
			for s = -1, 1, 2 do fill(s * ew, y + 1, z, s * ew, up, z, "dark_oak_log") end
		end
		-- Gables filled under the roof, with a king post.
		for x = -ew, ew do
			local top = up + steep(ew + 1 - math.abs(x)) - 1
			for s = -1, 1, 2 do
				if top > up then fill(x, up + 1, s * ed, x, top, s * ed, plaster) end
				set(x, up + 1, s * ed, "stripped_dark_oak_log[axis=x]")
			end
		end
		for s = -1, 1, 2 do fill(0, up + 1, s * ed, 0, up + steep(ew + 1) - 1, s * ed, "dark_oak_log") end
		local ridge = kit.gable(0, up + 1, -ed - 1, ed + 1, ew + 1, steep, roofs[o.roof], o.roof == 1 and "spruce_planks" or "dark_oak_planks")
		for z = -ed - 1, ed + 1 do set(0, ridge + 1, z, "dark_oak_slab") end

		-- Windows with shutters and flower boxes.
		local flowers = { "red_tulip", "oxeye_daisy", "cornflower", "pink_tulip", "azure_bluet" }
		for s = -1, 1, 2 do
			local out = s > 0 and "south" or "north"
			fill(0, y + 2, s * ed, 0, y + 3, s * ed, "air")
			fill(-1, y + 2, s * ed, 1, y + 3, s * ed, "glass_pane")
			for _, x in { -1, 0, 1 } do
				set(x, y + 1, s * (ed + 1), "spruce_trapdoor[half=top,facing=" .. out .. "]")
				set(x, y + 1, s * ed, "grass_block")
			end
			set(0, up + 3, s * ed, "glass_pane")
			for e = -1, 1, 2 do
				fill(s * w, 2, e * 3, s * w, 3, e * 3, "glass_pane")
				local side = s > 0 and "east" or "west"
				fill(s * (w + 1), 2, e * 3 - 1, s * (w + 1), 3, e * 3 - 1, "spruce_trapdoor[open=true,facing=" .. side .. "]")
				fill(s * (w + 1), 2, e * 3 + 1, s * (w + 1), 3, e * 3 + 1, "spruce_trapdoor[open=true,facing=" .. side .. "]")
				set(s * ew, y + 3, 0, "glass_pane")
				set(s * ew, y + 2, 0, "glass_pane")
			end
		end
		for x = -1, 1 do
			set(x, y + 1, ed + 1, "grass_block")
			set(x, y + 1, ed + 2, "spruce_trapdoor[open=true,facing=south]")
			set(x, y + 2, ed + 1, flowers[round(hash(x, o.w, o.d) * 4) + 1])
		end
		-- Door in a stone arch, lit on both sides.
		fill(-1, 1, d, 1, 4, d, "stripped_dark_oak_log")
		fill(0, 1, d, 0, 2, d, "air")
		set(0, 1, d, "spruce_door[facing=north]")
		set(0, 3, d, "chiseled_stone_bricks")
		set(0, 0, d + 1, "stone_brick_stairs[facing=north]")
		for s = -1, 1, 2 do
			set(s * 2, 4, d + 1, "lantern[hanging=true]")
			set(s * 2, 5, d + 1, "dark_oak_stairs[half=top,facing=north]")
			set(s * (w - 1), 1, d + 1, "barrel[facing=up]")
		end
		set(-w + 1, 2, d + 1, "potted_fern")
		-- Chimney up the back corner.
		local cx, cz = o.chimney * (w + 1), -d + 2
		fill(cx, -4, cz, cx + o.chimney, ridge + 1, cz + 1, stone)
		fill(cx, ridge + 2, cz, cx + o.chimney, ridge + 2, cz + 1, "stone_brick_wall")
		set(cx, ridge + 2, cz, "campfire[facing=north]")
		fill(-w + 1, y - 1, -d + 1, w - 1, y - 1, d - 1, function(x, _, z) return x == 0 and math.abs(z) == 2 and "lantern[hanging=true]" or nil end)
		set(0, y + 5, 0, "dark_oak_planks")
		set(0, y + 4, 0, "lantern[hanging=true]")
	end)
end

local shapes = {
	{ w = 5, d = 6, roof = 1, chimney = 1 }, { w = 4, d = 6, roof = 2, chimney = -1 }, { w = 5, d = 5, roof = 2, chimney = 1 },
	{ w = 4, d = 7, roof = 1, chimney = -1 }, { w = 5, d = 7, roof = 2, chimney = -1 }, { w = 5, d = 5, roof = 1, chimney = 1 },
}
for i, p in ground.pads do
	house(shapes[i]):paste(p.x, p.y, p.z, { turn = p.turn, mirror = i % 2 == 0 })
end

-- Market stalls beside the south road.
local function stall(cloth, goods)
	return part(function()
		for x = -2, 2, 4 do
			for z = -1, 1, 2 do fill(x, 1, z, x, 3, z, "spruce_fence") end
		end
		for x = -3, 3 do
			local c = x % 2 == 0 and cloth or "white"
			set(x, 4, 2, c .. "_carpet")
			set(x, 3, 2, "air")
			fill(x, 4, -1, x, 4, 1, c .. "_wool")
			set(x, 5, 0, c .. "_carpet")
			set(x, 4, 2, "spruce_trapdoor[half=bottom,facing=south]")
		end
		for x = -2, 2 do
			set(x, 1, 1, x % 2 == 0 and "barrel[facing=up]" or "spruce_slab[type=top]")
			if goods[x + 3] then set(x, 2, 1, goods[x + 3]) end
		end
		set(0, 3, 0, "lantern[hanging=true]")
		set(-1, 1, -1, "hay_block")
		set(1, 1, -1, "composter")
	end)
end
stall("cyan", { "potted_red_tulip", "melon", "pumpkin", false, "potted_cornflower" }):paste(-9, round(ground.height(-9, 26)), 26, { turn = 3 })
stall("red", { "cake", false, "decorated_pot", "potted_poppy", false }):paste(9, round(ground.height(9, 27)), 27, { turn = 1 })
stall("yellow", { "pumpkin", "potted_fern", false, "melon", "potted_dandelion" }):paste(10, round(ground.height(10, 37)), 38, { turn = 1 })
