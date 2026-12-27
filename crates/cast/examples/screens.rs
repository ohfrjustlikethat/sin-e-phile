//! The screens on this network and what each says it opens. It asks, and plays nothing.
//!
//! `cargo run -p sinephile-cast --example screens`

use std::time::Duration;

#[tokio::main]
async fn main() {
    println!("asking from {:?}", sinephile_cast::addresses());
    for device in sinephile_cast::discover(Duration::from_secs(4)).await {
        println!("\n{} ({})", device.name, device.model);
        let abilities = match &device.at {
            sinephile_cast::At::Port(_) => sinephile_cast::chromecast::abilities(&device),
            sinephile_cast::At::Description(_) => sinephile_cast::dlna::abilities(&device).await,
        };
        println!("{abilities:?}");
    }
}
