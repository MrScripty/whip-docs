package a.b
import a.store.Store
import a.c.save as put
class A(val x: Int, y: String) : B(x), C { var n = 1
 fun go(p: Int, q: String = "d"): Int { val a = make(p + 1, n); val (c, d) = pair(a); this.n = a; n += 1; store.save(p, k = a) { it + a }; if (p > 1) return a; for (i in 0..p) put(i); return when (p) { 1 -> a; else -> c } }
}
fun top(x: Int) = helper(x)
