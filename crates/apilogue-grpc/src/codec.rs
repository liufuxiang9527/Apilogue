//! Dynamic protobuf wire <-> JSON conversion (PRO-06 / PRO-10).
//!
//! Uses the descriptors in [`GrpcSchema`] so messages can be edited as JSON
//! without code generation. Supports proto3 JSON mapping, maps, oneofs,
//! nested messages / enums, repeated packed & unpacked fields, `-bin`
//! metadata style bytes (base64) and the common well-known types
//! (`Timestamp`, `Duration`, wrappers, `Any`, `Struct` / `Value` /
//! `ListValue`, `FieldMask`).

use crate::proto::{FieldDescriptor, FieldKind, FieldLabel, GrpcSchema};
use crate::GrpcError;
use base64::Engine as _;
use serde_json::{Map, Number, Value};
use std::collections::HashMap;

pub type Result<T> = std::result::Result<T, GrpcError>;

const MAX_DEPTH: usize = 64;

fn err(msg: impl Into<String>) -> GrpcError {
    GrpcError::new(msg)
}

pub(crate) fn write_varint(buf: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        buf.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    buf.push(value as u8);
}

pub(crate) fn read_varint(bytes: &[u8], pos: &mut usize) -> Result<u64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        if *pos >= bytes.len() {
            return Err(err("protobuf 数据截断（varint）"));
        }
        let b = bytes[*pos];
        *pos += 1;
        result |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 70 {
            return Err(err("protobuf varint 溢出"));
        }
    }
}

fn write_tag(buf: &mut Vec<u8>, number: u32, wire: u8) {
    write_varint(buf, ((number as u64) << 3) | wire as u64);
}

fn wire_type(kind: &FieldKind) -> u8 {
    match kind {
        FieldKind::Double | FieldKind::Fixed64 | FieldKind::Sfixed64 => 1,
        FieldKind::Float | FieldKind::Fixed32 | FieldKind::Sfixed32 => 5,
        FieldKind::String | FieldKind::Bytes | FieldKind::Message(_) | FieldKind::Map(_, _) => 2,
        _ => 0,
    }
}

fn encode_zigzag32(v: i32) -> u64 {
    ((v << 1) ^ (v >> 31)) as u32 as u64
}
fn encode_zigzag64(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}
fn decode_zigzag32(v: u64) -> i32 {
    ((v >> 1) as u32 ^ (-((v & 1) as i32) as u32)) as i32
}
fn decode_zigzag64(v: u64) -> i64 {
    ((v >> 1) as i64) ^ (-((v & 1) as i64))
}

fn json_to_i64(value: &Value, field: &str) -> Result<i64> {
    match value {
        Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_u64().and_then(|v| i64::try_from(v).ok()))
            .ok_or_else(|| err(format!("字段 `{field}` 不是有效整数"))),
        Value::String(s) => s
            .trim()
            .parse::<i64>()
            .map_err(|_| err(format!("字段 `{field}` 不是有效整数：{s}"))),
        _ => Err(err(format!("字段 `{field}` 需要整数"))),
    }
}

fn json_to_u64(value: &Value, field: &str) -> Result<u64> {
    match value {
        Value::Number(n) => n
            .as_u64()
            .ok_or_else(|| err(format!("字段 `{field}` 需要无符号整数"))),
        Value::String(s) => s
            .trim()
            .parse::<u64>()
            .map_err(|_| err(format!("字段 `{field}` 不是有效无符号整数：{s}"))),
        _ => Err(err(format!("字段 `{field}` 需要无符号整数"))),
    }
}

fn json_to_f64(value: &Value, field: &str) -> Result<f64> {
    match value {
        Value::Number(n) => n
            .as_f64()
            .ok_or_else(|| err(format!("字段 `{field}` 不是有效数字"))),
        Value::String(s) => match s.trim() {
            "NaN" => Ok(f64::NAN),
            "Infinity" | "inf" => Ok(f64::INFINITY),
            "-Infinity" | "-inf" => Ok(f64::NEG_INFINITY),
            other => other
                .parse::<f64>()
                .map_err(|_| err(format!("字段 `{field}` 不是有效数字：{other}"))),
        },
        _ => Err(err(format!("字段 `{field}` 需要数字"))),
    }
}

fn json_to_bool(value: &Value, field: &str) -> Result<bool> {
    match value {
        Value::Bool(b) => Ok(*b),
        Value::String(s) if s == "true" => Ok(true),
        Value::String(s) if s == "false" => Ok(false),
        _ => Err(err(format!("字段 `{field}` 需要布尔值"))),
    }
}

fn json_to_bytes(value: &Value, field: &str) -> Result<Vec<u8>> {
    let Value::String(s) = value else {
        return Err(err(format!("字段 `{field}` 需要 Base64 字符串")));
    };
    let trimmed = s.trim();
    base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(trimmed))
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(trimmed))
        .map_err(|e| err(format!("字段 `{field}` Base64 解码失败：{e}")))
}

fn enum_number(schema: &GrpcSchema, enum_name: &str, value: &Value, field: &str) -> Result<i32> {
    match value {
        Value::String(s) => {
            let desc = schema
                .enum_type(enum_name)
                .ok_or_else(|| err(format!("未知枚举类型 `{enum_name}`")))?;
            desc.values
                .iter()
                .find(|(name, _)| name == s)
                .map(|(_, number)| *number)
                .ok_or_else(|| {
                    err(format!(
                        "枚举 `{enum_name}` 没有值 `{s}`（字段 `{field}`）"
                    ))
                })
        }
        Value::Number(n) => n
            .as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| err(format!("字段 `{field}` 枚举值无效"))),
        _ => Err(err(format!("字段 `{field}` 需要枚举名或整数"))),
    }
}

