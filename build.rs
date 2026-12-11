use std::path::Path;

/// Google OAuth client for this build: `secrets/google_client.json` (git-ignored) or the
/// `OUTATIME_GOOGLE_CLIENT_ID` / `OUTATIME_GOOGLE_CLIENT_SECRET` environment variables (CI).
/// Missing credentials are not a build error: the app then reports that Google is not configured.
fn google_client() -> (String, String) {
    let path = Path::new("secrets/google_client.json");
    println!("cargo:rerun-if-changed=secrets/google_client.json");
    println!("cargo:rerun-if-env-changed=OUTATIME_GOOGLE_CLIENT_ID");
    println!("cargo:rerun-if-env-changed=OUTATIME_GOOGLE_CLIENT_SECRET");
    if let Ok(text) = std::fs::read_to_string(path) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
            let c = json.get("installed").or_else(|| json.get("web")).unwrap_or(&json);
            let get = |k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let (id, secret) = (get("client_id"), get("client_secret"));
            if !id.is_empty() && !secret.is_empty() {
                return (id, secret);
            }
        }
        println!("cargo:warning=secrets/google_client.json is present but has no client_id/client_secret");
    }
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    (env("OUTATIME_GOOGLE_CLIENT_ID"), env("OUTATIME_GOOGLE_CLIENT_SECRET"))
}

fn main() {
    // Text in .slint files is translated at run time from lang/<code>/LC_MESSAGES/outatime-desktop.po.
    let config = slint_build::CompilerConfiguration::new()
        .with_bundled_translations("lang")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", config).expect("slint build failed");
    println!("cargo:rerun-if-changed=lang");
    let (id, secret) = google_client();
    println!("cargo:rustc-env=OUTATIME_GOOGLE_CLIENT_ID={id}");
    println!("cargo:rustc-env=OUTATIME_GOOGLE_CLIENT_SECRET={secret}");
    // "owner/name" of the GitHub repository that publishes releases. Empty: no update check.
    println!("cargo:rerun-if-env-changed=OUTATIME_UPDATE_REPO");
    println!("cargo:rustc-env=OUTATIME_UPDATE_REPO={}", std::env::var("OUTATIME_UPDATE_REPO").unwrap_or_default());
    println!("cargo:rerun-if-changed=assets/update_pubkey.txt");
    println!("cargo:rerun-if-changed=assets/icon/outatime.ico");
    embed_icon();
}

/// Put the icon and version info into the .exe (what Explorer and the taskbar show).
#[cfg(windows)]
fn embed_icon() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon/outatime.ico");
    res.set("ProductName", "OUTATIME");
    res.set("FileDescription", "OUTATIME - calendar alerts");
    // Declares Windows 10/11 support: without it Windows runs the app in compatibility mode, which
    // can switch off newer shell features such as the snap-layouts flyout.
    res.set_manifest(
        r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#,
    );
    if let Err(err) = res.compile() {
        println!("cargo:warning=cannot embed the exe icon: {err}");
    }
}

#[cfg(not(windows))]
fn embed_icon() {}
