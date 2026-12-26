-- Skyhaven: a floating island spawn. Players arrive on the plaza at 0, 65, 0 facing north to the cathedral.
ground = include("terrain.luau")
kit = include("kit.luau")
include("cathedral.luau")(0, 71, -46)
include("plaza.luau")
include("village.luau")
include("islets.luau")
include("nature.luau")
