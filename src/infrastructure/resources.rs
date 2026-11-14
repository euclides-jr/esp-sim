use std::path::PathBuf;

pub struct Resources {
    pub assets: PathBuf,
    pub firmware: PathBuf,
}
impl Resources {
    pub fn discover() -> Self {
        let installed = std::env::var_os("ESP_SIM_RESOURCE_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::current_exe().ok().and_then(|exe| {
                    exe.parent()?
                        .parent()
                        .map(|root| root.join("share/esp-sim"))
                })
            })
            .filter(|root| root.join("assets").is_dir());
        if let Some(root) = installed {
            Self {
                assets: root.join("assets"),
                firmware: root.join("demo.bin"),
            }
        } else {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            Self {
                assets: root.join("assets"),
                firmware: root.join("examples/c6-gpio-demo/target/c6-gpio-demo.bin"),
            }
        }
    }
}
