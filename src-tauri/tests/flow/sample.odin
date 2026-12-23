package a
import store "../store"
A :: struct { n: int }
go :: proc(s: ^A, x: int, y := "d") -> (r: int, ok: bool) { a, b := make_it(x + 1, s.n); c: int = other(a); s.n = b; s.n += 1; store.save(y, a); 
 for v, i in items {
 put(v)
 }
 if x > 1 {
 return a, true
 }
 r = b
 return b, false
 }
