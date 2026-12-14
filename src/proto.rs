//! The bit of protobuf and base64 the status switch needs, to read and write
//! the account's settings. Nothing here calls the host, so it's unit tested.

/// Protobuf the plugin can't read: cut short, or with a wire type Discord's
/// settings don't use (groups).
pub struct BadProto;

/// The last length-delimited field `number` of protobuf `proto`, if it has
/// one. Mirrors the SDK's private reader behind `UserSettings`, which doesn't
/// expose the status yet.
fn proto_bytes(mut proto: &[u8], number: u64) -> Result<Option<&[u8]>, BadProto> {
   fn varint(proto: &mut &[u8]) -> Result<u64, BadProto> {
      let mut value = 0u64;
      for shift in (0..64).step_by(7) {
         let (&byte, rest) = proto.split_first().ok_or(BadProto)?;
         *proto = rest;
         value |= u64::from(byte & 0x7F) << shift;
         if byte < 0x80 {
            return Ok(value);
         }
      }
      Err(BadProto)
   }
   let mut found = None;
   while !proto.is_empty() {
      let key = varint(&mut proto)?;
      match key & 7 {
         0 => {
            varint(&mut proto)?;
         },
         1 => proto = proto.get(8..).ok_or(BadProto)?,
         5 => proto = proto.get(4..).ok_or(BadProto)?,
         2 => {
            let len = usize::try_from(varint(&mut proto)?).map_err(|_| BadProto)?;
            let (bytes, rest) = proto.split_at_checked(len).ok_or(BadProto)?;
            proto = rest;
            if key >> 3 == number {
               found = Some(bytes);
            }
         },
         _ => return Err(BadProto),
      }
   }
   Ok(found)
}

/// The field at `path` (field numbers, outermost first) of protobuf `proto`,
/// each an embedded message of the one before.
pub fn proto_path<'a>(proto: &'a [u8], path: &[u64]) -> Result<Option<&'a [u8]>, BadProto> {
   let mut at = Some(proto);
   for &number in path {
      match at {
         Some(inner) => at = proto_bytes(inner, number)?,
         None => break,
      }
   }
   Ok(at)
}

/// Writes `value` as a protobuf varint: 7 bits a byte, low bits first.
fn push_varint(out: &mut Vec<u8>, mut value: u64) {
   while value >= 0x80 {
      out.push(u8::try_from(value & 0x7F).unwrap_or(0) | 0x80);
      value >>= 7;
   }
   out.push(u8::try_from(value).unwrap_or(0));
}

/// A length-delimited field `number` holding `inner`: key and length as
/// varints, then the bytes.
fn length_delimited(number: u32, inner: &[u8]) -> Vec<u8> {
   let mut out = Vec::with_capacity(inner.len() + 8);
   // Wire type 2: length-delimited.
   push_varint(&mut out, (u64::from(number) << 3) | 2);
   push_varint(&mut out, inner.len() as u64);
   out.extend_from_slice(inner);
   out
}

