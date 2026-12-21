#!/usr/bin/env python3
"""PIL proof renders v2 at TV tile scale 1760x904. Proof, NOT TV screenshot."""
import json
from PIL import Image, ImageDraw, ImageFont
def font(sz,bold=False):
    p="/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
    try: return ImageFont.truetype(p,sz)
    except Exception: return ImageFont.load_default()
def hexc(h): return tuple(int(h[i:i+2],16) for i in (1,3,5))
STATE={"good":(104,226,199),"warning":(245,197,66),"critical":(255,107,107)}
def render(spec_path,out):
    spec=json.load(open(spec_path)); W,H=1760,904
    img=Image.new("RGB",(W,H),(7,13,20)); d=ImageDraw.Draw(img)
    d.text((36,24),spec["title"],font=font(40,True),fill=(242,246,250))
    d.text((W-36,36),spec["data"]["detail"],font=font(20),fill=(159,180,198),anchor="ra")
    nodes=spec["nodes"]; by={n["id"]:n for n in nodes}; kids={}
    for n in nodes: kids.setdefault(n["parent"] or "__root",[]).append(n)
    colors=spec.get("host_colors",{})
    def width(n):
        cs=kids.get(n["id"],[])
        return max(300, sum(width(c) for c in cs)+16*max(0,len(cs)-1)) if cs else 300
    def card(n,cx,y):
        w=292; x=cx-w//2
        accent=hexc(colors[n["host"]]) if n.get("host") in colors else (120,150,175)
        outline=(104,226,199) if n["kind"]=="root" else (245,197,66) if n["kind"]=="director" else (124,199,255) if n["kind"]=="desktop" else (120,150,175)
        d.rounded_rectangle([x,y,x+w,y+96],16,fill=(16,26,38),outline=outline,width=2)
        d.rectangle([x+8,y,x+w-8,y+6],fill=accent)
        mono="".join(c for c in n["label"] if c.isalnum())[:2].upper()
        d.rounded_rectangle([x+14,y+24,x+66,y+76],12,fill=(24,48,44))
        d.text((x+40,y+50),mono,font=font(22,True),fill=(104,226,199),anchor="mm")
        d.text((x+78,y+14),n["label"][:18],font=font(25,True),fill=(242,246,250))
        if n.get("description"): d.text((x+78,y+46),n["description"][:26],font=font(17),fill=(201,214,226))
        d.text((x+78,y+70),f"{n['project']} · {n['host']}"[:26],font=font(17),fill=(159,180,198))
        d.ellipse([x+w-30,y+16,x+w-14,y+32],fill=STATE.get(n["state"],(159,180,198)))
    def branch(n,cx,y):
        card(n,cx,y); cs=kids.get(n["id"],[])
        if not cs: return
        if len(cs)>5:
            for i in range(0,len(cs),5):
                chunk=cs[i:i+5]
                fake=dict(n); 
                total=sum(width(c) for c in chunk)+16*(len(chunk)-1); x=cx-total//2; cy=y+150+i//5*260
                centers=[]
                for c in chunk:
                    w=width(c); centers.append(x+w//2); x+=w+16
                d.line([cx,y+96,cx,cy-28],fill=(255,255,255),width=2)
                if len(centers)>1: d.line([centers[0],cy-28,centers[-1],cy-28],fill=(255,255,255),width=2)
                for c,ccx in zip(chunk,centers):
                    d.line([ccx,cy-28,ccx,cy],fill=(255,255,255),width=2); branch(c,ccx,cy)
            return
        total=sum(width(c) for c in cs)+16*(len(cs)-1); x=cx-total//2; cy=y+150
        d.line([cx,y+96,cx,cy-28],fill=(255,255,255),width=2)
        centers=[]
        for c in cs:
            w=width(c); centers.append(x+w//2); x+=w+16
        if len(centers)>1: d.line([centers[0],cy-28,centers[-1],cy-28],fill=(255,255,255),width=2)
        for c,ccx in zip(cs,centers):
            d.line([ccx,cy-28,ccx,cy],fill=(255,255,255),width=2); branch(c,ccx,cy)
    root=kids["__root"][0]; branch(root,W//2,110)
    used={n["host"]:colors[n["host"]] for n in nodes if n.get("host") in colors}
    x=36
    for h,c in used.items():
        d.rounded_rectangle([x,H-48,x+22,H-26],5,fill=hexc(c))
        d.text((x+30,H-48),h,font=font(20),fill=(159,180,198)); x+=30+len(h)*13+36
    d.text((W-36,H-48),"PROOF RENDER — live data, not TV",font=font(18,True),fill=(245,197,66),anchor="ra")
    img.save(out); print(out,img.size)
render("spec-orgchart-v2.json","proof-orgchart-v2.png")
render("spec-orgchart-v2-all-desktops.json","proof-orgchart-v2-all-desktops.png")
