//! What can go wrong when sound comes in. cpal's own error kinds are folded into the few a program acts on
//! differently: there is nothing to open, the person has to allow something, this system cannot, or the device failed.

/// Why devices could not be listed or opened, or why an open stream stopped.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CaptureError {
    /// Nothing to open: no microphone, no output whose sound could be recorded, or the device went away.
    #[error("no sound device")]
    NoDevice,
    /// The system refused: microphone access is off for the program (on Windows, in the privacy settings). A Mac
    /// mostly does not refuse but hands out silence; the program checks its permission itself.
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    /// This system, device or sample format cannot be recorded here; the text says which.
    #[error("unsupported: {0}")]
    Unsupported(String),
    /// The device or the system's sound service failed; the text is the system's.
    #[error("sound device error: {0}")]
    Device(String),
}

/// A cpal error as one of ours.
pub(crate) fn from_cpal(error: cpal::Error) -> CaptureError {
    use cpal::ErrorKind;
    match error.kind() {
        ErrorKind::DeviceNotAvailable => CaptureError::NoDevice,
        ErrorKind::PermissionDenied => CaptureError::PermissionDenied(error.to_string()),
        ErrorKind::HostUnavailable | ErrorKind::UnsupportedConfig | ErrorKind::UnsupportedOperation => {
            CaptureError::Unsupported(error.to_string())
        }
        _ => CaptureError::Device(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpal_errors_fold_into_what_a_program_acts_on() {
        let error = |kind: cpal::ErrorKind| from_cpal(cpal::Error::with_message(kind, "the system's text"));
        assert_eq!(error(cpal::ErrorKind::DeviceNotAvailable), CaptureError::NoDevice);
        assert_eq!(
            error(cpal::ErrorKind::PermissionDenied),
            CaptureError::PermissionDenied("the system's text".into())
        );
        assert_eq!(error(cpal::ErrorKind::UnsupportedConfig), CaptureError::Unsupported("the system's text".into()));
        assert_eq!(error(cpal::ErrorKind::DeviceBusy), CaptureError::Device("the system's text".into()));
        assert_eq!(CaptureError::Device("x".into()).to_string(), "sound device error: x");
    }
}
