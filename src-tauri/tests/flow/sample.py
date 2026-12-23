from .store import save as put, Store
import os.path as p, sys
class A(B):
    n: int = 1
    def go(self, x, y="d", *args, k: int = 2, **kw) -> int:
        a, b = make(x + 1, self.n)
        z = Store(a)
        self.n = b
        self.n += 1
        z.save(y, k=a, *args)
        if (w := x): return a
        for i in range(x): put(i)
        with open(x) as f: pass
        return [q for q in b]
