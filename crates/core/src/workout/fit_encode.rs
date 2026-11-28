//! Minimal FIT binary encoder (header, definition/data records, CRC).
//!
//! Internal helper for [`super::write`], following Garmin's "Encoding Workout
//! Files" cookbook. Only the small subset of the protocol needed to emit a
//! structured workout (`file_id` + `workout` + `workout_step` messages) is
//! implemented.
//!
//! The encoder is deliberately platform-agnostic: it allocates a `Vec<u8>`
//! and performs no I/O, time, threading or randomness.

/// FIT base type identifiers (the low byte of a field definition's base type).
/// Only the handful we emit are listed here.
pub mod base_type {
    /// 8-bit enum (`0x00`).
    pub const ENUM: u8 = 0x00;
    /// Unsigned 16-bit (`0x84`).
    pub const UINT16: u8 = 0x84;
    /// Unsigned 32-bit (`0x86`).
    pub const UINT32: u8 = 0x86;
    /// Unsigned 32-bit, `0` invalid (`0x8C`). Used for `serial_number`.
    pub const UINT32Z: u8 = 0x8C;
    /// UTF-8 string (`0x07`).
    pub const STRING: u8 = 0x07;
}

/// A single field within a message definition / data record.
#[derive(Debug, Clone)]
pub enum FieldValue {
    Enum(u8),
    UInt16(u16),
    UInt32(u32),
    UInt32z(u32),
    /// A fixed-width, NUL-terminated UTF-8 string field.
    String {
        text: String,
        /// Total field size in bytes (includes the trailing NUL).
        size: u8,
    },
}

impl FieldValue {
    /// FIT base type byte for this value.
    fn base_type(&self) -> u8 {
        match self {
            FieldValue::Enum(_) => base_type::ENUM,
            FieldValue::UInt16(_) => base_type::UINT16,
            FieldValue::UInt32(_) => base_type::UINT32,
            FieldValue::UInt32z(_) => base_type::UINT32Z,
            FieldValue::String { .. } => base_type::STRING,
        }
    }

    /// Size in bytes this field occupies in the data record.
    fn size(&self) -> u8 {
        match self {
            FieldValue::Enum(_) => 1,
            FieldValue::UInt16(_) => 2,
            FieldValue::UInt32(_) | FieldValue::UInt32z(_) => 4,
            FieldValue::String { size, .. } => *size,
        }
    }

    /// Append the little-endian byte representation to `out`.
    fn encode_value(&self, out: &mut Vec<u8>) {
        match self {
            FieldValue::Enum(v) => out.push(*v),
            FieldValue::UInt16(v) => out.extend_from_slice(&v.to_le_bytes()),
            FieldValue::UInt32(v) | FieldValue::UInt32z(v) => {
                out.extend_from_slice(&v.to_le_bytes())
            }
            FieldValue::String { text, size } => {
                let bytes = text.as_bytes();
                let size = *size as usize;
                // Copy at most size-1 bytes, leaving room for at least one NUL,
                // then pad with NULs to the fixed field width.
                let mut copy = bytes.len().min(size.saturating_sub(1));
                // Never cut inside a multi-byte UTF-8 character.
                while !text.is_char_boundary(copy) {
                    copy -= 1;
                }
                out.extend_from_slice(&bytes[..copy]);
                for _ in copy..size {
                    out.push(0);
                }
            }
        }
    }
}

/// A field paired with its FIT field definition number.
#[derive(Debug, Clone)]
pub struct Field {
    pub def_num: u8,
    pub value: FieldValue,
}

impl Field {
    pub fn new(def_num: u8, value: FieldValue) -> Self {
        Self { def_num, value }
    }
}

/// A FIT data message together with the global message number it belongs to.
#[derive(Debug, Clone)]
pub struct Message {
    pub global_num: u16,
    pub fields: Vec<Field>,
}

