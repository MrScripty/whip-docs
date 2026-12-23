const std = @import("std"); const store = @import("store.zig");
pub const A = struct { n: u32, pub fn go(self: *A, x: u32) !u32 { const a = make(x + 1, self.n); var b: u32 = try other(a); self.n = b; b += 1; store.save(x, &a); for (0..x) |i| { put(i); } if (x > 1) return a; const s = S{ .f = x }; return b; } };