fn encode_scalar(schema: &GrpcSchema, kind: &FieldKind, field: &str, value: &Value, buf: &mut Vec<u8>) -> Result<()> {
    match kind {
        FieldKind::Double => buf.extend_from_slice(&json_to_f64(value, field)?.to_le_bytes()),
        FieldKind::Float => buf.extend_from_slice(&(json_to_f64(value, field)? as f32).to_le_bytes()),
        FieldKind::Int32 => write_varint(buf, json_to_i64(value, field)? as i32 as i64 as u64),
        FieldKind::Int64 => write_varint(buf, json_to_i64(value, field)? as u64),
        FieldKind::Uint32 => write_varint(buf, json_to_u64(value, field)? as u32 as u64),
        FieldKind::Uint64 => write_varint(buf, json_to_u64(value, field)?),
        FieldKind::Sint32 => write_varint(buf, encode_zigzag32(json_to_i64(value, field)? as i32)),
        FieldKind::Sint64 => write_varint(buf, encode_zigzag64(json_to_i64(value, field)?)),
        FieldKind::Fixed32 => buf.extend_from_slice(&(json_to_u64(value, field)? as u32).to_le_bytes()),
        FieldKind::Fixed64 => buf.extend_from_slice(&json_to_u64(value, field)?.to_le_bytes()),
        FieldKind::Sfixed32 => buf.extend_from_slice(&(json_to_i64(value, field)? as i32).to_le_bytes()),
        FieldKind::Sfixed64 => buf.extend_from_slice(&json_to_i64(value, field)?.to_le_bytes()),
        FieldKind::Bool => write_varint(buf, json_to_bool(value, field)? as u64),
        FieldKind::String => {
            let s = match value {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            write_varint(buf, s.len() as u64);
            buf.extend_from_slice(s.as_bytes());
        }
        FieldKind::Bytes => {
            let bytes = json_to_bytes(value, field)?;
            write_varint(buf, bytes.len() as u64);
            buf.extend_from_slice(&bytes);
        }
        FieldKind::Enum(enum_name) => {
            let number = enum_number(schema, enum_name, value, field)?;
            write_varint(buf, number as i64 as u64);
        }
        FieldKind::Message(_) | FieldKind::Map(_, _) => {
            return Err(err(format!("内部错误：`{field}` 不是标量")));
        }
    }
    Ok(())
}

fn encode_value_field(
    schema: &GrpcSchema,
    field: &FieldDescriptor,
    value: &Value,
    buf: &mut Vec<u8>,
    depth: usize,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(err("protobuf JSON 嵌套过深"));
    }
    match &field.kind {
        FieldKind::Message(message_type) => {
            let encoded = encode_message(schema, message_type, value, depth + 1)?;
            write_tag(buf, field.number, 2);
            write_varint(buf, encoded.len() as u64);
            buf.extend_from_slice(&encoded);
        }
        FieldKind::Map(key_kind, value_kind) => {
            let Value::Object(map) = value else {
                return Err(err(format!("字段 `{}` 需要 JSON 对象（map）", field.name)));
            };
            for (k, v) in map {
                let mut entry = Vec::new();
                // key = field 1
                let key_value = match key_kind.as_ref() {
                    FieldKind::Bool => Value::Bool(k == "true"),
                    FieldKind::String => Value::String(k.clone()),
                    _ => {
                        if let Ok(n) = k.parse::<i64>() {
                            Value::Number(Number::from(n))
                        } else {
                            return Err(err(format!("map 键 `{k}` 不是有效整数")));
                        }
                    }
                };
                let key_wire = wire_type(key_kind);
                write_tag(&mut entry, 1, key_wire);
                encode_scalar(
                    schema,
                    key_kind,
                    &field.name,
                    &key_value,
                    &mut entry,
                )?;
                // value = field 2
                if !matches!(v, Value::Null) {
                    if let FieldKind::Message(mt) = value_kind.as_ref() {
                        let encoded = encode_message(schema, mt, v, depth + 1)?;
                        write_tag(&mut entry, 2, 2);
                        write_varint(&mut entry, encoded.len() as u64);
                        entry.extend_from_slice(&encoded);
                    } else {
                        write_tag(&mut entry, 2, wire_type(value_kind));
                        encode_scalar(schema, value_kind, &field.name, v, &mut entry)?;
                    }
                }
                write_tag(buf, field.number, 2);
                write_varint(buf, entry.len() as u64);
                buf.extend_from_slice(&entry);
            }
        }
        _ => {
            write_tag(buf, field.number, wire_type(&field.kind));
            encode_scalar(schema, &field.kind, &field.name, value, buf)?;
        }
    }
    Ok(())
}

fn parse_timestamp(value: &Value, field: &str) -> Result<(i64, i32)> {
    match value {
        Value::Object(map) => {
            let seconds = map
                .get("seconds")
                .map(|v| json_to_i64(v, field))
                .transpose()?
                .unwrap_or(0);
            let nanos = map
                .get("nanos")
                .map(|v| json_to_i64(v, field))
                .transpose()?
                .unwrap_or(0) as i32;
            Ok((seconds, nanos))
        }
        Value::String(s) => parse_rfc3339(s, field),
        _ => Err(err(format!("字段 `{field}` 需要 RFC3339 时间字符串"))),
    }
}

