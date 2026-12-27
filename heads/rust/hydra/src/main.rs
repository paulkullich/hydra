use anyhow::{Result, bail};
use hydra::{kernel, repl, sources};

const USAGE: &str = "hydra repl [MODULE...] | run MODULE | test MODULE | kernel
Modules are read from NAME.hydra in the current directory.";

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [op] if op == "kernel" => kernel::serve(),
        [op, modules @ ..] if op == "repl" => {
            repl::run(modules, sources::local, |c| repl::interact(c, "hydra"))
        }
        [op, name] if op == "run" => {
            let texts = sources::local(std::path::Path::new("."), std::slice::from_ref(name))?;
            let main = format!("{name}.main");
            let bundle = hydra::compile(&texts, &main, &[])?;
            println!("{}", repl::show(&hydra::evaluate(&bundle, &main, &[])?));
            Ok(())
        }
        [op, name] if op == "test" && sources::identifier(name) => {
            let mut console = repl::Console::new(std::slice::from_ref(name), sources::local)?;
            println!("{}", console.submit(&format!(":test {name}"))?);
            Ok(())
        }
        [op] if op == "--help" || op == "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}
