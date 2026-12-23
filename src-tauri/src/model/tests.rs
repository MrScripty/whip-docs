use super::*;
use crate::syntax::{route, Dialect};

fn build(files: &[(&str, &str)]) -> Model {
    with_manifests(files, Manifests::default())
}

fn with_manifests(files: &[(&str, &str)], manifests: Manifests) -> Model {
    let mut records: Vec<_> = files
        .iter()
        .map(|(path, source)| {
            let dialect = route(path, None).unwrap_or(Dialect::Cpp);
            Arc::new(FileRecord::read(path, source, dialect))
        })
        .collect();
    records.sort_by(|a, b| a.path.cmp(&b.path));
    Model::build(records, manifests)
}

/// Edges as `from kind to`, with `?` when inferred.
fn edges(model: &Model) -> Vec<String> {
    let mut lines: Vec<_> = model
        .edges
        .iter()
        .map(|((from, to, kind), weight)| {
            let doubt = if weight.exact { "" } else { "?" };
            format!("{} {kind:?}{doubt} {}", model.key(*from), model.key(*to))
        })
        .collect();
    lines.sort();
    lines
}

#[track_caller]
fn has(model: &Model, wanted: &[&str]) {
    let found = edges(model);
    for edge in wanted {
        assert!(
            found.iter().any(|e| e == edge),
            "missing {edge}\n{found:#?}"
        );
    }
}

#[track_caller]
fn lacks(model: &Model, unwanted: &str) {
    let found = edges(model);
    assert!(!found.iter().any(|e| e.contains(unwanted)), "{found:#?}");
}

/// `name@part` for every step, following from the named variable.
fn traced(model: &Model, part: &str, name: &str, way: Way) -> (Vec<String>, Vec<String>) {
    let end = model.end(part).expect("part");
    let inside = model.inside(end);
    let start = inside
        .steps
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("{name} not in {:#?}", inside.steps));
    let trace = model.trace(start.place, way).unwrap();
    let label = |s: &Step| format!("{}@{}", s.name, model.key(s.within));
    let steps = trace.steps.iter().map(label).collect();
    let links = trace
        .links
        .iter()
        .map(|(a, b)| {
            let (a, b) = (&trace.steps[*a as usize], &trace.steps[*b as usize]);
            format!("{} -> {}", a.name, b.name)
        })
        .collect();
    (steps, links)
}

#[test]
fn links_rust_across_modules_impls_and_crates() {
    let manifests = Manifests {
        cargo: vec![("app".into(), "app".into()), ("kit".into(), "kit".into())],
        ..Manifests::default()
    };
    let model = with_manifests(
        &[
            ("app/src/main.rs", "mod store;\nuse crate::store::{Store, open as start};\nuse kit::shape::Shape;\nfn main() { let s = start(\"x\"); s.save(1); Shape::default().area(); let v: Vec<u8> = Vec::new(); v.push(1); }\n"),
            ("app/src/store/mod.rs", "pub mod disk;\npub struct Store { pub path: String, disk: disk::Disk }\nimpl Store { pub fn save(&self, n: u32) { self.disk.write(n); helper(&self.path) } fn push(&self) {} }\npub fn open(path: &str) -> Store { Store { path: path.into(), disk: disk::Disk::new() } }\nfn helper(p: &str) {}\n#[cfg(test)]\nmod tests { use super::*; fn t() { open(\"\"); } }\n"),
            ("app/src/store/disk.rs", "use super::Store;\npub struct Disk; impl Disk { pub fn new() -> Self { Disk } pub fn write(&self, n: u32) {} }\npub trait Sink {} impl Sink for Disk {}\nimpl Store { fn far(&self) { helper2(self); self.save(1); } }\nfn helper2(s: &Store) {}\n"),
            ("kit/src/lib.rs", "pub mod shape;"),
            ("kit/src/shape.rs", "pub struct Shape; impl Shape { pub fn default() -> Shape { Shape } pub fn area(&self) -> f32 { 1.0 } }"),
        ],
        manifests,
    );
    has(
        &model,
        &[
            "app/src/main.rs#main Call app/src/store/mod.rs#open",
            "app/src/main.rs#main Call app/src/store/mod.rs#Store.save",
            "app/src/main.rs#main Call kit/src/shape.rs#Shape.area",
            "app/src/store/mod.rs#Store.save Call app/src/store/disk.rs#Disk.write",
            "app/src/store/mod.rs#Store.save Call app/src/store/mod.rs#helper",
            "app/src/store/mod.rs#Store.save Read app/src/store/mod.rs#Store.path",
            "app/src/store/mod.rs#open Call app/src/store/mod.rs#Store",
            "app/src/store/mod.rs#tests.t Call app/src/store/mod.rs#open",
            "app/src/store/disk.rs#Store.far Call app/src/store/mod.rs#Store.save",
            "app/src/store/disk.rs#Disk Inherit app/src/store/disk.rs#Sink",
            "app/src/main.rs Import app/src/store/mod.rs",
            "app/src/main.rs Import kit/src/shape.rs",
        ],
    );
    // A `Vec` is not the project's `Store`, even though both have `push`.
    lacks(&model, "Store.push");
    assert_eq!(model.reach.unknown, 0, "{:?}", model.reach);
}

