//! OpenRGB SDK packets of the Effects plugin (protocol version 2): list effects, start and stop
//! them by name, with the C++ plugin's byte layout.

/// `NET_PACKET_ID_REQUEST_EFFECT_LIST`.
pub const REQUEST_EFFECT_LIST: u32 = 0;
/// `NET_PACKET_ID_START_EFFECT`.
pub const START_EFFECT: u32 = 20;
/// `NET_PACKET_ID_STOP_EFFECT`.
pub const STOP_EFFECT: u32 = 21;

/// One effect in the list: display name, description, running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// `EffectName` (translated display name)
    pub name: String,
    /// `EffectDescription`
    pub description: String,
    /// Running
    pub enabled: bool,
}

fn push_string(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    // unsigned short length including the terminating NUL
    let len = u16::try_from(bytes.len() + 1).unwrap_or(u16::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&bytes[..usize::from(len) - 1]);
    out.push(0);
}

/// The reply to `REQUEST_EFFECT_LIST`: `u32` total size (which, as in the C++, also counts the
/// request's own payload size), `u16` count, then per effect a length-prefixed name, a
/// length-prefixed description and a `bool`.
#[must_use]
pub fn effect_list(effects: &[Entry], request_size: usize) -> Vec<u8> {
    let mut body = Vec::new();
    let count = u16::try_from(effects.len()).unwrap_or(u16::MAX);
    body.extend_from_slice(&count.to_le_bytes());
    for e in effects.iter().take(usize::from(count)) {
        push_string(&mut body, &e.name);
        push_string(&mut body, &e.description);
        body.push(u8::from(e.enabled));
    }
    let total = request_size + 4 + body.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&u32::try_from(total).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(&body);
    out.resize(total, 0);
    out
}

/// The effect name of a start/stop packet: `u16` length, then the NUL-terminated name.
#[must_use]
pub fn packet_name(data: &[u8]) -> Option<String> {
    let rest = data.get(2..)?;
    let end = rest.iter().position(|b| *b == 0).unwrap_or(rest.len());
    Some(String::from_utf8_lossy(&rest[..end]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_list_layout() {
        let bytes = effect_list(
            &[Entry {
                name: "Comet".into(),
                description: "D".into(),
                enabled: true,
            }],
            0,
        );
        assert_eq!(
            &bytes[..4],
            &u32::try_from(bytes.len()).unwrap().to_le_bytes()
        );
        assert_eq!(&bytes[4..6], &1u16.to_le_bytes());
        assert_eq!(&bytes[6..8], &6u16.to_le_bytes());
        assert_eq!(&bytes[8..14], b"Comet\0");
        assert_eq!(&bytes[14..16], &2u16.to_le_bytes());
        assert_eq!(&bytes[16..18], b"D\0");
        assert_eq!(bytes[18], 1);
        assert_eq!(bytes.len(), 19);
    }

    #[test]
    fn names_parse_from_packets() {
        let mut p = 6u16.to_le_bytes().to_vec();
        p.extend_from_slice(b"Comet\0");
        assert_eq!(packet_name(&p).as_deref(), Some("Comet"));
        assert_eq!(packet_name(&[1]), None);
    }
}
