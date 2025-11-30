//! FIX wire-format codec.
//!
//! - [`encode_raw`] serializes a [`RawMessage`] to wire bytes, filling in
//!   `BodyLength` (tag 9) and `CheckSum` (tag 10).
//! - [`decode_raw`] parses wire bytes back into a [`RawMessage`] and
//!   validates `BodyLength` and `CheckSum`.

use std::collections::BTreeMap;

use crate::error::FixError;
use crate::tag;

/// SOH (`0x01`) — the FIX field separator.
///
/// Chosen because it is non-printable and forbidden in field values. For
/// human-readable display, replace it with `|` or `^`.
pub const SOH: u8 = 0x01;

/// Decoded "raw" FIX message: an ordered `tag → value` map.
///
/// `BTreeMap` keeps the field iteration order deterministic for testing,
/// re-encoding, and readable logs. The wire ordering rules
/// (`BeginString` first, `CheckSum` last) are enforced by [`encode_raw`];
/// intermediate fields are emitted in ascending tag order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMessage {
    /// Tag-value field table.
    pub fields: BTreeMap<u32, String>,
}

impl RawMessage {
    /// Empty message.
    #[must_use]
    pub fn new() -> Self {
        Self {
            fields: BTreeMap::new(),
        }
    }

    /// Set a field.
    pub fn set(&mut self, tag: u32, value: impl Into<String>) -> &mut Self {
        self.fields.insert(tag, value.into());
        self
    }

    /// Get a field.
    #[must_use]
    pub fn get(&self, tag: u32) -> Option<&str> {
        self.fields.get(&tag).map(String::as_str)
    }

    /// Get a required field, or `Err(MissingTag)` if absent.
    pub fn require(&self, tag: u32) -> Result<&str, FixError> {
        self.get(tag).ok_or(FixError::MissingTag(tag))
    }
}

impl Default for RawMessage {
    fn default() -> Self {
        Self::new()
    }
}

/// Encode a `RawMessage` to FIX wire bytes.
///
/// `BodyLength` (tag 9) and `CheckSum` (tag 10) are filled in
/// automatically; callers must supply `BeginString` (tag 8) and
/// `MsgType` (tag 35).
///
/// # Errors
///
/// Returns `MissingTag` if tag 8 or tag 35 is absent.
pub fn encode_raw(msg: &RawMessage) -> Result<Vec<u8>, FixError> {
    let begin_string = msg.require(tag::BEGIN_STRING)?;
    let msg_type = msg.require(tag::MSG_TYPE)?;

    // 1. Build body: MsgType first, then remaining fields in tag order.
    let mut body = Vec::with_capacity(256);
    write_field(&mut body, tag::MSG_TYPE, msg_type);
    for (k, v) in &msg.fields {
        if *k == tag::BEGIN_STRING
            || *k == tag::BODY_LENGTH
            || *k == tag::MSG_TYPE
            || *k == tag::CHECKSUM
        {
            continue;
        }
        write_field(&mut body, *k, v);
    }

    // 2. Prepend BeginString + BodyLength.
    let mut out = Vec::with_capacity(body.len() + 32);
    write_field(&mut out, tag::BEGIN_STRING, begin_string);
    write_field(&mut out, tag::BODY_LENGTH, &body.len().to_string());
    out.extend_from_slice(&body);

    // 3. CheckSum = sum(all bytes so far) mod 256.
    let csum = checksum(&out);
    let csum_str = format!("{csum:03}");
    write_field(&mut out, tag::CHECKSUM, &csum_str);

    Ok(out)
}

fn write_field(out: &mut Vec<u8>, tag: u32, value: &str) {
    out.extend_from_slice(tag.to_string().as_bytes());
    out.push(b'=');
    out.extend_from_slice(value.as_bytes());
    out.push(SOH);
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().copied().fold(0u32, |a, b| a + u32::from(b)) as u8
}

/// Decode wire bytes into a [`RawMessage`].
///
/// Validates that the input starts with `8=`, is SOH-terminated, and that
/// the encoded `BodyLength` and `CheckSum` match the computed values.
pub fn decode_raw(bytes: &[u8]) -> Result<RawMessage, FixError> {
    // Minimum skeleton: `8=X⌷9=Y⌷35=Z⌷10=NNN⌷`.
    if bytes.len() < 20 || !bytes.starts_with(b"8=") {
        return Err(FixError::Malformed("must start with 8=".into()));
    }

    if bytes.last().copied() != Some(SOH) {
        return Err(FixError::Malformed("message not terminated by SOH".into()));
    }

    // Split on SOH; each chunk is a `tag=value`.
    let mut msg = RawMessage::new();
    for chunk in bytes.split(|b| *b == SOH) {
        if chunk.is_empty() {
            continue;
        }
        let eq_pos = chunk
            .iter()
            .position(|b| *b == b'=')
            .ok_or_else(|| FixError::Malformed("field missing '='".into()))?;
        let tag_bytes = &chunk[..eq_pos];
        let val_bytes = &chunk[eq_pos + 1..];

        let tag_str = std::str::from_utf8(tag_bytes)
            .map_err(|_| FixError::Malformed("non-utf8 tag".into()))?;
        let tag: u32 = tag_str
            .parse()
            .map_err(|_| FixError::Malformed(format!("bad tag: {tag_str}")))?;
        let value = std::str::from_utf8(val_bytes)
            .map_err(|_| FixError::Malformed("non-utf8 value".into()))?
            .to_string();
        msg.set(tag, value);
    }

    // Validate BodyLength.
    let stated_body_len: usize = msg
        .require(tag::BODY_LENGTH)?
        .parse()
        .map_err(|_| FixError::Malformed("bad BodyLength".into()))?;

    // Body spans from `35=` up to (not including) `10=`.
    let body_start = find_field_start(bytes, tag::MSG_TYPE)
        .ok_or(FixError::MissingTag(tag::MSG_TYPE))?;
    let checksum_field_start = find_field_start(bytes, tag::CHECKSUM)
        .ok_or(FixError::MissingTag(tag::CHECKSUM))?;
    let body_actual = checksum_field_start - body_start;
    if body_actual != stated_body_len {
        return Err(FixError::BadBodyLength {
            expected: body_actual,
            got: stated_body_len,
        });
    }

    // Validate CheckSum across all bytes up to the start of the `10=` field.
    let stated_csum: u8 = msg
        .require(tag::CHECKSUM)?
        .parse()
        .map_err(|_| FixError::Malformed("bad CheckSum".into()))?;
    let actual_csum = checksum(&bytes[..checksum_field_start]);
    if stated_csum != actual_csum {
        return Err(FixError::BadChecksum {
            expected: actual_csum,
            got: stated_csum,
        });
    }

    Ok(msg)
}