fn parse_rfc3339(input: &str, field: &str) -> Result<(i64, i32)> {
    let s = input.trim();
    let (date, time_and_zone) = s
        .split_once('T')
        .or_else(|| s.split_once('t'))
        .or_else(|| s.split_once(' '))
        .ok_or_else(|| err(format!("字段 `{field}` 时间格式无效（需 RFC3339）：{s}")))?;
    let date_parts: Vec<&str> = date.split('-').collect();
    if date_parts.len() != 3 {
        return Err(err(format!("字段 `{field}` 日期格式无效：{s}")));
    }
    let year: i64 = date_parts[0].parse().map_err(|_| err("日期年份无效"))?;
    let month: u32 = date_parts[1].parse().map_err(|_| err("日期月份无效"))?;
    let day: u32 = date_parts[2].parse().map_err(|_| err("日期日无效"))?;
    let mut time_part = time_and_zone.to_string();
    let mut offset_seconds: i64 = 0;
    if let Some(rest) = time_part.strip_suffix('Z').or_else(|| time_part.strip_suffix('z')) {
        time_part = rest.to_string();
    } else if let Some(pos) = time_part.rfind(['+', '-']) {
        let sign = if &time_part[pos..pos + 1] == "-" { -1 } else { 1 };
        let zone = &time_part[pos + 1..];
        let (zh, zm) = zone.split_once(':').unwrap_or((zone, "0"));
        let zh: i64 = zh.parse().map_err(|_| err("时区小时无效"))?;
        let zm: i64 = zm.parse().map_err(|_| err("时区分钟无效"))?;
        offset_seconds = sign * (zh * 3600 + zm * 60);
        time_part.truncate(pos);
    }
    let (hms, frac) = time_part.split_once('.').unwrap_or((&time_part, ""));
    let hms_parts: Vec<&str> = hms.split(':').collect();
    if hms_parts.len() < 2 {
        return Err(err(format!("字段 `{field}` 时间缺少时分：{s}")));
    }
    let hour: i64 = hms_parts[0].parse().map_err(|_| err("小时无效"))?;
    let minute: i64 = hms_parts[1].parse().map_err(|_| err("分钟无效"))?;
    let second: i64 = hms_parts
        .get(2)
        .copied()
        .unwrap_or("0")
        .parse()
        .map_err(|_| err("秒无效"))?;
    let mut nanos = 0i32;
    if !frac.is_empty() {
        let digits: String = frac.chars().take(9).collect();
        let padded = format!("{digits:0<9}");
        nanos = padded.parse().map_err(|_| err("小数秒无效"))?;
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return Err(err(format!("字段 `{field}` 时间超出范围：{s}")));
    }
    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset_seconds;
    Ok((seconds, nanos))
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn format_timestamp(seconds: i64, nanos: i32) -> String {
    let (days, rem) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    let mut out = format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}");
    if nanos > 0 {
        let frac = if nanos % 1_000_000 == 0 {
            format!("{:03}", nanos / 1_000_000)
        } else if nanos % 1_000 == 0 {
            format!("{:06}", nanos / 1_000)
        } else {
            format!("{nanos:09}")
        };
        out.push('.');
        out.push_str(&frac);
    }
    out.push('Z');
    out
}

fn format_duration(seconds: i64, nanos: i32) -> String {
    let negative = seconds < 0 || nanos < 0;
    let total_secs = seconds.unsigned_abs();
    let total_nanos = nanos.unsigned_abs() as u64;
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&total_secs.to_string());
    if total_nanos > 0 {
        let frac = format!("{total_nanos:09}");
        out.push('.');
        out.push_str(frac.trim_end_matches('0'));
    }
    out.push('s');
    out
}

fn encode_timestamp_like(buf: &mut Vec<u8>, seconds: i64, nanos: i32) {
    if seconds != 0 {
        write_tag(buf, 1, 0);
        write_varint(buf, seconds as u64);
    }
    if nanos != 0 {
        write_tag(buf, 2, 0);
        write_varint(buf, nanos as i64 as u64);
    }
}

fn encode_value_json(schema: &GrpcSchema, value: &Value, buf: &mut Vec<u8>, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(err("google.protobuf.Value 嵌套过深"));
    }
    match value {
        Value::Null => {
            write_tag(buf, 1, 0);
            write_varint(buf, 0);
        }
        Value::Number(n) => {
            let f = n.as_f64().ok_or_else(|| err("Value 数字无效"))?;
            write_tag(buf, 2, 1);
            buf.extend_from_slice(&f.to_le_bytes());
        }
        Value::String(s) => {
            write_tag(buf, 3, 2);
            write_varint(buf, s.len() as u64);
            buf.extend_from_slice(s.as_bytes());
        }
        Value::Bool(b) => {
            write_tag(buf, 4, 0);
            write_varint(buf, *b as u64);
        }
        Value::Array(items) => {
            let mut list = Vec::new();
            for item in items {
                let mut encoded = Vec::new();
                encode_value_json(schema, item, &mut encoded, depth + 1)?;
                write_tag(&mut list, 1, 2);
                write_varint(&mut list, encoded.len() as u64);
                list.extend_from_slice(&encoded);
            }
            write_tag(buf, 6, 2);
            write_varint(buf, list.len() as u64);
            buf.extend_from_slice(&list);
        }
        Value::Object(map) => {
            let mut structure = Vec::new();
            for (k, v) in map {
                let mut entry = Vec::new();
                write_tag(&mut entry, 1, 2);
                write_varint(&mut entry, k.len() as u64);
                entry.extend_from_slice(k.as_bytes());
                let mut encoded = Vec::new();
                encode_value_json(schema, v, &mut encoded, depth + 1)?;
                write_tag(&mut entry, 2, 2);
                write_varint(&mut entry, encoded.len() as u64);
                entry.extend_from_slice(&encoded);
                write_tag(&mut structure, 1, 2);
                write_varint(&mut structure, entry.len() as u64);
                structure.extend_from_slice(&entry);
            }
            write_tag(buf, 5, 2);
            write_varint(buf, structure.len() as u64);
            buf.extend_from_slice(&structure);
        }
    }
    Ok(())
}

fn encode_any(schema: &GrpcSchema, value: &Value, buf: &mut Vec<u8>, depth: usize) -> Result<()> {
    let Value::Object(map) = value else {
        return Err(err("google.protobuf.Any 需要包含 @type 的 JSON 对象"));
    };
    let type_url = map
        .get("@type")
        .and_then(|v| v.as_str())
        .ok_or_else(|| err("google.protobuf.Any 缺少 @type 字符串"))?;
    let type_name = type_url.rsplit('/').next().unwrap_or(type_url);
    let inner = if schema.messages.contains_key(type_name) {
        let mut inner_map = map.clone();
        inner_map.remove("@type");
        let inner_val = Value::Object(inner_map);
        encode_message(schema, type_name, &inner_val, depth + 1)?
    } else if let Some(Value::String(b64)) = map.get("value") {
        json_to_bytes(&Value::String(b64.clone()), "Any.value")?
    } else {
        return Err(err(format!(
            "Any 类型 `{type_name}` 未加载，且缺少 value Base64"
        )));
    };
    write_tag(buf, 1, 2);
    write_varint(buf, type_url.len() as u64);
    buf.extend_from_slice(type_url.as_bytes());
    write_tag(buf, 2, 2);
    write_varint(buf, inner.len() as u64);
    buf.extend_from_slice(&inner);
    Ok(())
}

