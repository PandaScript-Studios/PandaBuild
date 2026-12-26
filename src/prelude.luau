function lerp(a, b, t) return a + (b - a) * t end
function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end
function smoothstep(a, b, v)
	local t = clamp((v - a) / (b - a), 0, 1)
	return t * t * (3 - 2 * t)
end
function round(v) return math.floor(v + 0.5) end

-- Smooth minimum: blends two distance fields into one organic shape.
function smin(a, b, k)
	local h = clamp(0.5 + 0.5 * (b - a) / k, 0, 1)
	return lerp(b, a, h) - k * h * (1 - h)
end

-- Picks from an ordered ramp, t = 0..1, dithering between neighbours.
function ramp(blocks, t, x, y, z, spread)
	local i = clamp(t, 0, 1) * (#blocks - 1) + (hash(x, y, z) - 0.5) * (spread or 1)
	return blocks[clamp(round(i), 0, #blocks - 1) + 1]
end

-- Walks a smooth spline through the points: fn(x, y, z, t, dx, dy, dz), direction normalised.
function walk(points, fn, step)
	local n = #points
	local function at(i, t)
		local a, b = points[math.max(i - 1, 1)], points[i]
		local c, d = points[math.min(i + 1, n)], points[math.min(i + 2, n)]
		local out = {}
		for k = 1, 3 do
			out[k] = 0.5 * (2 * b[k] + (c[k] - a[k]) * t + (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * t * t
				+ (3 * b[k] - a[k] - 3 * c[k] + d[k]) * t * t * t)
		end
		return out
	end
	for i = 1, n - 1 do
		local p, q = points[i], points[i + 1]
		local length = math.sqrt((q[1] - p[1]) ^ 2 + (q[2] - p[2]) ^ 2 + (q[3] - p[3]) ^ 2)
		local steps = math.max(1, math.ceil(length / (step or 0.5)))
		for s = 0, i == n - 1 and steps or steps - 1 do
			local t = s / steps
			local here = at(i, t)
			local before, after = at(i, math.max(t - 0.01, 0)), at(i, math.min(t + 0.01, 1))
			local dx, dy, dz = after[1] - before[1], after[2] - before[2], after[3] - before[3]
			local l = math.max(math.sqrt(dx * dx + dy * dy + dz * dz), 1e-6)
			fn(here[1], here[2], here[3], (i - 1 + t) / (n - 1), dx / l, dy / l, dz / l)
		end
	end
end

-- A tube along a spline. The radius is a number, {start, finish} or fn(t).
function curve(points, radius, block)
	walk(points, function(x, y, z, t)
		local r = radius
		if type(r) == "table" then r = lerp(r[1], r[2], t) elseif type(r) == "function" then r = r(t) end
		if r <= 0.5 then set(x, y, z, block) else sphere(x, y, z, r, block) end
	end)
end