/// The settings that set the status to `status`: status (11) → status (1) →
/// value (1), where [`proto_path`] reads it back from.
pub fn status_setting(status: &str) -> Vec<u8> {
   length_delimited(
      11,
      &length_delimited(1, &length_delimited(1, status.as_bytes())),
   )
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn to_base64(bytes: &[u8]) -> String {
   let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
   for chunk in bytes.chunks(3) {
      let n = chunk
         .iter()
         .enumerate()
         .fold(0u32, |n, (at, &byte)| n | u32::from(byte) << (16 - 8 * at));
      for at in 0..4 {
         out.push(if at <= chunk.len() {
            char::from(BASE64[(n >> (18 - 6 * at)) as usize & 63])
         } else {
            '='
         });
      }
   }
   out
}

pub fn from_base64(text: &str) -> Option<Vec<u8>> {
   let mut out = Vec::with_capacity(text.len() / 4 * 3);
   let (mut n, mut bits) = (0u32, 0u32);
   for byte in text
      .bytes()
      .filter(|byte| !byte.is_ascii_whitespace() && *byte != b'=')
   {
      let digit = BASE64.iter().position(|&c| c == byte)?;
      n = (n << 6) | u32::try_from(digit).ok()?;
      bits += 6;
      if bits >= 8 {
         bits -= 8;
         out.push(u8::try_from((n >> bits) & 0xFF).ok()?);
      }
   }
   Some(out)
}

#[cfg(test)]
mod tests {
   use super::*;

   const STATUS: [u64; 3] = [11, 1, 1];

   #[test]
   fn status_round_trips() {
      for status in ["online", "idle", "dnd", "invisible"] {
         let proto = status_setting(status);
         assert_eq!(
            proto_path(&proto, &STATUS).ok().flatten(),
            Some(status.as_bytes())
         );
      }
   }

   #[test]
   fn other_fields_are_skipped() {
      // A varint (1: 150), a fixed64 (2), a fixed32 (3), then the status.
      let mut proto = vec![0x08, 0x96, 0x01];
      proto.extend([0x11, 1, 2, 3, 4, 5, 6, 7, 8]);
      proto.extend([0x1D, 1, 2, 3, 4]);
      proto.extend(status_setting("dnd"));
      assert_eq!(
         proto_path(&proto, &STATUS).ok().flatten(),
         Some(&b"dnd"[..])
      );
   }

   #[test]
   fn last_field_wins() {
      let mut proto = status_setting("idle");
      proto.extend(status_setting("dnd"));
      assert_eq!(
         proto_path(&proto, &STATUS).ok().flatten(),
         Some(&b"dnd"[..])
      );
   }

   #[test]
   fn absent_field_is_none() {
      assert!(matches!(proto_path(&[], &STATUS), Ok(None)));
      // Only field 2 at the top.
      let proto = length_delimited(2, b"x");
      assert!(matches!(proto_path(&proto, &STATUS), Ok(None)));
      // Field 11 there, but nothing inside it.
      let proto = length_delimited(11, &[]);
      assert!(matches!(proto_path(&proto, &STATUS), Ok(None)));
   }

   #[test]
   fn bad_protobuf_is_an_error() {
      let proto = status_setting("idle");
      // Cut short inside the value.
      assert!(proto_path(&proto[..proto.len() - 1], &STATUS).is_err());
      // A varint that never ends.
      assert!(proto_bytes(&[0x08, 0x80], 1).is_err());
      // Fixed-size fields cut short.
      assert!(proto_bytes(&[0x11, 1, 2], 1).is_err());
      assert!(proto_bytes(&[0x1D, 1], 1).is_err());
      // Groups (wire types 3 and 4) aren't read.
      assert!(proto_bytes(&[0x0B], 1).is_err());
      assert!(proto_bytes(&[0x0C], 1).is_err());
   }

   #[test]
   fn long_lengths_take_several_bytes() {
      let inner = vec![b'a'; 300];
      let proto = length_delimited(1, &inner);
      // 300 is 0b10_0101100: 0xAC, then 0x02.
      assert_eq!(proto[..3], [0x0A, 0xAC, 0x02]);
      assert_eq!(proto.len(), 3 + 300);
      assert_eq!(proto_bytes(&proto, 1).ok().flatten(), Some(&inner[..]));
      let short = length_delimited(1, &[b'a'; 127]);
      assert_eq!(short[..2], [0x0A, 0x7F]);
   }

   #[test]
   fn big_field_numbers_take_several_key_bytes() {
      // 15 is the last one-byte key; 16's key is 130, two varint bytes.
      assert_eq!(length_delimited(15, b"x")[..2], [0x7A, 1]);
      let proto = length_delimited(16, b"x");
      assert_eq!(proto, [0x82, 0x01, 1, b'x']);
      assert_eq!(proto_bytes(&proto, 16).ok().flatten(), Some(&b"x"[..]));
      let proto = length_delimited(300, b"yz");
      assert_eq!(proto_bytes(&proto, 300).ok().flatten(), Some(&b"yz"[..]));
   }

   #[test]
   fn base64_matches_rfc_4648() {
      let vectors = [
         ("", ""),
         ("f", "Zg=="),
         ("fo", "Zm8="),
         ("foo", "Zm9v"),
         ("foob", "Zm9vYg=="),
         ("fooba", "Zm9vYmE="),
         ("foobar", "Zm9vYmFy"),
      ];
      for (plain, encoded) in vectors {
         assert_eq!(to_base64(plain.as_bytes()), encoded);
         assert_eq!(from_base64(encoded).as_deref(), Some(plain.as_bytes()));
      }
   }

   #[test]
   fn base64_round_trips_every_byte() {
      let bytes = (0..=255).collect::<Vec<u8>>();
      let encoded = to_base64(&bytes);
      assert!(encoded.contains('+') && encoded.contains('/'));
      assert_eq!(from_base64(&encoded), Some(bytes));
   }

   #[test]
   fn base64_skips_whitespace_and_padding() {
      assert_eq!(
         from_base64(" Zm9v\nYmE=\r\n").as_deref(),
         Some(&b"fooba"[..])
      );
      assert_eq!(from_base64("Zg").as_deref(), Some(&b"f"[..]));
   }

   #[test]
   fn base64_refuses_other_characters() {
      assert_eq!(from_base64("Zm9v!"), None);
      assert_eq!(from_base64("Zm-v"), None);
   }
}