/// Encode a JSON value into protobuf bytes for the given message type.
pub fn encode_message(
    schema: &GrpcSchema,
    type_name: &str,
    value: &Value,
    depth: usize,
) -> Result<Vec<u8>> {
    let full_name = type_name.trim_start_matches('.');
    if depth > MAX_DEPTH {
        return Err(err("protobuf JSON 嵌套过深"));
    }
    match full_name {
        "google.protobuf.Timestamp" => {
            let (seconds, nanos) = parse_timestamp(value, "Timestamp")?;
            let mut buf = Vec::new();
            encode_timestamp_like(&mut buf, seconds, nanos);
            return Ok(buf);
        }
        "google.protobuf.Duration" => {
            let (seconds, nanos) = parse_duration(value)?;
            let mut buf = Vec::new();
            encode_timestamp_like(&mut buf, seconds, nanos);
            return Ok(buf);
        }
        "google.protobuf.DoubleValue"
        | "google.protobuf.FloatValue"
        | "google.protobuf.Int64Value"
        | "google.protobuf.UInt64Value"
        | "google.protobuf.Int32Value"
        | "google.protobuf.UInt32Value"
        | "google.protobuf.BoolValue"
        | "google.protobuf.StringValue"
        | "google.protobuf.BytesValue" => {
            let desc = schema
                .message(full_name)
                .ok_or_else(|| err(format!("未知消息类型 `{full_name}`")))?;
            let field = desc.fields.first().ok_or_else(|| err("wrapper 字段缺失"))?;
            let mut buf = Vec::new();
            if !matches!(value, Value::Null) {
                write_tag(&mut buf, 1, wire_type(&field.kind));
                encode_scalar(schema, &field.kind, &field.name, value, &mut buf)?;
            }
            return Ok(buf);
        }
        "google.protobuf.Struct" => {
            let Value::Object(map) = value else {
                return Err(err("google.protobuf.Struct 需要 JSON 对象"));
            };
            let mut buf = Vec::new();
            for (k, v) in map {
                let mut entry = Vec::new();
                write_tag(&mut entry, 1, 2);
                write_varint(&mut entry, k.len() as u64);
                entry.extend_from_slice(k.as_bytes());
                let mut encoded = Vec::new();
                encode_value_json(schema, v, &mut encoded, depth + 1)?;
                write_tag(&mut entry, 2, 2);
                write_varint(&mut entry, encoded.len() as u64);
                entry.extend_from_slice(&encoded);
                write_tag(&mut buf, 1, 2);
                write_varint(&mut buf, entry.len() as u64);
                buf.extend_from_slice(&entry);
            }
            return Ok(buf);
        }
        "google.protobuf.Value" => {
            let mut buf = Vec::new();
            encode_value_json(schema, value, &mut buf, depth + 1)?;
            return Ok(buf);
        }
        "google.protobuf.ListValue" => {
            let Value::Array(items) = value else {
                return Err(err("google.protobuf.ListValue 需要 JSON 数组"));
            };
            let mut buf = Vec::new();
            for item in items {
                let mut encoded = Vec::new();
                encode_value_json(schema, item, &mut encoded, depth + 1)?;
                write_tag(&mut buf, 1, 2);
                write_varint(&mut buf, encoded.len() as u64);
                buf.extend_from_slice(&encoded);
            }
            return Ok(buf);
        }
        "google.protobuf.FieldMask" => {
            let paths: Vec<String> = match value {
                Value::String(s) => s
                    .split(',')
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .map(str::to_string)
                    .collect(),
                Value::Array(items) => items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect(),
                _ => return Err(err("google.protobuf.FieldMask 需要字符串或字符串数组")),
            };
            let mut buf = Vec::new();
            for path in paths {
                write_tag(&mut buf, 1, 2);
                write_varint(&mut buf, path.len() as u64);
                buf.extend_from_slice(path.as_bytes());
            }
            return Ok(buf);
        }
        "google.protobuf.Any" => {
            let mut buf = Vec::new();
            encode_any(schema, value, &mut buf, depth + 1)?;
            return Ok(buf);
        }
        "google.protobuf.Empty" => {
            if let Value::Object(map) = value {
                if map.is_empty() {
                    return Ok(Vec::new());
                }
            }
            return Err(err("google.protobuf.Empty 需要空对象 {}"));
        }
        _ => {}
    }
    let desc = schema
        .message(full_name)
        .ok_or_else(|| err(format!("未知消息类型 `{full_name}`")))?;
    let Value::Object(object) = value else {
        return Err(err(format!(
            "消息 `{full_name}` 需要 JSON 对象，实际为 {}",
            json_kind(value)
        )));
    };
    let mut buf = Vec::new();
    for field in &desc.fields {
        let candidate = object
            .get(&field.json_name)
            .or_else(|| object.get(&field.name));
        let Some(raw) = candidate else { continue };
        if raw.is_null() {
            continue;
        }
        match (&field.kind, field.label) {
            (FieldKind::Map(_, _), _) => {
                encode_value_field(schema, field, raw, &mut buf, depth)?;
            }
            (_, FieldLabel::Repeated) => {
                let Value::Array(items) = raw else {
                    return Err(err(format!(
                        "字段 `{}` 是 repeated，需要 JSON 数组",
                        field.name
                    )));
                };
                for item in items {
                    if item.is_null() {
                        continue;
                    }
                    encode_value_field(schema, field, item, &mut buf, depth)?;
                }
            }
            _ => {
                encode_value_field(schema, field, raw, &mut buf, depth)?;
            }
        }
    }
    // Reject unknown keys to make typos visible instead of silently dropping.
    let mut known: Vec<&str> = Vec::new();
    for field in &desc.fields {
        known.push(field.json_name.as_str());
        known.push(field.name.as_str());
    }
    for key in object.keys() {
        if !known.iter().any(|k| k == key) {
            return Err(err(format!(
                "消息 `{full_name}` 中未知字段 `{key}`（可用字段：{}）",
                known.join(", ")
            )));
        }
    }
    Ok(buf)
}

