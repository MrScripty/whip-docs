using System; using Put = A.B.Save; namespace X.Y;
class A : B, IC { int n = 1; public int P { get; set; } public A(int x) : base(x) { }
 public int Go(int x, string y = "d", params int[] r) { var a = Make(x + 1, n); int b = this.Other(a), c = 2; this.n = b; n += 1; store.Save(y, k: a, q => q + b); var z = new Store(a); foreach (var i in r) Put(i); if (x > 1) return a; return b; } int E(int q) => Help(q); }
