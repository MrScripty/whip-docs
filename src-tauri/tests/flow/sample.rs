use crate::store::{Store, save as put};
struct A { n: u32 }
impl A { fn go(&mut self, x: u32, y: &str) -> u32 { let (a, b) = make(x + 1, self.n); let z: Store = Store::new(a); self.n = b; self.n += 1; z.save(y, &a, |q| q + b); if x > 1 { return a; } let s = S { f: x, a }; for i in 0..x { put(i); } match x { Some(v) => v, _ => b } } }
