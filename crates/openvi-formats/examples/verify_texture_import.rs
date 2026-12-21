//! Optional development check; arguments are local files and are never copied into the source tree.
fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    anyhow::ensure!(args.len() == 3, "usage: verify_texture_import <game> <hex-key> <dgtex>");
    let key = u64::from_str_radix(&args[1].to_string_lossy(), 16)?;
    let original = openvi_formats::texture_import::original(std::path::Path::new(&args[0]), key)?;
    let mut linear = args[2].clone();
    linear.push(".linear");
    original.validate(&std::fs::read(&args[2])?, &std::fs::read(linear)?)?;
    println!(
        "Validated every compressed block of {} native mip levels",
        original.mips
    );
    Ok(())
}
