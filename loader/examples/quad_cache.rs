#[path = "../src/quad_cache.rs"]
mod quad_cache;
fn main() -> anyhow::Result<()> {
    let game = std::env::args_os().nth(1).expect("pass game executable");
    let dir = quad_cache::directory()?;
    println!(
        "{} {}",
        dir.display(),
        quad_cache::prepare(std::path::Path::new(&game), &dir)?
    );
    Ok(())
}
