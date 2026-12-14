//! Embeds the 8-bit pixel-art icon, PE version metadata, and asInvoker manifest on Windows builds.

fn main() {
    println!("cargo:rerun-if-changed=assets/splits.ico");
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/splits.ico");
        res.set("ProductName", "SPLITS");
        res.set(
            "FileDescription",
            "SPLITS — 8-Bit Roguelike Bullet-Hell Zombie Shooter",
        );
        res.set("OriginalFilename", "splits.exe");
        res.set("InternalName", "splits");
        res.set("CompanyName", "SPLITS Indie Dev");
        res.set("LegalCopyright", "MIT License");
        res.set_manifest(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="0.7.0.0" processorArchitecture="*" name="SPLITS.Game" type="win32"/>
  <description>SPLITS — 32-Bit Dungeon Roguelike Bullet-Hell Zombie Shooter</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>"#,
        );
        if let Err(err) = res.compile() {
            panic!("failed to compile Windows icon/metadata resources: {err}");
        }
    }
}
