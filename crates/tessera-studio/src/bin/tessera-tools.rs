//! tessera-tools: the maintenance tools of Tessera, apart from the studio so that they work when the
//! studio does not start (no library, no usable GPU, a damaged configuration).
//!
//!   tessera-tools setup                              the LDraw library window (first run, preferences)
//!   tessera-tools doctor [--deep] [--offline]        checks of the system, the configuration and the library
//!   tessera-tools bench <model> [--size WxH] [--frames N] [--stage NAME]
//!   tessera-tools ldraw status | install | update | unofficial    the library from the terminal

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use tessera_studio::{bench, doctor, i18n, ldraw_setup, library, setup_app};
    let args: Vec<String> = std::env::args().skip(1).collect();
    i18n::init_from_env(library::opt(&args, "--lang"));
    let result = match args.first().map(String::as_str) {
        Some("setup") => setup_app::run_command(),
        Some("doctor") => doctor::run(&args[1..]),
        Some("bench") => bench::run(&args[1..]),
        Some("ldraw") => ldraw_setup::run_cli(&args[1..]),
        _ => {
            println!("tessera-tools {}\n\nusage:\n  tessera-tools setup\n  tessera-tools doctor [--deep] [--offline] [--ldraw DIR]\n  tessera-tools bench <model> [--size WxH] [--frames N] [--stage NAME]\n  tessera-tools ldraw status | install | update | unofficial", env!("CARGO_PKG_VERSION"));
            return;
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
