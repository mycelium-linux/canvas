-- Minimal top chrome (2026-12-20 redesign): Desktop name + subtle
-- status only. No persistent button row — back/forward/create/sources
-- moved off the bar; switching is on demand (Ctrl+Space /
-- Ctrl+Shift+P, voice, or clicking the Desktop name). The native
-- shell still owns the one allowlisted action drawn here (launcher).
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
widget.panel({id="ground",x=-4,y=4,width=8,height=8,ink="surface",opacity=0.55,radius=0})
widget.panel({id="rule",x=-4,y=y(h-1),width=8,height=8/h,ink="muted",opacity=0.12,radius=0})
-- Desktop name, quiet click target opening the on-demand switcher.
local preferred=math.max(96,math.min(180,44+#i.workspace*10))
local clock_width=w>=360 and 112 or 0
local project_width=math.max(32,math.min(preferred,w-pad-clock_width-pad))
control("launcher",i.workspace.." ▾",pad,project_width,true,"left")
-- Subtle status: clock only.
if clock_width>0 then label("clock",string.sub(i.clock,1,5),w-80,"muted") end
