-- Package marks and entry labels are host-owned presentation inputs. The dock
-- composes labelled slots; colours and package artwork never enter Lua.
local i, t = module.inputs, module.theme
local w, h = math.max(i.width or 1200, 1), math.max(i.height or 88, 1)
local p = widget.pixel_space(w, h)
local inset, tile, gap = 12, 68, 4
local stride = tile + gap
local max_items = 24
local count = math.max(0, math.floor(i.count or 0))
local spores = math.max(0, math.floor(i.spores or 0))
local active = math.floor(i.active or -1)
local fit = math.max(0, math.floor((w - 2 * inset - tile - 12 + gap) / stride))
local overflow = count > fit
local room = overflow and math.max(0, fit - 1) or fit
local visible = math.min(count, room)
local tiles = visible + (overflow and 1 or 0)
local total = 2 * inset + tile
if tiles > 0 then total = total + 12 + tiles * stride - gap end
local left = math.max(inset, (w - total) / 2)
local button_h = math.max(48, h - 16)

widget.panel({
  id = "ground", x = p.x(left), y = p.y(2), width = p.w(total), height = p.h(h - 4),
  ink = "surface", opacity = 1, radius = math.max(10, t.radius),
})
widget.icon_button({
  id = "launcher", label = "Apps", icon = "apps", icon_size = 32, icon_caption = true,
  action = "launcher", body = { origin = "desktop-dock" },
  x = p.x(left + inset), y = p.y(4), width = p.w(tile), height = p.h(button_h),
})

if tiles > 0 then
  widget.panel({
    id = "separator", x = p.x(left + inset + tile + 5), y = p.y(18),
    width = p.w(1), height = p.h(h - 36), ink = "muted", opacity = 0.18, radius = 0,
  })
end

for n = 0, visible - 1 do
  local key = "item" .. n
  local px = left + inset + tile + 12 + n * stride
  local focused = n == active
  widget.icon_button({
    id = key, label = "App", icon = "window", icon_size = 46, icon_caption = true,
    action = "focus", body = { origin = "desktop-dock", slot = n },
    x = p.x(px), y = p.y(4), width = p.w(tile), height = p.h(button_h),
  })
  if n >= spores then
    local indicator_w = focused and 16 or 4
    widget.panel({
      id = key .. "-state",
      x = p.x(px + (tile - indicator_w) / 2),
      y = p.y(h - 7), width = p.w(indicator_w), height = p.h(3),
      ink = focused and "primary" or "muted",
      opacity = focused and 1 or 0.55, radius = 2,
    })
  end
  if spores > 0 and n == spores - 1 and spores < visible then
    widget.panel({
      id = "window-separator",
      x = p.x(px + tile + gap / 2), y = p.y(20),
      width = p.w(1), height = p.h(h - 40), ink = "muted", opacity = 0.2, radius = 0,
    })
  end
end

if overflow then
  local px = left + inset + tile + 12 + visible * stride
  widget.icon_button({
    id = "more", label = "More apps", icon = "apps", icon_size = 34, icon_caption = true,
    action = "focus", body = { origin = "desktop-dock", overflow = true },
    x = p.x(px), y = p.y(4), width = p.w(tile), height = p.h(button_h),
  })
end
