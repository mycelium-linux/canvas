# Hysteresis Spore

Installable web presentation Spore for the canonical Mycelium Hysteresis
surface. It packages the same per-widget Mu tile program, Mu surface program,
Jarvis briefing page/manifest/audio and a health document used by the FireTV
kiosk. Dynamic project data remains host-pushed and authorized; the Spore does
not fetch or synthesize project data.

## Package and install

```sh
python3 scripts/build-firetv-spore.py --out /tmp/hysteresis-spore \
  --briefing-dir "$HOME/artifacts/firetv-polish-20261219/briefing"
loam install /tmp/hysteresis-spore --root ~/.local/share/fungos/spores --allow-unsigned-dev
```

`loamd` scans its web roots every five seconds, serves the static surface on
its web listener, and publishes the `hysteresis.myc` application-owner lease
for each healthy node. Install on Agora, Batty and Pris for anycast placement;
the frontdoor picks a fresh lease from a node whose listener actually answers.

Routes served by the package:

| Path | Content |
| --- | --- |
| `/` | Hysteresis overview / health links |
| `/health` | JSON `{ok:true, spore:dev.fpl.hysteresis}` |
| `/mu-widget`, `/mu-widget.js` | per-widget Mu tile template and program |
| `/mu-surface`, `/mu-surface.js` | Mu surface page |
| `/briefing`, `/briefing-manifest`, `/briefing-audio/*.mp3` | cached Jarvis briefing |
