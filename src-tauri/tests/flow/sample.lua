local store = require("a.store")
function M.go(x, y)
  local a, b = make(x + 1, y)
  self.n = b
  g = a
  store.save(a, function(q) return q + b end)
  obj:meth(x)
  for i, v in ipairs(x) do put(i) end
  return a, b
end
local function f(z) return z end