/// Find the byte offset of `tag=` appearing at the start of a field
/// (i.e. right after a SOH or at offset 0).
fn find_field_start(bytes: &[u8], tag: u32) -> Option<usize> {
    let needle = format!("{tag}=");
    let needle = needle.as_bytes();
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        let is_start = i == 0 || bytes[i - 1] == SOH;
        if is_start && bytes[i..i + needle.len()] == *needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_msg() -> RawMessage {
        let mut m = RawMessage::new();
        m.set(tag::BEGIN_STRING, "FIX.4.4")
            .set(tag::MSG_TYPE, tag::MSG_NEW_ORDER_SINGLE)
            .set(tag::SENDER_COMP_ID, "CLIENT")
            .set(tag::TARGET_COMP_ID, "ATLAS")
            .set(tag::MSG_SEQ_NUM, "1")
            .set(tag::SENDING_TIME, "20240101-12:00:00.000")
            .set(tag::CL_ORD_ID, "abc")
            .set(tag::SYMBOL, "BTC-USD")
            .set(tag::SIDE, "1")
            .set(tag::ORDER_QTY, "10")
            .set(tag::ORD_TYPE, "2")
            .set(tag::PRICE, "50000.00")
            .set(tag::TIME_IN_FORCE, "1");
        m
    }

    #[test]
    fn encode_decode_roundtrip() {
        let m = build_msg();
        let bytes = encode_raw(&m).unwrap();
        assert!(bytes.starts_with(b"8=FIX.4.4"));
        assert_eq!(bytes.last().copied(), Some(SOH));

        let back = decode_raw(&bytes).unwrap();
        // BodyLength + Checksum auto-populated.
        assert!(back.get(tag::BODY_LENGTH).is_some());
        assert!(back.get(tag::CHECKSUM).is_some());

        // Business fields preserved.
        assert_eq!(back.get(tag::CL_ORD_ID), Some("abc"));
        assert_eq!(back.get(tag::SYMBOL), Some("BTC-USD"));
        assert_eq!(back.get(tag::PRICE), Some("50000.00"));
    }

    #[test]
    fn checksum_validation() {
        let mut bytes = encode_raw(&build_msg()).unwrap();
        // Mutate the last checksum byte.
        let pos = find_field_start(&bytes, tag::CHECKSUM).unwrap();
        // bytes[pos..] = "10=NNN\x01"
        bytes[pos + 3] ^= 0x01;
        let r = decode_raw(&bytes);
        assert!(matches!(r, Err(FixError::BadChecksum { .. })));
    }

    #[test]
    fn missing_begin_string() {
        let mut m = RawMessage::new();
        m.set(tag::MSG_TYPE, "D");
        assert!(matches!(encode_raw(&m), Err(FixError::MissingTag(_))));
    }

    #[test]
    fn decode_rejects_truncated() {
        let r = decode_raw(b"8=FIX.4.4");
        assert!(r.is_err());
    }

    #[test]
    fn body_length_mismatch_detected() {
        // Construct a message with a deliberately wrong BodyLength.
        let mut m = build_msg();
        let mut bytes = encode_raw(&m).unwrap();
        let pos = find_field_start(&bytes, tag::BODY_LENGTH).unwrap();
        let _ = &mut m; // unused

        // Replace the BodyLength value with "999".
        let val_start = pos + b"9=".len();
        let soh_at = val_start
            + bytes[val_start..]
                .iter()
                .position(|b| *b == SOH)
                .unwrap();
        let new_val = b"999";
        let mut new_bytes = Vec::new();
        new_bytes.extend_from_slice(&bytes[..val_start]);
        new_bytes.extend_from_slice(new_val);
        new_bytes.extend_from_slice(&bytes[soh_at..]);
        bytes = new_bytes;

        let r = decode_raw(&bytes);
        // BodyLength is now wrong (which also invalidates the checksum).
        assert!(matches!(
            r,
            Err(FixError::BadBodyLength { .. }) | Err(FixError::BadChecksum { .. })
        ));
    }
}
