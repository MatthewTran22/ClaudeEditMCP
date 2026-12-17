use anyhow::Result;
use helper::{Settings, new_link, new_secret, run, sign_up};

const HELP: &str = "helper               stay connected to the bridge
helper link          show the personal link for Claude
helper new-link      make a new link, the old one stops working
helper new-secret    make a new secret for this computer

Settings (environment): HELPER_BRIDGE, HELPER_HOME, HELPER_LAB";

#[tokio::main]
async fn main() -> Result<()> {
    let mut settings = Settings::default();
    let setting = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    if let Some(v) = setting("HELPER_BRIDGE") {
        settings.bridge = v.trim_end_matches('/').into();
    }
    if let Some(v) = setting("HELPER_HOME") {
        settings.home = v.into();
    }
    if let Some(v) = setting("HELPER_LAB") {
        settings.lab.address = v;
    }
    match std::env::args().nth(1).as_deref() {
        None => {
            println!(
                "Your personal link for Claude, keep it to yourself:\n{}",
                sign_up(&settings).await?.link
            );
            let (stop, stopped) = tokio::sync::watch::channel(false);
            tokio::spawn(async move {
                let _ = tokio::signal::ctrl_c().await;
                let _ = stop.send(true);
            });
            run(settings, stopped).await?;
        }
        Some("link") => println!("{}", sign_up(&settings).await?.link),
        Some("new-link") => println!("{}", new_link(&settings).await?),
        Some("new-secret") => {
            new_secret(&settings).await?;
            println!("This computer has a new secret. The old one does not work any more.");
        }
        Some(_) => println!("{HELP}"),
    }
    Ok(())
}
