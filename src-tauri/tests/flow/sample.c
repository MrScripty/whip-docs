#include "store.h"
#include <stdio.h>
struct A { int n; };
int go(struct A *s, int x, const char *y) { int a = make(x + 1, s->n), b; struct Store z; b = other(&a); s->n = b; s->n += 1; save(&z, y); for (int i = 0; i < x; i++) put(i); if (x) return a; return b; }
