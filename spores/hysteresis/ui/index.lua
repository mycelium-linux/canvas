-- Static presentation Spore marker: the web surface is the shipped view.
-- Loam serves web/index.html directly; this Lua entrypoint only satisfies
-- package validation for hosts that require a declared entrypoint.
return { name = "hysteresis", surfaces = { "web" } }
