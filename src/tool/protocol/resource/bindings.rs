use super::selector::{fields, Field};
use crate::{
    common::helpers::error::{Error, Result},
    tool::{
        contracts::{Request, Response},
        trace::Call,
    },
};
use base64::{engine::general_purpose::STANDARD, Engine};
use futures::TryStreamExt;
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Bindings(HashMap<(&'static str, String), String>);

fn invalid() -> Error {
    Error::Invalid("invalid E2B Connect envelope".into())
}
fn media(request: &Request) -> &str {
    request
        .headers
        .get("content-type")
        .map_or("", String::as_str)
}
fn frames(body: &[u8]) -> Result<Vec<(u8, &[u8])>> {
    let mut input = body;
    let mut out = Vec::new();
    while !input.is_empty() {
        let (header, rest) = input.split_at_checked(5).ok_or_else(invalid)?;
        let size = u32::from_be_bytes(header[1..5].try_into().unwrap()) as usize;
        let (msg, tail) = rest.split_at_checked(size).ok_or_else(invalid)?;
        out.push((header[0], msg));
        input = tail;
    }
    Ok(out)
}
impl Bindings {
    pub fn request(&self, call: &Call) -> Result<Request> {
        let mut request = call.request.clone();
        let Some(field) = fields(&request.path).0 else {
            return Ok(request);
        };
        let body = STANDARD.decode(&request.body).map_err(|_| invalid())?;
        let json = media(&request).contains("json");
        let replace = |bytes: &[u8]| -> Result<Vec<u8>> {
            let (id, _) = field.visit(bytes, json, None)?;
            let Some(id) = id else {
                return Ok(bytes.to_vec());
            };
            let new = self.0.get(&(field.kind, id)).ok_or_else(|| {
                Error::Invalid("tool request refers to an unbound sandbox resource".into())
            })?;
            Ok(field.visit(bytes, json, Some(new))?.1)
        };
        let rebound = if media(&request).contains("connect+") {
            let mut out = Vec::new();
            for (flag, msg) in frames(&body)? {
                if flag != 0 {
                    return Err(Error::Unsupported(
                        "compressed resource-bearing Connect input".into(),
                    ));
                }
                let msg = replace(msg)?;
                out.push(flag);
                out.extend_from_slice(&(msg.len() as u32).to_be_bytes());
                out.extend(msg);
            }
            out
        } else {
            replace(&body)?
        };
        request.body = STANDARD.encode(rebound);
        Ok(request)
    }

    pub async fn bind(&mut self, call: &Call, response: &mut Response) -> Result<()> {
        let Some(field) = fields(&call.request.path).1 else {
            return Ok(());
        };
        if call.status >= 400 || response.status >= 400 {
            return Ok(());
        }
        let content = media(&call.request);
        let streaming = content.contains("connect+");
        let json = content.contains("json");
        let mut recorded = Vec::new();
        let mut original = None;
        for chunk in &call.chunks {
            recorded.extend(STANDARD.decode(&chunk.data).map_err(|_| invalid())?);
            if streaming {
                original = first_resource(&recorded, field, json)?;
                if original.is_some() {
                    break;
                }
            }
        }
        if !streaming {
            original = field.visit(&recorded, json, None)?.0;
        }
        let Some(original) = original else {
            return Ok(());
        };
        let mut live = Vec::new();
        while let Some(bytes) = response.stream.try_next().await? {
            live.extend(bytes);
            if streaming {
                if let Some(id) = first_resource(&live, field, json)? {
                    self.0.insert((field.kind, original), id);
                    return Ok(());
                }
            }
        }
        if !streaming {
            if let Some(id) = field.visit(&live, json, None)?.0 {
                self.0.insert((field.kind, original), id);
                return Ok(());
            }
        }
        Err(Error::Provider(
            "sandbox did not return a resource ID".into(),
        ))
    }
}

fn first_resource(bytes: &[u8], field: Field, json: bool) -> Result<Option<String>> {
    let mut input = bytes;
    while input.len() >= 5 {
        let size = u32::from_be_bytes(input[1..5].try_into().unwrap()) as usize;
        let Some((msg, rest)) = input[5..].split_at_checked(size) else {
            break;
        };
        match input[0] {
            0 => {
                if let Some(id) = field.visit(msg, json, None)?.0 {
                    return Ok(Some(id));
                }
            }
            2 => return Ok(None),
            _ => {
                return Err(Error::Unsupported(
                    "compressed Connect resource event".into(),
                ))
            }
        }
        input = rest;
    }
    Ok(None)
}
