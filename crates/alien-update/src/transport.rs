use std::io::Write;

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    /// Includes no network connection.
    #[error("GitHub could not be reached: {0}")]
    Network(String),
    #[error("GitHub answered with code {0}")]
    Status(u16),
    #[error("an address outside GitHub or without HTTPS was refused")]
    Address,
    #[error("the answer is larger than allowed")]
    TooLarge,
    #[error("the answer could not be stored: {0}")]
    Store(std::io::Error),
}

/// Reads one address. The real one is [`crate::GitHub`]; tests stand in for it.
pub trait Transport {
    /// Writes the answer of `url` to `to`. An error of `to` ends the transfer.
    fn get(&self, url: &str, to: &mut dyn Write) -> Result<(), FetchError>;
}

/// Stops a transfer at `limit` bytes, whatever the other side says.
pub(crate) fn get_at_most(
    transport: &dyn Transport,
    url: &str,
    limit: u64,
    to: &mut dyn Write,
) -> Result<(), FetchError> {
    let mut capped = Capped {
        to,
        left: limit,
        over: false,
    };
    let result = transport.get(url, &mut capped);
    if capped.over {
        return Err(FetchError::TooLarge);
    }
    result
}

/// The whole answer, for the small files.
pub(crate) fn read_at_most(
    transport: &dyn Transport,
    url: &str,
    limit: u64,
) -> Result<Vec<u8>, FetchError> {
    let mut bytes = Vec::new();
    get_at_most(transport, url, limit, &mut bytes)?;
    Ok(bytes)
}

struct Capped<'a> {
    to: &'a mut dyn Write,
    left: u64,
    over: bool,
}

impl Write for Capped<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let Some(left) = self.left.checked_sub(bytes.len() as u64) else {
            self.over = true;
            return Err(std::io::ErrorKind::FileTooLarge.into());
        };
        self.to.write_all(bytes)?;
        self.left = left;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.to.flush()
    }
}
