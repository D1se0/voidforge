use voidforge_core::device::DeviceInfo;
use voidforge_core::platform::system_provider;
use voidforge_core::safety::{SafetyConfig, ENV_ALLOW};
use voidforge_core::watch::Watcher;

fn with_protection(d: &DeviceInfo) -> serde_json::Value {
    let mut v = serde_json::to_value(d).expect("serialisable");
    let reasons = d.protection_reasons();
    v["protected"] = (!reasons.is_empty()).into();
    v["protection_reasons"] = serde_json::to_value(reasons).expect("serialisable");
    v
}

fn main() {
    let cfg = SafetyConfig::from_env();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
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
        Some("list") => match system_provider().list() {
            Ok(devs) if json => {
                let v: Vec<_> = devs.iter().map(with_protection).collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&v).expect("serialisable")
                );
            }
            Ok(devs) => {
                for d in devs {
                    let flag = if d.is_protected() {
                        "PROTECTED"
                    } else {
                        "free"
                    };
                    println!(
                        "{:<8} {:<22} {:>8} MiB  {:<10} {}",
                        d.id,
                        d.path,
                        d.size_bytes >> 20,
                        flag,
                        d.model
                    );
                }
            }
            Err(e) => fail(&e.to_string(), json),
        },
        Some("watch") => {
            let p = system_provider();
            let mut w = Watcher::new(p.as_ref()).unwrap_or_else(|e| {
                fail(&e.to_string(), true);
                unreachable!()
            });
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                match w.poll() {
                    Ok(evs) => evs.iter().for_each(|e| {
                        println!("{}", serde_json::to_string(e).expect("serialisable"))
                    }),
                    Err(e) => fail(&e.to_string(), true),
                }
            }
        }
        Some(other) => {
            eprintln!("unknown command: {other}");
            std::process::exit(2);
        }
    }
}

fn fail(msg: &str, json: bool) {
    if json {
        println!("{}", serde_json::json!({ "error": msg }));
    } else {
        eprintln!("error: {msg}");
    }
    std::process::exit(1);
}
