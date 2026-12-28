//! The lines on the pipe. What does not read exactly is ignored.

use alien_backend::ManualHold;

/// Longer than any line the app writes. Longer input is not read as one.
const LONGEST_LINE: usize = 512;
/// What the helper says once it watches.
pub(super) const READY: &str = "ready";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Message {
    Held {
        hold: ManualHold,
        restore_previous: bool,
        /// Whether silence means the app hangs. Otherwise only its death does.
        timed: bool,
    },
    Released,
}

pub(super) fn write(message: &Message) -> String {
    let Message::Held {
        hold,
        restore_previous,
        timed,
    } = message
    else {
        return "released\n".to_owned();
    };
    let word = if *timed { "hold" } else { "keep" };
    let return_mode = hold
        .return_mode
        .map_or_else(|| "-".to_owned(), |code| code.to_string());
    let codes: Vec<String> = hold
        .codes
        .iter()
        .map(|(index, code)| format!("{index}:{code}"))
        .collect();
    format!(
        "{word} {} {return_mode} {} {}\n",
        hold.previous,
        u8::from(*restore_previous),
        codes.join(",")
    )
}

pub(super) fn read(line: &str) -> Option<Message> {
    if line.len() > LONGEST_LINE {
        return None;
    }
    let mut parts = line.trim_end_matches(['\r', '\n']).split(' ');
    let timed = match parts.next()? {
        "released" => return parts.next().is_none().then_some(Message::Released),
        "hold" => true,
        "keep" => false,
        _ => return None,
    };
    let previous = parts.next()?.parse().ok()?;
    let return_mode = match parts.next()? {
        "-" => None,
        code => Some(code.parse().ok()?),
    };
    let restore_previous = match parts.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let codes = parts.next()?.split(',').filter(|entry| !entry.is_empty());
    let codes = codes
        .map(|entry| {
            let (index, code) = entry.split_once(':')?;
            Some((index.parse().ok()?, code.parse().ok()?))
        })
        .collect::<Option<_>>()?;
    let hold = ManualHold {
        previous,
        return_mode,
        codes,
    };
    parts.next().is_none().then_some(Message::Held {
        hold,
        restore_previous,
        timed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back() {
        let held = |return_mode, codes: &[(usize, u8)], timed| Message::Held {
            hold: ManualHold {
                previous: 160,
                return_mode,
                codes: codes.iter().copied().collect(),
            },
            restore_previous: timed,
            timed,
        };
        for message in [
            held(Some(163), &[(1, 160), (4, 163)], true),
            held(None, &[], false),
            Message::Released,
        ] {
            assert_eq!(read(&write(&message)), Some(message));
        }
    }

    #[test]
    fn anything_else_is_ignored() {
        let long = format!("hold 160 - 1 {}", "1:160,".repeat(100));
        for line in [
            "",
            "setpower=1",
            "released now",
            "hold 160 - 1",
            "hold 999 - 1 ",
            "hold 160 - 2 ",
            "hold 160 - 1 1:160 extra",
            "hold 160 - 1 1=160",
            long.as_str(),
        ] {
            assert_eq!(read(line), None, "{line}");
        }
    }
}
