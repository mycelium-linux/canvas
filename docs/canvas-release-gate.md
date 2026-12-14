# Canvas release gate

No live Studio activation (install, swap, restart or interactive test) without
an isolated receipt and explicit founder approval.

Checklist:

- [ ] P0 regression reproduced on virtual Studio topology
- [ ] Root cause named against pre-PR46 code/data, not inferred from a mockup
- [ ] Atomic layout/document commit; shell/background retained independently
- [ ] No blank or duplicate frame in repeated-switch frame sequence
- [ ] Focus, geometry and ACL boundaries preserved
- [ ] Before/after PNGs for all three displays + sequence in VFS with CIDs
- [ ] CPU/GPU/frame/RSS/physical footprint before/after
- [ ] Exact commits, tests, signed app SHA and rollback receipt
- [ ] Hysteresis/Soil policy-owner sign-off
- [ ] Founder approval of the exact candidate