#[test]
fn links_rust_without_a_manifest() {
    // As when only the source folder was opened, or a folder with crates in other places.
    let model = build(&[
        ("lib.rs", "mod store;\npub fn top() { store::open(); }\n"),
        ("store.rs", "pub fn open() { crate::top(); }\n"),
        (
            "tools/a/main.rs",
            "mod util;\nfn main() { crate::util::run(); }\n",
        ),
        ("tools/a/util.rs", "pub fn run() {}\n"),
        (
            "tools/b/lib.rs",
            "mod util;\nuse crate::util::run;\npub fn go() { run(); }\n",
        ),
        ("tools/b/util.rs", "pub fn run() {}\n"),
    ]);
    has(
        &model,
        &[
            "lib.rs#top Call store.rs#open",
            "store.rs#open Call lib.rs#top",
            "tools/a/main.rs#main Call tools/a/util.rs#run",
            "tools/b/lib.rs#go Call tools/b/util.rs#run",
        ],
    );
    lacks(&model, "tools/b/lib.rs#go Call tools/a");
}

#[test]
fn links_scripts_components_and_barrels() {
    let model = build(&[
        ("src/App.svelte", "<script lang=\"ts\">\nimport Panel from './Panel.svelte';\nimport { save } from '$lib/index.js';\nlet name = $state('');\nfunction go() { save(name); }\n</script>\n<Panel title={name} onsave={go} />\n"),
        ("src/Panel.svelte", "<script lang=\"ts\">\nlet { title, onsave } = $props();\n</script>\n<b>{title}</b>\n"),
        ("src/lib/index.ts", "export { save } from './store';\nexport * from './types';\n"),
        ("src/lib/store.ts", "import type { Row } from './types';\nclass Store { rows: Row[] = []; add(row: Row) { this.rows.push(row); return this.rows; } }\nconst store = new Store();\nexport function save(value: string) { const row = { value }; store.add(row); }\n"),
        ("src/lib/types.ts", "export interface Row { value: string }\n"),
    ]);
    has(
        &model,
        &[
            "src/App.svelte Call src/Panel.svelte",
            "src/App.svelte#go Call src/lib/store.ts#save",
            "src/App.svelte#go Read src/App.svelte#name",
            "src/lib/store.ts#save Call src/lib/store.ts#Store.add",
            "src/lib/store.ts#Store.add Read src/lib/store.ts#Store.rows",
            "src/lib/store.ts#Store.rows Type src/lib/types.ts#Row",
            "src/lib/index.ts Import src/lib/types.ts",
        ],
    );
    let (steps, links) = traced(&model, "src/Panel.svelte", "title", Way::Origin);
    assert!(steps.contains(&"name@src/App.svelte".into()), "{steps:?}");
    assert_eq!(links, ["name -> title", "$state -> name"]);
}

