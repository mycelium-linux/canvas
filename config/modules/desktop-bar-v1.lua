-- Floating pill chrome (2026-12-20, Dynamic Island direction):
-- collapsed glass pill, top-centre of the primary display, Desktop
-- name + subtle status (clock) only. No bar, no persistent button
-- row. Expands on demand (hover / Ctrl+Space / Ctrl+Shift+P / click
-- / voice) into the switcher + rich intent widgets; that expanded
-- surface is the launcher/project-picker overlay, this module draws
-- only the collapsed pill. Glass here is translucency over the
-- background; backdrop blur is host-side where supported.
-- Inputs back/forward/create/sources/page remain in the manifest for
-- host compatibility but are deliberately not drawn.
local i,t = module.inputs,module.theme
local w,h = math.max(i.width,1),math.max(i.height,1)
local pad,size=i.padding,i.labelsize
local function x(px) return -4+8*px/w end
local function y(px) return 4-8*px/h end
local function label(id,value,px,ink)
  widget.label({id=id,text=value,x=x(px),y=y((h-size)/2),size=size,ink=ink or "muted"})
end
local function control(id,value,px,width,enabled,align)
  widget.button({id=id,label=value,appearance="quiet",action=id,align=align or "center",body={origin="desktop-shell"},x=x(px),y=4,width=8*width/w,height=8,enabled=enabled})
end
local clock_width=w>=360 and 64 or 0
local pill_w=math.max(180,math.min(90+#i.workspace*10+clock_width,w-24))
local pill_h=math.max(h-8,24)
local pill_x=(w-pill_w)/2
widget.panel({id="pill",x=x(pill_x),y=y(4),width=8*pill_w/w,height=8*pill_h/h,ink="surface",opacity=0.58,radius=pill_h/2})
widget.panel({id="pill-rule",x=x(pill_x),y=y(4),width=8*pill_w/w,height=8/h,ink="muted",opacity=0.18,radius=pill_h/2})
-- Desktop name: quiet click target that expands the pill.
control("launcher",i.workspace.." ▾",pill_x+pad,pill_w-clock_width-pad*2,true,"left")
if clock_width>0 then label("clock",string.sub(i.clock,1,5),pill_x+pill_w-56,"muted") end
