use voidforge_core::safety::{SafetyConfig, ENV_ALLOW};

fn main() {
    let cfg = SafetyConfig::from_env();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("status") | None => {
            let out = serde_json::json!({
                "version": voidforge_core::VERSION,
                "mode": if cfg.allow_destructive { "real" } else { "dry-run" },
                "env": ENV_ALLOW,
                "test_mode": cfg.test_devices.is_some(),
            });
            println!("{out}");
        }
        Some(other) => {
            eprintln!("unknown command: {other} (more commands arrive in later phases)");
            std::process::exit(2);
        }
    }
}