fn parse_duration(value: &Value) -> Result<(i64, i32)> {
    match value {
        Value::Object(map) => {
            let seconds = map
                .get("seconds")
                .map(|v| json_to_i64(v, "Duration"))
                .transpose()?
                .unwrap_or(0);
            let nanos = map
                .get("nanos")
                .map(|v| json_to_i64(v, "Duration"))
                .transpose()?
                .unwrap_or(0) as i32;
            Ok((seconds, nanos))
        }
        Value::String(s) => {
            let raw = s.trim();
            let (negative, rest) = if let Some(r) = raw.strip_prefix('-') {
                (true, r)
            } else {
                (false, raw)
            };
            let body = rest
                .strip_suffix('s')
                .ok_or_else(|| err(format!("Duration 需要以 s 结尾：{s}")))?;
            let (sec_part, frac_part) = body.split_once('.').unwrap_or((body, ""));
            let seconds: i64 = if sec_part.is_empty() {
                0
            } else {
                sec_part
                    .parse()
                    .map_err(|_| err(format!("Duration 秒无效：{s}")))?
            };
            let mut nanos = if frac_part.is_empty() {
                0i32
            } else {
                let digits: String = frac_part.chars().take(9).collect();
                format!("{digits:0<9}")
                    .parse()
                    .map_err(|_| err(format!("Duration 小数无效：{s}")))?
            };
            if negative {
                nanos = -nanos;
                Ok((-seconds, nanos))
            } else {
                Ok((seconds, nanos))
            }
        }
        _ => Err(err("Duration 需要字符串（例如 \"1.5s\"）")),
    }
}

fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/* -------------------------------- decoder -------------------------------- */

#[derive(Debug, Clone)]
enum RawValue {
    Varint(u64),
    Fixed64(u64),
    Fixed32(u32),
    Bytes(Vec<u8>),
}

fn skip_raw(bytes: &[u8], pos: &mut usize, wire: u8) -> Result<()> {
    match wire {
        0 => {
            read_varint(bytes, pos)?;
        }
        1 => {
            if *pos + 8 > bytes.len() {
                return Err(err("protobuf fixed64 截断"));
            }
            *pos += 8;
        }
        2 => {
            let len = read_varint(bytes, pos)? as usize;
            if *pos + len > bytes.len() {
                return Err(err("protobuf length-delimited 截断"));
            }
            *pos += len;
        }
        5 => {
            if *pos + 4 > bytes.len() {
                return Err(err("protobuf fixed32 截断"));
            }
            *pos += 4;
        }
        other => return Err(err(format!("不支持的 protobuf wire type {other}"))),
    }
    Ok(())
}

fn read_raw(bytes: &[u8], pos: &mut usize, wire: u8) -> Result<RawValue> {
    match wire {
        0 => Ok(RawValue::Varint(read_varint(bytes, pos)?)),
        1 => {
            if *pos + 8 > bytes.len() {
                return Err(err("protobuf fixed64 截断"));
            }
            let v = u64::from_le_bytes(bytes[*pos..*pos + 8].try_into().unwrap());
            *pos += 8;
            Ok(RawValue::Fixed64(v))
        }
        2 => {
            let len = read_varint(bytes, pos)? as usize;
            if *pos + len > bytes.len() {
                return Err(err("protobuf length-delimited 截断"));
            }
            let v = bytes[*pos..*pos + len].to_vec();
            *pos += len;
            Ok(RawValue::Bytes(v))
        }
        5 => {
            if *pos + 4 > bytes.len() {
                return Err(err("protobuf fixed32 截断"));
            }
            let v = u32::from_le_bytes(bytes[*pos..*pos + 4].try_into().unwrap());
            *pos += 4;
            Ok(RawValue::Fixed32(v))
        }
        other => Err(err(format!("不支持的 protobuf wire type {other}"))),
    }
}

fn decode_scalar_from_raw(
    schema: &GrpcSchema,
    kind: &FieldKind,
    raw: &RawValue,
    field: &str,
) -> Result<Value> {
    match kind {
        FieldKind::Double => match raw {
            RawValue::Fixed64(bits) => Ok(float_to_json(f64::from_bits(*bits))),
            RawValue::Fixed32(bits) => Ok(float_to_json(f32::from_bits(*bits) as f64)),
            _ => Err(err(format!("字段 `{field}` wire 类型不匹配（double）"))),
        },
        FieldKind::Float => match raw {
            RawValue::Fixed32(bits) => Ok(float_to_json(f32::from_bits(*bits) as f64)),
            _ => Err(err(format!("字段 `{field}` wire 类型不匹配（float）"))),
        },
        FieldKind::Int32 => {
            let v = raw_u64(raw, field)? as i64 as i32;
            Ok(Value::Number(Number::from(v)))
        }
        FieldKind::Int64 => Ok(Value::String((raw_u64(raw, field)? as i64).to_string())),
        FieldKind::Uint32 => Ok(Value::Number(Number::from(raw_u64(raw, field)? as u32))),
        FieldKind::Uint64 => Ok(Value::String(raw_u64(raw, field)?.to_string())),
        FieldKind::Sint32 => Ok(Value::Number(Number::from(decode_zigzag32(raw_u64(raw, field)?)))),
        FieldKind::Sint64 => Ok(Value::String(decode_zigzag64(raw_u64(raw, field)?).to_string())),
        FieldKind::Fixed32 => match raw {
            RawValue::Fixed32(v) => Ok(Value::Number(Number::from(*v))),
            _ => Err(err(format!("字段 `{field}` wire 类型不匹配（fixed32）"))),
        },
        FieldKind::Fixed64 => match raw {
            RawValue::Fixed64(v) => Ok(Value::String(v.to_string())),
            _ => Err(err(format!("字段 `{field}` wire 类型不匹配（fixed64）"))),
        },
        FieldKind::Sfixed32 => match raw {
            RawValue::Fixed32(v) => Ok(Value::Number(Number::from(*v as i32))),
            _ => Err(err(format!("字段 `{field}` wire 类型不匹配（sfixed32）"))),
        },
        FieldKind::Sfixed64 => match raw {
            RawValue::Fixed64(v) => Ok(Value::String((*v as i64).to_string())),
            _ => Err(err(format!("字段 `{field}` wire 类型不匹配（sfixed64）"))),
        },
        FieldKind::Bool => Ok(Value::Bool(raw_u64(raw, field)? != 0)),
        FieldKind::String => match raw {
            RawValue::Bytes(v) => Ok(Value::String(String::from_utf8_lossy(v).to_string())),
            _ => Err(err(format!("字段 `{field}` wire 类型不匹配（string）"))),
        },
        FieldKind::Bytes => match raw {
            RawValue::Bytes(v) => Ok(Value::String(
                base64::engine::general_purpose::STANDARD.encode(v),
            )),
            _ => Err(err(format!("字段 `{field}` wire 类型不匹配（bytes）"))),
        },
        FieldKind::Enum(enum_name) => {
            let number = raw_u64(raw, field)? as i64 as i32;
            if let Some(desc) = schema.enum_type(enum_name) {
                if let Some((name, _)) = desc.values.iter().find(|(_, v)| *v == number) {
                    return Ok(Value::String(name.clone()));
                }
            }
            Ok(Value::Number(Number::from(number)))
        }
        FieldKind::Message(_) | FieldKind::Map(_, _) => {
            Err(err(format!("内部错误：`{field}` 不是标量")))
        }
    }
}

