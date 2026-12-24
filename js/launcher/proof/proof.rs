//! Stands in for `nerve-server`, `nerve-gpui` and `nerve-web-serve` in the
//! proof: prints its name, arguments and `NERVE_NODE`, then exits with 7.

fn main() {
    let mut arguments = std::env::args();
    let program = arguments.next().unwrap_or_default();
    let name = std::path::Path::new(&program)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    println!("program={name}");
    for argument in arguments {
        println!("argument={argument}");
    }
    println!("node={}", std::env::var("NERVE_NODE").unwrap_or_default());
    std::process::exit(7);
}
