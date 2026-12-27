//! `sinephile-relay [address]`: a relay for Watch Together, for a machine others can reach. See `docs/specs/connected.md`.

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<()> {
    let at = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "0.0.0.0:4433".into());
    let door = tokio::net::TcpListener::bind(&at).await?;
    println!(
        "Relaying on {}. It keeps nothing, and cannot read what it passes on.",
        door.local_addr()?
    );
    sinephile_together::relay::serve(door).await;
    Ok(())
}