impl Message {
    pub fn new(global_num: u16, fields: Vec<Field>) -> Self {
        Self { global_num, fields }
    }
}

/// Local message type used for every record. Because each data message is
/// preceded by its own definition message, reusing a single local type is fine.
const LOCAL_MESG_TYPE: u8 = 0;
/// Record header bit marking a definition message.
const DEFINITION_HEADER: u8 = 0x40;

/// Encode a sequence of messages into a complete FIT file (header + records +
/// CRC). Each message is emitted as a definition record immediately followed by
/// its data record.
pub fn encode_fit(messages: &[Message]) -> Vec<u8> {
    let mut body = Vec::new();

    for msg in messages {
        // --- Definition message ---
        body.push(DEFINITION_HEADER | LOCAL_MESG_TYPE);
        body.push(0); // reserved
        body.push(0); // architecture: little-endian
        body.extend_from_slice(&msg.global_num.to_le_bytes());
        body.push(msg.fields.len() as u8);
        for field in &msg.fields {
            body.push(field.def_num);
            body.push(field.value.size());
            body.push(field.value.base_type());
        }

        // --- Data message ---
        body.push(LOCAL_MESG_TYPE);
        for field in &msg.fields {
            field.value.encode_value(&mut body);
        }
    }

    assemble_file(&body)
}

/// Wrap an already-encoded record `body` in the 14-byte FIT header and trailing
/// CRC.
fn assemble_file(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(14 + body.len() + 2);

    // 14-byte header.
    out.push(14); // header size
    out.push(0x20); // protocol version 2.0
    out.extend_from_slice(&2196u16.to_le_bytes()); // profile version (21.96)
    out.extend_from_slice(&(body.len() as u32).to_le_bytes()); // data size
    out.extend_from_slice(b".FIT"); // data type signature
    let header_crc = crc16(&out[..12]);
    out.extend_from_slice(&header_crc.to_le_bytes());

    // Records.
    out.extend_from_slice(body);

    // File CRC over header + records.
    let file_crc = crc16(&out);
    out.extend_from_slice(&file_crc.to_le_bytes());

    out
}

/// FIT CRC-16 (ANT/Garmin variant) using the 16-entry nibble lookup table.
pub fn crc16(data: &[u8]) -> u16 {
    const TABLE: [u16; 16] = [
        0x0000, 0xCC01, 0xD801, 0x1400, 0xF001, 0x3C00, 0x2800, 0xE401, 0xA001, 0x6C00, 0x7800,
        0xB401, 0x5000, 0x9C01, 0x8801, 0x4400,
    ];

    let mut crc: u16 = 0;
    for &byte in data {
        // Low nibble.
        let tmp = TABLE[(crc & 0x0F) as usize];
        crc = (crc >> 4) & 0x0FFF;
        crc ^= tmp ^ TABLE[(byte & 0x0F) as usize];
        // High nibble.
        let tmp = TABLE[(crc & 0x0F) as usize];
        crc = (crc >> 4) & 0x0FFF;
        crc ^= tmp ^ TABLE[((byte >> 4) & 0x0F) as usize];
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc16_of_known_input() {
        // "123456789" is the canonical CRC test vector; for the FIT CRC-16
        // variant (reflected, poly 0xA001, init 0x0000) the expected value is
        // 0xBB3D. This matches CRC-16/ARC, which the FIT CRC is equivalent to.
        assert_eq!(crc16(b"123456789"), 0xBB3D);
    }

    #[test]
    fn crc16_empty_is_zero() {
        assert_eq!(crc16(&[]), 0);
    }

    #[test]
    fn header_data_size_matches_body() {
        let msgs = [Message::new(0, vec![Field::new(0, FieldValue::Enum(5))])];
        let bytes = encode_fit(&msgs);
        let data_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        // total = 14 header + body + 2 crc
        assert_eq!(bytes.len() as u32, 14 + data_size + 2);
        assert_eq!(&bytes[8..12], b".FIT");
    }
}
