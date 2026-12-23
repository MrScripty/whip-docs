use super::*;
use crate::syntax::{analyze_file, route, Dialect};

/// The flow of one file as readable lines.
fn dump(path: &str, dialect: Dialect, source: &str) -> String {
    use std::fmt::Write as _;
    let (analysis, tree) = analyze_file(path, source, dialect);
    let flow = read(source, &analysis, tree.as_ref());
    let name = |ix: Option<Ix>| {
        ix.map_or("-".into(), |i| {
            analysis.declarations[i as usize].name.clone()
        })
    };
    let show = |p: &Path| {
        let root = match &p.root {
            Root::Slot(i) => format!("${}", flow.slots[*i as usize].name),
            Root::This => "@".into(),
            Root::Name(n) => n.to_string(),
            Root::Call(i) => format!("call{i}"),
        };
        std::iter::once(root)
            .chain(p.rest.iter().map(|part| part.to_string()))
            .collect::<Vec<_>>()
            .join(".")
    };
    let all = |p: &[Path]| p.iter().map(show).collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for i in &flow.imports {
        let names: Vec<_> = i
            .names
            .iter()
            .map(|n| format!("{}>{}", n.original, n.local))
            .collect();
        writeln!(
            out,
            "import {:?} {:?} alias={:?} *={} re={}",
            i.module, names, i.alias, i.wildcard, i.reexport
        )
        .unwrap();
    }
    for b in &flow.bases {
        writeln!(out, "base {} < {}", name(Some(b.owner)), b.name).unwrap();
    }
    if let Some(export) = &flow.default_export {
        writeln!(out, "default {export}").unwrap();
    }
    for f in &flow.functions {
        let ps: Vec<_> = f
            .parameters
            .iter()
            .map(|p| {
                let s = &flow.slots[*p as usize];
                format!(
                    "{}#{}:{}",
                    s.name,
                    s.position.unwrap(),
                    s.type_name.clone().unwrap_or_default()
                )
            })
            .collect();
        writeln!(
            out,
            "fn {}({}) -> {:?} q={:?} returns [{}]",
            name(Some(f.declaration)),
            ps.join(", "),
            f.return_type,
            f.qualifier,
            all(&f.returns)
        )
        .unwrap();
    }
    for s in flow.slots.iter().filter(|s| s.kind == SlotKind::Local) {
        writeln!(
            out,
            "let {}/{} : {:?} = [{}] decl={}",
            name(s.owner),
            s.name,
            s.type_name,
            all(&s.sources),
            name(s.declaration)
        )
        .unwrap();
    }
    for (i, c) in flow.calls.iter().enumerate() {
        let args: Vec<_> = c
            .arguments
            .iter()
            .map(|a| {
                format!(
                    "{}[{}]",
                    a.name.clone().unwrap_or_default(),
                    all(&a.sources)
                )
            })
            .collect();
        writeln!(
            out,
            "call{i} {} {}({}){}",
            name(c.owner),
            show(&c.callee),
            args.join(", "),
            if c.constructs { " new" } else { "" }
        )
        .unwrap();
    }
    for w in &flow.writes {
        writeln!(
            out,
            "write {} {} = [{}]",
            name(w.access.owner),
            show(&w.access.path),
            all(&w.sources)
        )
        .unwrap();
    }
    for r in &flow.reads {
        writeln!(out, "read {} {}", name(r.owner), show(&r.path)).unwrap();
    }
    out
}

/// Each sample in `tests/flow` is one language's spelling of the same ideas, next to
/// what must be read from it. Set `UPDATE_FLOW=1` to rewrite the readings, then
/// review them.
#[test]
fn reads_value_flow_in_every_dialect() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/flow");
    let mut dialects = Vec::new();
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if name.ends_with(".flow") {
            continue;
        }
        let dialect = route(&name, None).unwrap();
        dialects.push(dialect);
        let source = std::fs::read_to_string(&path).unwrap();
        let flow = dump(&name, dialect, &source);
        let expected = folder.join(format!("{name}.flow"));
        if std::env::var_os("UPDATE_FLOW").is_some() {
            std::fs::write(&expected, &flow).unwrap();
        }
        let expected = std::fs::read_to_string(&expected).unwrap_or_default();
        assert_eq!(flow, expected, "{name}");
    }
    dialects.sort();
    dialects.dedup();
    assert_eq!(dialects.len(), 14, "a dialect has no sample: {dialects:?}");
}

#[test]
fn stops_at_its_bounds_and_says_so() {
    let source = format!("fn f() {{ {}1{} }}", "g(".repeat(450), ")".repeat(450));
    let (analysis, tree) = analyze_file("deep.rs", &source, Dialect::Rust);
    assert!(read(&source, &analysis, tree.as_ref()).truncated);
    let chain = format!("fn f() {{ a{} }}", ".b()".repeat(3000));
    let (analysis, tree) = analyze_file("chain.rs", &chain, Dialect::Rust);
    assert!(read(&chain, &analysis, tree.as_ref()).truncated);
}