fn raw_u64(raw: &RawValue, field: &str) -> Result<u64> {
    match raw {
        RawValue::Varint(v) => Ok(*v),
        RawValue::Fixed32(v) => Ok(*v as u64),
        RawValue::Fixed64(v) => Ok(*v),
        RawValue::Bytes(_) => Err(err(format!("字段 `{field}` wire 类型不匹配"))),
    }
}

fn float_to_json(v: f64) -> Value {
    if v.is_nan() {
        Value::String("NaN".into())
    } else if v == f64::INFINITY {
        Value::String("Infinity".into())
    } else if v == f64::NEG_INFINITY {
        Value::String("-Infinity".into())
    } else {
        Number::from_f64(v).map(Value::Number).unwrap_or(Value::Null)
    }
}

fn decode_value_wire(schema: &GrpcSchema, bytes: &[u8], depth: usize) -> Result<Value> {
    if depth > MAX_DEPTH {
        return Err(err("google.protobuf.Value 嵌套过深"));
    }
    let mut pos = 0usize;
    let mut out = Value::Null;
    while pos < bytes.len() {
        let tag = read_varint(bytes, &mut pos)?;
        let number = (tag >> 3) as u32;
        let wire = (tag & 7) as u8;
        let raw = read_raw(bytes, &mut pos, wire)?;
        match (number, raw) {
            (1, _) => out = Value::Null,
            (2, RawValue::Fixed64(bits)) => out = float_to_json(f64::from_bits(bits)),
            (3, RawValue::Bytes(v)) => out = Value::String(String::from_utf8_lossy(&v).to_string()),
            (4, RawValue::Varint(v)) => out = Value::Bool(v != 0),
            (5, RawValue::Bytes(v)) => out = decode_struct_wire(schema, &v, depth + 1)?,
            (6, RawValue::Bytes(v)) => out = decode_list_wire(schema, &v, depth + 1)?,
            _ => {}
        }
    }
    Ok(out)
}

fn decode_struct_wire(schema: &GrpcSchema, bytes: &[u8], depth: usize) -> Result<Value> {
    if depth > MAX_DEPTH {
        return Err(err("google.protobuf.Struct 嵌套过深"));
    }
    let mut pos = 0usize;
    let mut map = Map::new();
    while pos < bytes.len() {
        let tag = read_varint(bytes, &mut pos)?;
        let number = (tag >> 3) as u32;
        let wire = (tag & 7) as u8;
        if number != 1 || wire != 2 {
            skip_raw(bytes, &mut pos, wire)?;
            continue;
        }
        let entry = read_raw(bytes, &mut pos, wire)?;
        let RawValue::Bytes(entry) = entry else { continue };
        let mut epos = 0usize;
        let mut key = String::new();
        let mut value = Value::Null;
        while epos < entry.len() {
            let etag = read_varint(&entry, &mut epos)?;
            let en = (etag >> 3) as u32;
            let ew = (etag & 7) as u8;
            let raw = read_raw(&entry, &mut epos, ew)?;
            match (en, raw) {
                (1, RawValue::Bytes(v)) => key = String::from_utf8_lossy(&v).to_string(),
                (2, RawValue::Bytes(v)) => value = decode_value_wire(schema, &v, depth + 1)?,
                _ => {}
            }
        }
        map.insert(key, value);
    }
    Ok(Value::Object(map))
}

fn decode_list_wire(schema: &GrpcSchema, bytes: &[u8], depth: usize) -> Result<Value> {
    if depth > MAX_DEPTH {
        return Err(err("google.protobuf.ListValue 嵌套过深"));
    }
    let mut pos = 0usize;
    let mut values = Vec::new();
    while pos < bytes.len() {
        let tag = read_varint(bytes, &mut pos)?;
        let number = (tag >> 3) as u32;
        let wire = (tag & 7) as u8;
        if number != 1 || wire != 2 {
            skip_raw(bytes, &mut pos, wire)?;
            continue;
        }
        if let RawValue::Bytes(v) = read_raw(bytes, &mut pos, wire)? {
            values.push(decode_value_wire(schema, &v, depth + 1)?);
        }
    }
    Ok(Value::Array(values))
}

