#![forbid(unsafe_code)]
pub mod barcode;
pub mod printer;
pub mod transport;
pub mod scale;
use thiserror::Error;
#[derive(Debug, Error)]
pub enum HardwareError {
    #[error("I/O: {0}")] Io(#[from] std::io::Error),
    #[error("Serial: {0}")] Serial(#[from] serialport::Error),
    #[error("USB: {0}")] Usb(#[from] rusb::Error),
    #[error("Invalid hardware data: {0}")] Invalid(&'static str),
    #[error("Device unavailable")] Unavailable,
    #[error("Device response timed out")] Timeout,
    #[error("Unstable weight")] Unstable,
    #[error("Output may have been partially delivered; do not retry automatically: {0}")] Uncertain(String),
}
pub type Result<T> = std::result::Result<T, HardwareError>;
