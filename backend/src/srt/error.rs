use parse_display::ParseError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SrtFileError {
    #[error("Failed to parse data from STR file, source: {source}")]
    FailedToParseData {
        #[from]
        source: ParseError,
    },

    #[error("Unable to open SRT file, source: {source}")]
    UnableToOpenFile {
        #[from]
        source: srtparse::ReaderError,
    },
    #[error("Not a readable fpvOS telemetry file")]
    InvalidTelemetry,
    #[error("No frames found in SRT file")]
    NoFrames,
}