fn decode_regular_fields(
    schema: &GrpcSchema,
    full_name: &str,
    bytes: &[u8],
    depth: usize,
) -> Result<Map<String, Value>> {
    let desc = schema
        .message(full_name)
        .ok_or_else(|| err(format!("未知消息类型 `{full_name}`")))?;
    let by_number: HashMap<u32, &FieldDescriptor> =
        desc.fields.iter().map(|f| (f.number, f)).collect();
    let mut values: HashMap<u32, Vec<Value>> = HashMap::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let tag = read_varint(bytes, &mut pos)?;
        let number = (tag >> 3) as u32;
        let wire = (tag & 7) as u8;
        let Some(field) = by_number.get(&number).copied() else {
            skip_raw(bytes, &mut pos, wire)?;
            continue;
        };
        match &field.kind {
            FieldKind::Map(key_kind, value_kind) => {
                if wire != 2 {
                    skip_raw(bytes, &mut pos, wire)?;
                    continue;
                }
                let RawValue::Bytes(entry) = read_raw(bytes, &mut pos, wire)? else {
                    continue;
                };
                let mut map = match values.get(&number).and_then(|v| v.first()) {
                    Some(Value::Object(m)) => m.clone(),
                    _ => Map::new(),
                };
                let mut epos = 0usize;
                let mut key_value = Value::Null;
                let mut val_value = Value::Null;
                while epos < entry.len() {
                    let etag = read_varint(&entry, &mut epos)?;
                    let en = (etag >> 3) as u32;
                    let ew = (etag & 7) as u8;
                    let raw = read_raw(&entry, &mut epos, ew)?;
                    match en {
                        1 => {
                            key_value = decode_scalar_from_raw(
                                schema,
                                key_kind,
                                &raw,
                                &field.name,
                            )?;
                        }
                        2 => {
                            val_value = match value_kind.as_ref() {
                                FieldKind::Message(mt) => match raw {
                                    RawValue::Bytes(v) => {
                                        decode_message_inner(schema, mt, &v, depth + 1)?
                                    }
                                    _ => Value::Null,
                                },
                                other => decode_scalar_from_raw(
                                    schema,
                                    other,
                                    &raw,
                                    &field.name,
                                )?,
                            };
                        }
                        _ => {}
                    }
                }
                let key = match key_value {
                    Value::String(s) => s,
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    _ => String::new(),
                };
                map.insert(key, val_value);
                values.insert(number, vec![Value::Object(map)]);
            }
            FieldKind::Message(mt) => {
                if wire != 2 {
                    skip_raw(bytes, &mut pos, wire)?;
                    continue;
                }
                let RawValue::Bytes(v) = read_raw(bytes, &mut pos, wire)? else {
                    continue;
                };
                let decoded = decode_message_inner(schema, mt, &v, depth + 1)?;
                values.entry(number).or_default().push(decoded);
            }
            kind => {
                if field.label == FieldLabel::Repeated
                    && wire == 2
                    && kind.packable()
                {
                    let RawValue::Bytes(chunk) = read_raw(bytes, &mut pos, wire)? else {
                        continue;
                    };
                    let mut p = 0usize;
                    let elem_wire = wire_type(kind);
                    while p < chunk.len() {
                        let raw = read_raw(&chunk, &mut p, elem_wire)?;
                        let decoded = decode_scalar_from_raw(schema, kind, &raw, &field.name)?;
                        values.entry(number).or_default().push(decoded);
                    }
                } else {
                    let raw = read_raw(bytes, &mut pos, wire)?;
                    let decoded = decode_scalar_from_raw(schema, kind, &raw, &field.name)?;
                    values.entry(number).or_default().push(decoded);
                }
            }
        }
    }
    let mut out = Map::new();
    for field in &desc.fields {
        let Some(items) = values.remove(&field.number) else {
            continue;
        };
        if items.is_empty() {
            continue;
        }
        match &field.kind {
            FieldKind::Map(_, _) => {
                if let Some(first) = items.into_iter().next() {
                    out.insert(field.json_name.clone(), first);
                }
            }
            _ if field.label == FieldLabel::Repeated => {
                out.insert(field.json_name.clone(), Value::Array(items));
            }
            _ => {
                out.insert(field.json_name.clone(), items.into_iter().last().unwrap());
            }
        }
    }
    Ok(out)
}

fn decode_message_inner(
    schema: &GrpcSchema,
    type_name: &str,
    bytes: &[u8],
    depth: usize,
) -> Result<Value> {
    let full_name = type_name.trim_start_matches('.');
    if depth > MAX_DEPTH {
        return Err(err("protobuf 解码嵌套过深"));
    }
    match full_name {
        "google.protobuf.Timestamp" => {
            let fields = decode_regular_fields(schema, full_name, bytes, depth)?;
            let seconds = fields
                .get("seconds")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse().ok())
                .unwrap_or(0i64);
            let nanos = fields
                .get("nanos")
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32;
            return Ok(Value::String(format_timestamp(seconds, nanos)));
        }
        "google.protobuf.Duration" => {
            let fields = decode_regular_fields(schema, full_name, bytes, depth)?;
            let seconds = fields
                .get("seconds")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse().ok())
                .unwrap_or(0i64);
            let nanos = fields
                .get("nanos")
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32;
            return Ok(Value::String(format_duration(seconds, nanos)));
        }
        "google.protobuf.DoubleValue"
        | "google.protobuf.FloatValue"
        | "google.protobuf.Int64Value"
        | "google.protobuf.UInt64Value"
        | "google.protobuf.Int32Value"
        | "google.protobuf.UInt32Value"
        | "google.protobuf.BoolValue"
        | "google.protobuf.StringValue"
        | "google.protobuf.BytesValue" => {
            let fields = decode_regular_fields(schema, full_name, bytes, depth)?;
            return Ok(fields
                .get("value")
                .cloned()
                .unwrap_or(Value::Null));
        }
        "google.protobuf.Struct" => return decode_struct_wire(schema, bytes, depth + 1),
        "google.protobuf.Value" => return decode_value_wire(schema, bytes, depth + 1),
        "google.protobuf.ListValue" => return decode_list_wire(schema, bytes, depth + 1),
        "google.protobuf.FieldMask" => {
            let fields = decode_regular_fields(schema, full_name, bytes, depth)?;
            let paths = fields
                .get("paths")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default();
            return Ok(Value::String(paths));
        }
        "google.protobuf.Any" => {
            let fields = decode_regular_fields(schema, full_name, bytes, depth)?;
            let type_url = fields
                .get("typeUrl")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let raw = fields
                .get("value")
                .and_then(|v| v.as_str())
                .map(|s| json_to_bytes(&Value::String(s.to_string()), "Any.value"))
                .transpose()?
                .unwrap_or_default();
            return decode_any_value(schema, &type_url, &raw, depth + 1);
        }
        _ => {}
    }
    let fields = decode_regular_fields(schema, full_name, bytes, depth)?;
    Ok(Value::Object(fields))
}

