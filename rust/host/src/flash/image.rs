use super::{Command, Context, Path, Result, Value, fs, run};
pub fn merge_image(build: &Path, destination: &Path) -> Result<()> {
    let build = build.canonicalize()?;
    let destination = if destination.is_absolute() {
        destination.to_path_buf()
    } else {
        std::env::current_dir()?.join(destination)
    };
    let meta: Value = serde_json::from_slice(&fs::read(build.join("flasher_args.json"))?)?;
    let mut command =
        Command::new(std::env::var_os("INKBOY_ESPTOOL").unwrap_or_else(|| "esptool".into()));
    command
        .current_dir(build)
        .args(["--chip", "esp32s3", "merge-bin", "-o"])
        .arg(destination);
    for arg in meta["write_flash_args"]
        .as_array()
        .context("missing write_flash_args")?
    {
        command.arg(arg.as_str().context("invalid flash argument")?);
    }
    let mut files: Vec<_> = meta["flash_files"]
        .as_object()
        .context("missing flash_files")?
        .iter()
        .collect();
    files.sort_by_key(|(offset, _)| {
        u32::from_str_radix(offset.trim_start_matches("0x"), 16).unwrap_or(u32::MAX)
    });
    for (offset, file) in files {
        command
            .arg(offset)
            .arg(file.as_str().context("invalid image path")?);
    }
    run(&mut command)
}
