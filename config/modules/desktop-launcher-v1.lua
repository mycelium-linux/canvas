-- Shell launcher sheet. Native host renders each result row with its package
-- mark, title, detail and selected/focus treatment; this script composes the
-- sheet, search field and footer within the host-supplied safe viewport.
local i, t = module.inputs, module.theme
local w, h = math.max(i.width or 600, 1), math.max(i.height or 440, 1)
local p = widget.pixel_space(w, h)

widget.panel({
  id = "ground", x = -4, y = 4, width = 8, height = 8,
  ink = "surface", opacity = 1, radius = t.radius, z = -1,
})

if i["window-cycle"] then
  local count = 0
  for n = 0, 5 do if i["row" .. n .. "-title"] then count = count + 1 end end
  count = math.max(1, count)
  local gap, inset = 8, 16
  local tile = (w - 2 * inset - gap * (count - 1)) / count
  for n = 0, count - 1 do
    local key = "row" .. n
    local title = i[key .. "-title"]
    if title then
      local left = inset + n * (tile + gap)
      widget.icon_button({
        id = key, label = title, icon = "window", icon_size = 64, icon_caption = true,
        action = "select", body = { origin = "desktop-launcher" },
        x = p.x(left), y = p.y(16), width = p.w(tile), height = p.h(h - 32),
        enabled = i[key .. "-available"] == true,
      })
    end
  end
else
  local scope = i.scope or "all"
  local heading = scope == "workspaces" and "Workspaces"
    or scope == "native" and "Native apps"
    or scope == "canvas" and "Apps"
    or "Applications"
  local hint = scope == "workspaces" and "Search workspaces"
    or scope == "native" and "Search native apps"
    or scope == "canvas" and "Search apps"
    or "Search apps, windows, workspaces"
  local function clip(value, limit)
    value = tostring(value or "")
    if #value <= limit then return value end
    return value:sub(1, math.max(1, limit - 1)) .. "…"
  end

  widget.label({ id = "heading", text = heading, x = p.x(24), y = p.y(16), size = t.title, ink = "text" })
  local target = clip(i.target or "This screen", 22)
  local target_x = math.max(24, w - 24 - math.ceil(#target * t.small * 0.58))
  widget.label({ id = "target", text = target, x = p.x(target_x), y = p.y(24), size = t.small, ink = "muted" })
  widget.panel({
    id = "search-bg", x = p.x(20), y = p.y(54), width = p.w(w - 40), height = p.h(40),
    ink = "muted", opacity = 0.08, radius = t.radius,
  })
  local search_text = (i.query or "") == "" and hint or (i.query .. "▏")
  widget.label({
    id = "search", text = search_text, x = p.x(30), y = p.y(62), size = t.body,
    ink = (i.query or "") == "" and "muted" or "text",
  })

  local row_top = 108
  for n = 0, 5 do
    local key = "row" .. n
    if i[key .. "-title"] then
      widget.button({
        id = key, label = "App", appearance = "quiet", action = "select",
        icon = "window", icon_size = 34,
        body = { origin = "desktop-launcher" },
        x = p.x(16), y = p.y(row_top + n * 52), width = p.w(w - 32), height = p.h(48),
        enabled = i[key .. "-available"] == true,
      })
    end
  end
  if (i.count or 0) == 0 then
    local empty = i.live and "No matches" or "Loading apps…"
    widget.label({
      id = "empty", text = empty,
      x = p.x((w - #empty * t.body * 0.56) / 2), y = p.y(row_top + 34),
      size = t.body, ink = "muted",
    })
  end

  widget.panel({
    id = "footer-rule", x = p.x(16), y = p.y(h - 46), width = p.w(w - 32), height = p.h(1),
    ink = "muted", opacity = 0.14, radius = 0,
  })
  local switchable = scope ~= "workspaces"
  local other_w = 150
  local reserve = switchable and other_w + 22 or 0
  local health_limit = math.max(8, math.floor((w - 40 - reserve) / (t.small * 0.58)))
  local health = clip(i.health or "Connecting…", health_limit)
  widget.label({
    id = "health", text = health, x = p.x(20), y = p.y(h - 32), size = t.small,
    ink = i.live and "muted" or "warning",
  })
  if switchable then
    local other = scope == "native" and "canvas-apps" or "native-apps"
    widget.button({
      id = other, label = scope == "native" and "Apps" or "Native apps", appearance = "quiet",
      action = "select", body = { origin = "desktop-launcher" },
      x = p.x(w - 20 - other_w), y = p.y(h - 40), width = p.w(other_w), height = p.h(28),
      enabled = i.live == true,
    })
  end
end
