use crate::core::models::{AppEntry, AppSource, InstallerKind};
use crate::core::util::run_command_line;
use std::time::Duration;

/// Winget does not expose a documented API, so its textual `list` output is
/// parsed. The output is column-aligned; the dash separator line tells us
/// where every column starts, which keeps the parser independent of the
/// localized header row.
fn column_starts(separator: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut in_run = false;
    for (index, ch) in separator.chars().enumerate() {
        if ch == '-' {
            if !in_run {
                starts.push(index);
                in_run = true;
            }
        } else {
            in_run = false;
        }
    }
    starts
}

fn slice_column(line: &[char], starts: &[usize], index: usize) -> String {
    let Some(&start) = starts.get(index) else {
        return String::new();
    };
    if start >= line.len() {
        return String::new();
    }
    let end = starts
        .get(index + 1)
        .copied()
        .map(|end| end.min(line.len()))
        .unwrap_or(line.len());
    line[start..end]
        .iter()
        .collect::<String>()
        .trim()
        .to_string()
}

/// Winget package ids contain a dot and never contain whitespace. A very long
/// application name can push the id out of its column, so the sliced value is
/// validated before it is trusted.
fn looks_like_package_id(value: &str) -> bool {
    value.len() >= 3
        && value.contains('.')
        && value.chars().any(|c| c.is_ascii_alphabetic())
        && !value.chars().any(char::is_whitespace)
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

/// Recover the id (and a following version) from a row whose columns do not
/// line up. The first id-shaped token after the name is used.
fn recover_id(line: &str) -> Option<(String, Option<String>)> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let index = tokens
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, token)| looks_like_package_id(token))
        .map(|(index, _)| index)?;
    let id = tokens[index].to_string();
    let version = tokens
        .get(index + 1)
        .filter(|token| token.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(|token| token.to_string());
    Some((id, version))
}

