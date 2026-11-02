use crate::codegen::{Target, compile as codegen};
use crate::driver::load_embedded;
use crate::model::types::Type;

pub const MAX_SOURCE: usize = 100_000;

pub fn compile(source: &str) -> (String, Vec<u8>) {
    let (sources, program) = load_embedded(source, "wasm32");
    let program = match program {
        Ok(program) => program,
        Err(diagnostic) => return (failure("verify", &diagnostic.render(&sources)), Vec::new()),
    };
    let report = crate::check::check_program(&program);
    if !report.diagnostics.is_empty() {
        let text: String = report.diagnostics.iter().map(|d| d.render(&sources)).collect();
        return (failure("verify", &text), Vec::new());
    }
    let compiled = match codegen(&program, Target::Wasm32) {
        Ok(compiled) => compiled,
        Err(diagnostic) => return (failure("compile", &diagnostic.render(&sources)), Vec::new()),
    };
    let main = program.roots.get("main").and_then(|m| program.namespaces[m.0 as usize].items.get("main")).copied();
    let result_kind = match main {
        Some(crate::model::decls::ItemRef::Fn(id)) => match &program.fn_decl(id).ret {
            Type::Unit | Type::Never => "unit",
            ret if program.type_name(ret) == "bool" => "bool",
            ret => match program.machine(ret) {
                Some(machine) if matches!(machine.repr, crate::model::types::Repr::Integral { signed: true, .. }) => "signed",
                _ => "unsigned",
            },
        },
        _ => "unit",
    };
    let assumptions = compiled
        .trusted
        .iter()
        .map(|id| {
            let decl = program.fn_decl(*id);
            let line = sources.location(decl.span).line;
            format!("{{\"line\":{line},\"goal\":{}}}", quote(&format!("external contract for {}::{}", program.module_path(decl.module), decl.name)))
        })
        .collect::<Vec<_>>()
        .join(",");
    (format!("{{\"ok\":true,\"obligations\":{},\"resultKind\":{},\"assumptions\":[{assumptions}]}}", report.obligations, quote(result_kind)), compiled.image)
}

fn failure(stage: &str, error: &str) -> String {
    format!("{{\"ok\":false,\"stage\":{},\"error\":{}}}", quote(stage), quote(error))
}

pub fn quote(text: &str) -> String {
    let mut output = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            ch if ch < ' ' => output.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => output.push(ch),
        }
    }
    output.push('"');
    output
}
