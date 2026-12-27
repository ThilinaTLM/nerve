//! `image.info` and `image.save`: the host side of the prelude's `image(handle)` chain.

use super::artifacts::{self, parse_handle};
use super::{Call, direct, failed, invalid, prepared};
use crate::quick::{NestedCheck, PreparedCall, SdkError};
use nerve_media::image::{Crop, Fit, Format, Resize, Transform};
use serde_json::{Map, Value, json};

fn number(value: &Value, key: &str) -> Option<u32> {
    value.get(key)?.as_f64().map(|n| n as u32)
}

fn parse_ops(ops: &Map<String, Value>) -> Result<Transform, SdkError> {
    let present = |key| ops.get(key).filter(|v| !v.is_null());
    let crop = present("crop")
        .map(|c| {
            let field = |key| number(c, key).ok_or_else(|| failed(format!("Invalid crop {key}")));
            Ok::<_, SdkError>(Crop {
                left: field("left")?,
                top: field("top")?,
                width: field("width")?,
                height: field("height")?,
            })
        })
        .transpose()?;
    let resize = present("resize")
        .map(|r| {
            let fit = match r.get("fit").and_then(Value::as_str) {
                Some(name) => Fit::parse(name).map_err(failed)?,
                None => Fit::Inside,
            };
            Ok::<_, SdkError>(Resize {
                width: number(r, "width"),
                height: number(r, "height"),
                fit,
            })
        })
        .transpose()?;
    let format = present("format")
        .and_then(Value::as_str)
        .map(|name| Format::parse(name).map_err(failed))
        .transpose()?;
    let quality = present("quality")
        .and_then(Value::as_f64)
        .map(|q| u8::try_from(q as u32).map_err(|_| failed("Invalid quality")))
        .transpose()?;
    Ok(Transform {
        crop,
        resize,
        format,
        quality,
    })
}

/// The `ops` object and the check of the file they read.
fn parse(call: &Call) -> Result<(Map<String, Value>, Vec<NestedCheck>), SdkError> {
    let ops = match call.options.get("ops") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(ops)) => ops.clone(),
        Some(_) => return Err(invalid("ops must be an object.")),
    };
    let file = parse_handle(call.options.get("file"), &call.env)?;
    // Workspace reads are checked as the direct `read` tool; artifacts are our own.
    let checks = match file.artifact {
        Some(_) => Vec::new(),
        None => {
            let path = file.path.to_string_lossy().into_owned();
            vec![direct("read", json!({ "path": path }), path.clone())]
        }
    };
    Ok((ops, checks))
}

fn resource(call: &Call) -> String {
    call.options
        .get("file")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

pub(super) fn info(call: Call) -> Result<PreparedCall, SdkError> {
    let (ops, checks) = parse(&call)?;
    let resource = resource(&call);
    Ok(prepared(
        checks,
        resource,
        Box::pin(async move {
            let file = parse_handle(call.options.get("file"), &call.env)?;
            let bytes = artifacts::read_ref(&file).await?;
            let length = bytes.len();
            if ops.is_empty() {
                let info = nerve_media::image::info(bytes).await.map_err(failed)?;
                return Ok(json!({
                    "format": info.format.name(),
                    "width": info.width,
                    "height": info.height,
                    "bytes": length,
                }));
            }
            let out = nerve_media::image::transform(bytes, parse_ops(&ops)?)
                .await
                .map_err(failed)?;
            Ok(json!({
                "format": out.format.name(),
                "width": out.width,
                "height": out.height,
                "bytes": out.data.len(),
            }))
        }),
    ))
}

pub(super) fn save(call: Call) -> Result<PreparedCall, SdkError> {
    let (ops, checks) = parse(&call)?;
    let resource = resource(&call);
    Ok(prepared(
        checks,
        resource,
        Box::pin(async move {
            let Some(name) = call
                .options
                .get("name")
                .and_then(Value::as_str)
                .filter(|n| !n.is_empty())
            else {
                return Err(failed(
                    "save(name) needs an artifact name such as 'chart.png'.",
                ));
            };
            let file = parse_handle(call.options.get("file"), &call.env)?;
            let bytes = artifacts::read_ref(&file).await?;
            let out = nerve_media::image::transform(bytes, parse_ops(&ops)?)
                .await
                .map_err(failed)?;
            let bare = artifacts::name_of(Some(&name.into()))?;
            let file_name = if std::path::Path::new(&bare).extension().is_some() {
                bare
            } else {
                let extension = if out.format.name() == "jpeg" {
                    "jpg"
                } else {
                    "png"
                };
                format!("{bare}.{extension}")
            };
            Ok(artifacts::write(&call.env, &file_name, &out.data)
                .await?
                .into())
        }),
    ))
}
