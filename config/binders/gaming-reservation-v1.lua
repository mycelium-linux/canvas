-- gaming-reservation-v1: bounded Canvas presentation of the canonical Mycelium
-- Pulse/lease reservation projection. The Rust producer owns parsing and
-- expiry evaluation; this binder only renders the supplied entries and never
-- creates, changes, drains, or releases a reservation.
local p = event.payload
if type(p) ~= "table" then
  error("gaming-reservation-v1 requires a payload table")
end
if p.schema ~= nil and p.schema ~= "mycelium.reservation/1" then
  error("gaming-reservation-v1: unsupported reservation schema")
end
local entries = {}
local raw = p.entries
if type(raw) == "table" then
  for i = 1, #raw do
    local entry = raw[i]
    if type(entry) == "table" then
      entries[#entries + 1] = {
        timestamp = tostring(entry.timestamp or "—"),
        message = tostring(entry.message or "?"),
        level = tostring(entry.level or "neutral"),
      }
    end
  end
end
if #entries == 0 then
  entries[1] = { timestamp = "—", message = "No reservation data yet", level = "neutral" }
end
local state = tostring(p.state or "ready")
if state ~= "ready" and state ~= "warning" and state ~= "critical"
   and state ~= "no_data" and state ~= "stale" and state ~= "error" then
  state = "ready"
end
return {
  kind = "snapshot",
  widget = {
    kind = "event_log",
    title = tostring(p.title or "Gaming reservation"),
    entries = entries,
  },
  data = {
    state = state,
    source = tostring(p.source or "mycelium:reservation"),
    detail = tostring(p.detail or ""),
    provenance = "live",
  },
}
