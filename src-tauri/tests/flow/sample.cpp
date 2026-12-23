#include "store.h"
namespace n { class A : public B { int m_n; public: A(int x) : m_n(x) {} int go(int x, const std::string& y); }; }
int n::A::go(int x, const std::string& y) { auto a = make(x + 1, m_n); Store z(a); Store w{a}; auto p = new Store(a); this->m_n = a; z.save(y, [&](int q) { return q + a; }); n::put(x); for (auto i : v) put(i); std::vector<int> v2 = f<int>(a); return a; }
