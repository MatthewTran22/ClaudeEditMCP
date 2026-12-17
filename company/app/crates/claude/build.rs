//! tauri-build puts the Windows manifest and the icon only into the programs of crates/desktop. The app with
//! Claude in it, `editor-claude`, is a program of this crate, so it needs them here. Without the manifest the
//! program asks for TaskDialogIndirect from the wrong comctl32 and Windows stops it before any of our code runs.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../desktop/icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The same two things tauri-build adds: Common-Controls 6, and the icon under the id Tauri looks for.
    let manifest = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*" />
    </dependentAssembly>
  </dependency>
</assembly>"#;
    let icon = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
        .join("../desktop/icons/icon.ico");
    let mut resource = tauri_winres::WindowsResource::new();
    resource.set_manifest(manifest);
    resource.set("FileDescription", "Editor");
    // 32512 is the id of the window icon in Tauri.
    resource.set_icon_with_id(&icon.display().to_string(), "32512");
    if let Err(e) = resource.compile_for_everything() {
        panic!("could not make the Windows resource file: {e}");
    }
}
