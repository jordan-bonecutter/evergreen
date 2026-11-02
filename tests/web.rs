use evergreen::web::compile;

#[test]
fn browser_compile_reports_metadata_and_emits_wasm() {
    let (metadata, module) = compile("use std::io::print;\n\nfn main() -> isize {\n    print(\"hi\\n\");\n    42\n}\n");
    assert!(metadata.contains("\"ok\":true"), "{metadata}");
    assert!(metadata.contains("\"resultKind\":\"signed\""), "{metadata}");
    assert!(metadata.contains("external contract for std::sys::write"), "{metadata}");
    assert_eq!(&module[..4], b"\0asm");
    let (metadata, module) = compile("fn f(n: usize) -> usize where n > 0 { n } fn main() -> isize { f(0) as isize }");
    assert!(metadata.contains("\"ok\":false"), "{metadata}");
    assert!(metadata.contains("main.evg"), "{metadata}");
    assert!(module.is_empty());
}