/// `winget` may emit UTF-8, UTF-16 with a BOM, or UTF-16 without one when its
/// output is redirected. Decode whichever form shows up.
fn decode_output(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return String::from_utf16_lossy(
            &bytes[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        );
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return String::from_utf16_lossy(
            &bytes[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        );
    }
    // No BOM but mostly NUL high bytes: still UTF-16LE (winget's usual redirect).
    let sample = &bytes[..bytes.len().min(64)];
    let (pairs, _) = sample.as_chunks::<2>();
    if pairs.len() >= 2 && pairs.iter().filter(|c| c[1] == 0).count() * 2 >= pairs.len() {
        return String::from_utf16_lossy(
            &bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        );
    }
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn parse_winget_list(output: &str) -> Vec<(String, String, Option<String>)> {
    let mut rows = Vec::new();
    let mut starts: Option<Vec<usize>> = None;

    for line in output.lines() {
        let chars: Vec<char> = line.chars().collect();
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if starts.is_none() {
            // The separator row is the only line made of dash runs.
            let is_separator = !trimmed.is_empty()
                && chars.iter().all(|ch| *ch == '-' || ch.is_whitespace())
                && trimmed.contains('-');
            if is_separator {
                starts = Some(column_starts(line));
            }
            continue;
        }
        let starts = starts.as_ref().expect("separator was found");
        let mut name = slice_column(&chars, starts, 0);
        let mut id = slice_column(&chars, starts, 1);
        let mut version = slice_column(&chars, starts, 2);
        if name == "Name" && id == "Id" {
            continue;
        }
        if name.is_empty() || id.is_empty() || id.chars().any(char::is_whitespace) {
            // The name overflowed its column and pushed the id sideways.
            let Some((recovered_id, recovered_version)) = recover_id(line) else {
                continue;
            };
            let Some(position) = line.find(&recovered_id) else {
                continue;
            };
            name = line[..position].trim().to_string();
            id = recovered_id;
            version = recovered_version.unwrap_or_default();
        }
        if name.is_empty() || id.is_empty() {
            continue;
        }
        if version.eq_ignore_ascii_case("Unknown") {
            version.clear();
        }
        rows.push((
            name,
            id,
            if version.is_empty() {
                None
            } else {
                Some(version)
            },
        ));
    }
    rows
}

fn winget_app(name: &str, id: &str, version: Option<String>) -> AppEntry {
    AppEntry {
        id: AppEntry::stable_id("winget", id),
        name: name.to_string(),
        version,
        publisher: None,
        install_location: None,
        uninstall_string: Some(format!(
            "winget.exe uninstall --id \"{}\" --silent --disable-interactivity",
            id.replace('"', "")
        )),
        source: AppSource::Winget,
        installer: InstallerKind::Winget,
        tags: vec!["package".into(), "winget".into()],
        ..Default::default()
    }
}

pub fn read_winget_apps() -> Vec<AppEntry> {
    // Timeout guards against a hung source agreement prompt; a missing winget
    // binary simply produces error text without a separator row (empty result).
    let outcome = match run_command_line(
        r#"winget.exe list --accept-source-agreements --disable-interactivity"#,
        None,
        true,
        Duration::from_secs(90),
    ) {
        Ok(outcome) if !outcome.timed_out => outcome,
        _ => return Vec::new(),
    };
    let text = decode_output(outcome.output.as_bytes());
    parse_winget_list(&text)
        .into_iter()
        .filter(|(name, id, _)| !name.is_empty() && !id.is_empty())
        .map(|(name, id, version)| winget_app(&name, &id, version))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Name                                Id                                       Version        Available      Source\n\
        ----                                --                                       -------        ---------      ------  \n\
        7-Zip                               7zip.7zip                                24.08                           winget\n\
        Google Chrome                       Google.Chrome                            131.0.6778.86                    winget\n\
        Some App With A Long Name That Overflows The Column      Vendor.Something   1.2.3          1.4.0          winget\n\
        Unknown Version App                 Vendor.UnknownVersion                    Unknown                        winget\n";

    #[test]
    fn parses_rows_after_the_separator() {
        let rows = parse_winget_list(SAMPLE);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].0, "7-Zip");
        assert_eq!(rows[0].1, "7zip.7zip");
        assert_eq!(rows[0].2.as_deref(), Some("24.08"));
    }

    #[test]
    fn versions_reported_as_unknown_become_none() {
        let rows = parse_winget_list(SAMPLE);
        let unknown = rows.iter().find(|row| row.1 == "Vendor.UnknownVersion");
        assert!(unknown.is_some());
        assert_eq!(unknown.unwrap().2, None);
    }

    #[test]
    fn output_without_a_separator_yields_nothing() {
        assert!(parse_winget_list("winget not recognized as an internal command").is_empty());
        assert!(parse_winget_list("").is_empty());
    }

    #[test]
    fn header_rows_are_skipped() {
        let rows = parse_winget_list(SAMPLE);
        assert!(!rows.iter().any(|row| row.0 == "Name" && row.1 == "Id"));
    }

    #[test]
    fn overflowing_names_do_not_corrupt_the_id() {
        let rows = parse_winget_list(SAMPLE);
        let overflow = rows
            .iter()
            .find(|row| row.0.starts_with("Some App With"))
            .expect("overflowing row is parsed");
        assert_eq!(overflow.1, "Vendor.Something");
        assert_eq!(overflow.2.as_deref(), Some("1.2.3"));
    }

    #[test]
    fn recovering_an_id_skips_version_like_words_in_the_name() {
        let (id, version) =
            recover_id("Long App 2.0 Name Here Vendor.Real 1.0").expect("package id is recovered");
        assert_eq!(id, "Vendor.Real");
        assert_eq!(version.as_deref(), Some("1.0"));
    }

    #[test]
    fn ids_without_a_dot_are_kept() {
        let text = "Name     Id\n-------- --\nPlain    PlainId\n";
        let rows = parse_winget_list(text);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1, "PlainId");
    }

    #[test]
    fn utf16_le_with_bom_is_decoded() {
        let text = "Name  Id\n----  --\nTest  Test.App  1.0";
        let mut bytes = vec![0xFF, 0xFE];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let decoded = decode_output(&bytes);
        assert!(decoded.contains("Test.App"));
    }

    #[test]
    fn utf8_passthrough() {
        assert_eq!(decode_output("plain text".as_bytes()), "plain text");
    }
}
