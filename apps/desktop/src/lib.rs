pub mod analysis;
pub mod app;
pub mod canvas;
pub mod cli;
pub mod icons;
pub mod pipeline;
pub mod replay;
pub mod samples;
pub mod ui;
pub mod worker;

pub use app::run;
pub use cli::{BenchCli, BenchMode, CliOptions};