fn decode_any_value(
    schema: &GrpcSchema,
    type_url: &str,
    raw: &[u8],
    depth: usize,
) -> Result<Value> {
    let type_name = type_url.rsplit('/').next().unwrap_or(type_url);
    if !type_name.is_empty() && schema.messages.contains_key(type_name) {
        let decoded = decode_message_inner(schema, type_name, raw, depth + 1)?;
        let map = match decoded {
            Value::Object(m) => m,
            other => {
                let mut m = Map::new();
                m.insert("@type".into(), Value::String(type_url.into()));
                m.insert("value".into(), other);
                return Ok(Value::Object(m));
            }
        };
        let mut out = Map::new();
        out.insert("@type".into(), Value::String(type_url.into()));
        for (k, v) in map {
            if k != "@type" {
                out.insert(k, v);
            }
        }
        Ok(Value::Object(out))
    } else {
        let mut map = Map::new();
        map.insert("@type".into(), Value::String(type_url.into()));
        map.insert(
            "value".into(),
            Value::String(base64::engine::general_purpose::STANDARD.encode(raw)),
        );
        Ok(Value::Object(map))
    }
}

/// Decode protobuf bytes into JSON using a message descriptor.
pub fn decode_message(schema: &GrpcSchema, type_name: &str, bytes: &[u8]) -> Result<Value> {
    decode_message_inner(schema, type_name, bytes, 0)
}

/// Convenience: encode the request body of an RPC method.
pub fn encode_request(schema: &GrpcSchema, method_path: &str, value: &Value) -> Result<Vec<u8>> {
    let method = schema
        .method_by_path(method_path)
        .ok_or_else(|| err(format!("未找到 gRPC 方法 `{method_path}`（请先加载 proto 或服务反射）")))?;
    encode_message(schema, &method.input_type, value, 0)
}

/// Convenience: decode a response message of an RPC method.
pub fn decode_response(schema: &GrpcSchema, method_path: &str, bytes: &[u8]) -> Result<Value> {
    let method = schema
        .method_by_path(method_path)
        .ok_or_else(|| err(format!("未找到 gRPC 方法 `{method_path}`")))?;
    decode_message(schema, &method.output_type, bytes)
}

/// Build a request JSON example from the method's input descriptor.
pub fn example_json(schema: &GrpcSchema, method_path: &str) -> Result<Value> {
    let method = schema
        .method_by_path(method_path)
        .ok_or_else(|| err(format!("未找到 gRPC 方法 `{method_path}`")))?;
    Ok(example_message(schema, &method.input_type, 0))
}

fn example_scalar(kind: &FieldKind, field_name: &str) -> Value {
    match kind {
        FieldKind::Double | FieldKind::Float => Value::Number(Number::from(0)),
        FieldKind::Int32
        | FieldKind::Uint32
        | FieldKind::Sint32
        | FieldKind::Fixed32
        | FieldKind::Sfixed32 => Value::Number(Number::from(0)),
        FieldKind::Int64
        | FieldKind::Uint64
        | FieldKind::Sint64
        | FieldKind::Fixed64
        | FieldKind::Sfixed64 => Value::String("0".into()),
        FieldKind::Bool => Value::Bool(false),
        FieldKind::String => Value::String(match field_name {
            "id" | "name" => format!("example_{field_name}"),
            _ => String::new(),
        }),
        FieldKind::Bytes => Value::String(String::new()),
        FieldKind::Enum(_) => Value::String(String::new()),
        FieldKind::Message(_) | FieldKind::Map(_, _) => Value::Null,
    }
}

fn example_message(schema: &GrpcSchema, type_name: &str, depth: usize) -> Value {
    let full_name = type_name.trim_start_matches('.');
    match full_name {
        "google.protobuf.Timestamp" => return Value::String("2027-01-01T00:00:00Z".into()),
        "google.protobuf.Duration" => return Value::String("1s".into()),
        "google.protobuf.Empty" => return Value::Object(Map::new()),
        "google.protobuf.Struct" => return Value::Object(Map::new()),
        "google.protobuf.Value" => return Value::Null,
        "google.protobuf.ListValue" => return Value::Array(Vec::new()),
        "google.protobuf.FieldMask" => return Value::String(String::new()),
        "google.protobuf.Any" => {
            return serde_json::json!({"@type": "type.googleapis.com/google.protobuf.Empty"});
        }
        "google.protobuf.DoubleValue"
        | "google.protobuf.FloatValue"
        | "google.protobuf.Int64Value"
        | "google.protobuf.UInt64Value"
        | "google.protobuf.Int32Value"
        | "google.protobuf.UInt32Value"
        | "google.protobuf.BoolValue"
        | "google.protobuf.StringValue"
        | "google.protobuf.BytesValue" => return example_scalar(&schema.message(full_name).and_then(|m| m.fields.first()).map(|f| f.kind.clone()).unwrap_or(FieldKind::String), "value"),
        _ => {}
    }
    if depth > 8 {
        return Value::Object(Map::new());
    }
    let Some(desc) = schema.message(full_name) else {
        return Value::Object(Map::new());
    };
    let mut map = Map::new();
    let mut seen_oneof: Vec<String> = Vec::new();
    for field in &desc.fields {
        if let Some(oneof) = &field.oneof {
            if seen_oneof.contains(oneof) {
                continue;
            }
            if field.label == FieldLabel::Repeated {
                continue;
            }
            seen_oneof.push(oneof.clone());
        }
        let value = match &field.kind {
            FieldKind::Map(_, _) => Value::Object(Map::new()),
            FieldKind::Message(mt) => example_message(schema, mt, depth + 1),
            FieldKind::Enum(enum_name) => schema
                .enum_type(enum_name)
                .and_then(|e| e.values.first())
                .map(|(name, _)| Value::String(name.clone()))
                .unwrap_or(Value::String(String::new())),
            other => example_scalar(other, &field.name),
        };
        if field.label == FieldLabel::Repeated && !matches!(field.kind, FieldKind::Map(_, _)) {
            map.insert(field.json_name.clone(), Value::Array(Vec::new()));
        } else {
            map.insert(field.json_name.clone(), value);
        }
    }
    Value::Object(map)
}