#[test]
fn links_python_fields_that_only_exist_by_assignment() {
    let model = build(&[
        ("app/__init__.py", "from .store import Store\n"),
        ("app/store.py", "class Base:\n    def close(self): pass\nclass Store(Base):\n    def __init__(self, path):\n        self.path = path\n    def save(self, row):\n        return self.path\n"),
        ("app/main.py", "from app import Store\nfrom . import store as st\nclass App:\n    def __init__(self, where):\n        self.store = Store(where)\n    def run(self):\n        self.store.save(1)\n        self.store.close()\n        st.Store('x')\n"),
    ]);
    has(
        &model,
        &[
            "app/main.py#App.run Call app/store.py#Store.save",
            "app/main.py#App.run Call app/store.py#Base.close",
            "app/main.py#App.run Call app/store.py#Store",
            "app/store.py#Store.save Read app/store.py#Store.path",
            "app/store.py#Store.__init__ Write app/store.py#Store.path",
        ],
    );
    let (steps, _) = traced(&model, "app/store.py#Store.save", "path", Way::Origin);
    for wanted in [
        "path@app/store.py#Store.__init__",
        "where@app/main.py#App.__init__",
    ] {
        assert!(steps.iter().any(|s| s == wanted), "{wanted}: {steps:?}");
    }
}

#[test]
fn links_every_other_language() {
    let model = build(&[
        ("lua/main.lua", "local store = require(\"lib.store\")\nlocal function go(x) store.save(x) end\n"),
        ("lua/lib/store.lua", "local M = {}\nfunction M.save(v) return M.check(v) end\nfunction M.check(v) return v end\nreturn M\n"),
        ("kt/A.kt", "package a\nimport b.Store\nclass App(val store: Store) { fun go(n: Int) { store.save(n); peer(n) } }\n"),
        ("kt/Peer.kt", "package a\nfun peer(n: Int) = n\n"),
        ("kt/Store.kt", "package b\nclass Store { fun save(n: Int) {} }\n"),
        ("zig/main.zig", "const store = @import(\"store.zig\");\npub fn main() void { var s = store.Store.init(1); s.save(2); }\n"),
        ("zig/store.zig", "pub const Store = struct { n: u32, pub fn init(n: u32) Store { return Store{ .n = n }; } pub fn save(self: *Store, v: u32) void { self.n = v; } };\n"),
        ("cs/App.cs", "using Shop.Data;\nnamespace Shop { class App { private Store store = new Store(); void Go(int n) { store.Save(n); } } }\n"),
        ("cs/Store.cs", "namespace Shop.Data;\npublic class Store { public void Save(int n) { } }\n"),
        ("c/main.c", "#include \"store.h\"\nint main(void) { return save(1); }\n"),
        ("c/store.h", "int save(int n);\n"),
        ("c/store.c", "#include \"store.h\"\nint save(int n) { return n; }\n"),
        ("cc/main.cpp", "#include \"box.hpp\"\nint run() { shop::Box b(2); return b.open(3); }\n"),
        ("cc/box.hpp", "namespace shop { class Box { int n; public: Box(int n); int open(int k); }; }\n"),
        ("cc/box.cpp", "#include \"box.hpp\"\nint shop::Box::open(int k) { return n + k; }\n"),
        ("od/main.odin", "package main\nimport \"store\"\nmain :: proc() {\n\tstore.save(1)\n\tpeer(2)\n}\n"),
        ("od/peer.odin", "package main\npeer :: proc(n: int) {\n}\n"),
        ("od/store/store.odin", "package store\nsave :: proc(n: int) {\n}\n"),
    ]);
    has(
        &model,
        &[
            "lua/main.lua#go Call lua/lib/store.lua#M.save",
            "lua/lib/store.lua#M.save Call lua/lib/store.lua#M.check",
            "kt/A.kt#App.go Call kt/Store.kt#Store.save",
            "kt/A.kt#App.go Call kt/Peer.kt#peer",
            "zig/main.zig#main Call zig/store.zig#Store.init",
            "zig/main.zig#main Call zig/store.zig#Store.save",
            "zig/store.zig#Store.save Write zig/store.zig#Store.n",
            "cs/App.cs#Shop.App.Go Call cs/Store.cs#Store.Save",
            "c/main.c#main Call c/store.c#save",
            "cc/main.cpp#run Call cc/box.cpp#Box.open",
            "cc/box.cpp#Box.open Read cc/box.hpp#shop.Box.n",
            "od/main.odin#main Call od/store/store.odin#save",
            "od/main.odin#main Call od/peer.odin#peer",
        ],
    );
    // Zig passes the receiver itself, so `2` is `v`, not `self`.
    let (steps, _) = traced(&model, "zig/store.zig#Store.save", "v", Way::Origin);
    assert!(steps.contains(&"2@zig/main.zig#main".into()), "{steps:?}");
}

