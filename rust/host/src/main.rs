use anyhow::Result;
use clap::{Parser, Subcommand};
use inkboy_tools::{dependencies, legacy_tests, root, safety};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "InkBoy development tools")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Fetch and verify the pinned SQLite and Zstandard dependencies.
    FetchDependencies {
        #[arg(long)]
        directory: Option<PathBuf>,
    },
    /// Audit the display command whitelist and firmware configuration.
    CheckSafety {
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Capture serial logs and verify firmware identity.
    CaptureSerial(inkboy_tools::serial::Capture),
    /// Verify the partition layout and flash only the application slot.
    FlashApp(inkboy_tools::flash::Flash),
    /// Merge the images described by ESP-IDF flasher_args.json.
    MergeImage {
        build: PathBuf,
        destination: PathBuf,
    },
    /// Prepare offline audio cache from a read-only Anki collection.
    PrepareAudio(inkboy_tools::audio::PrepareAudio),
    BuildFonts(inkboy_tools::fonts::BuildFonts),
    BenchGrayPlan {
        #[arg(default_value = "HEAD")]
        revision: String,
    },
    /// Prepare SD configuration and font assets.
    Provision(inkboy_tools::provision::Provision),
    /// Regenerate default preset JSON from the compiled firmware encoder.
    ExportDefaultPresets {
        directory: Option<PathBuf>,
    },
    /// Run one legacy firmware regression using the compiled host fakes.
    TestLegacy {
        name: String,
        #[arg(long)]
        wake_early_us: Option<u16>,
    },
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Action::FetchDependencies { directory } => dependencies::fetch(directory.as_deref()),
        Action::CheckSafety { config } => {
            safety::check(&config.unwrap_or_else(|| root().join("sdkconfig")))
        }
        Action::CaptureSerial(args) => args.run(),
        Action::FlashApp(args) => args.run(),
        Action::MergeImage { build, destination } => {
            inkboy_tools::flash::merge_image(&build, &destination)
        }
        Action::PrepareAudio(args) => args.run(),
        Action::BuildFonts(args) => args.run(),
        Action::BenchGrayPlan { revision } => inkboy_tools::benchmark::compare(&revision),
        Action::Provision(args) => args.run(),
        Action::ExportDefaultPresets { directory } => legacy_tests::export_default_presets(
            &directory.unwrap_or_else(|| root().join("presets")),
        ),
        Action::TestLegacy {
            name,
            wake_early_us,
        } => legacy_tests::execute_named(&name, wake_early_us),
    }
}
