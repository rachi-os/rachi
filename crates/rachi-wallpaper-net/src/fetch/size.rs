//! `--atleast WxH`.

use rachi_agent::AgentError;

/// `3840x2160` as `(width, height)`; anything else is `input.invalid` naming the option.
pub fn check_size(text: &str, option: &str) -> Result<(u32, u32), AgentError> {
    let wrong = || AgentError::invalid_input(format!("{option} must look like 3840x2160"));
    let (width, height) = text
        .to_lowercase()
        .split_once('x')
        .map(|(first, second)| (first.trim().to_owned(), second.trim().to_owned()))
        .ok_or_else(wrong)?;
    Ok((
        width.parse().map_err(|_| wrong())?,
        height.parse().map_err(|_| wrong())?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_reads_width_and_height() {
        assert_eq!(check_size("3840x2160", "--atleast").unwrap(), (3840, 2160));
        assert_eq!(check_size("1920X1080", "--atleast").unwrap(), (1920, 1080));
    }

    #[test]
    fn size_refuses_other_text_naming_the_option() {
        for bad in ["4k", "3840", "axb", "3840x", "1x2x3"] {
            let error = check_size(bad, "--atleast").unwrap_err();
            assert_eq!(error.id(), "input.invalid", "{bad}");
            assert!(error.message().contains("--atleast"));
        }
    }
}
