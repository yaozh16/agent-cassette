//! Read or replace one scalar without dropping other protobuf fields.
use crate::common::helpers::error::{Error, Result};
use prost::encoding::{
    decode_key, decode_varint, encode_key, encode_varint, skip_field, DecodeContext, WireType,
};

fn invalid(_: prost::DecodeError) -> Error {
    Error::Invalid("invalid protobuf resource selector".into())
}

pub(super) fn visit(
    message: &[u8],
    path: &[u32],
    replacement: Option<&str>,
    value: &mut Option<String>,
) -> Result<Vec<u8>> {
    let mut input = message;
    let mut out = Vec::with_capacity(message.len());
    while !input.is_empty() {
        let start = input;
        let (tag, wire) = decode_key(&mut input).map_err(invalid)?;
        if tag != path[0] {
            skip_field(wire, tag, &mut input, DecodeContext::default()).map_err(invalid)?;
            out.extend_from_slice(&start[..start.len() - input.len()]);
            continue;
        }
        encode_key(tag, wire, &mut out);
        match wire {
            WireType::LengthDelimited => {
                let len = decode_varint(&mut input).map_err(invalid)?;
                let (field, rest) = input
                    .split_at_checked(usize::try_from(len).unwrap_or(usize::MAX))
                    .ok_or_else(|| Error::Invalid("truncated protobuf resource".into()))?;
                input = rest;
                let bytes = if path.len() == 1 {
                    let old = std::str::from_utf8(field)
                        .map_err(|_| Error::Invalid("invalid watcher ID".into()))?;
                    *value = Some(old.to_owned());
                    replacement.unwrap_or(old).as_bytes().to_owned()
                } else {
                    visit(field, &path[1..], replacement, value)?
                };
                encode_varint(bytes.len() as u64, &mut out);
                out.extend(bytes);
            }
            WireType::Varint if path.len() == 1 => {
                let old = decode_varint(&mut input).map_err(invalid)?;
                *value = Some(old.to_string());
                let new = replacement
                    .map(str::parse::<u32>)
                    .transpose()
                    .map_err(|_| Error::Invalid("invalid process ID".into()))?;
                encode_varint(new.map_or(old, u64::from), &mut out);
            }
            _ => return Err(Error::Invalid("unexpected protobuf resource field".into())),
        }
    }
    Ok(out)
}