#[test]
fn follows_an_argument_back_through_calls_and_forward_to_its_uses() {
    let model = build(&[
        ("a.ts", "import { price } from './b';\nexport function checkout(cart: Cart, rate: number) { const total = price(cart, rate * 2); show(total); }\nexport function other(cart: Cart) { price(cart, 9); }\nfunction show(text: number) { console.log(text); }\n"),
        ("b.ts", "let last = 0;\nexport function price(cart: Cart, tax: number) { const base = sum(cart); last = tax; return base + tax; }\nfunction sum(cart: Cart) { return cart.items; }\n"),
    ]);
    let (steps, links) = traced(&model, "b.ts#price", "tax", Way::Origin);
    assert_eq!(
        steps,
        [
            "tax@b.ts#price",
            "rate * 2@a.ts#checkout",
            "9@a.ts#other",
            "rate@a.ts#checkout"
        ]
    );
    assert_eq!(links, ["rate * 2 -> tax", "9 -> tax", "rate -> rate * 2"]);

    // Back through a result: only the call it came from supplies the arguments.
    let (steps, _) = traced(&model, "a.ts#show", "text", Way::Origin);
    assert!(
        steps.contains(&"rate * 2@a.ts#checkout".into()),
        "{steps:?}"
    );
    assert!(!steps.iter().any(|s| s.starts_with("9@")), "{steps:?}");

    let (steps, _) = traced(&model, "a.ts#checkout", "rate", Way::Use);
    for wanted in [
        "tax@b.ts#price",
        "last@b.ts",
        "price@b.ts#price",
        "total@a.ts#checkout",
        "text@a.ts#show",
        "console.log@a.ts#show",
    ] {
        assert!(steps.iter().any(|s| s == wanted), "{wanted}: {steps:?}");
    }
}

#[test]
fn keys_survive_edits_elsewhere_and_digests_point_at_the_change() {
    let before =
        "fn a() { 1; }\nstruct S;\nimpl S { fn x(&self) { 1; } fn y(&self) { 2; } }\nfn a() {}\n";
    let after = format!("// a new comment\n\n{}", before.replace("2;", "3;"));
    let read = |s: &str| FileRecord::read("f.rs", s, Dialect::Rust);
    let (before, after) = (read(before), read(&after));
    let keys = |r: &FileRecord| r.symbols.iter().map(|s| s.key.clone()).collect::<Vec<_>>();
    assert_eq!(keys(&before), ["a", "S", "S.x", "S.y", "a~2"]);
    assert_eq!(keys(&before), keys(&after));
    let changed: Vec<_> = before
        .symbols
        .iter()
        .zip(&after.symbols)
        .filter(|(a, b)| a.digest != b.digest)
        .map(|(a, _)| a.key.as_str())
        .collect();
    assert_eq!(changed, ["S.y"]);
}

#[test]
fn a_base_may_be_named_through_a_value_whose_type_is_not_known_yet() {
    let model = build(&[(
        "a.py",
        "class Kit:\n    pass\n\nkit = Kit()\n\nclass User(kit.Model):\n    pass\n",
    )]);
    has(&model, &["a.py#kit Call a.py#Kit"]);
}
