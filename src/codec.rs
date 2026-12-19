use super::*;
use serde_json::Value;
fn integer<T: TryFrom<i64>>(value: &Value) -> io::Result<T> {
    T::try_from(value.as_i64().ok_or_else(invalid)?).map_err(|_| invalid())
}

pub fn encode(layout: &str, values: &[Value]) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut args = values.iter();
    for ty in layout.split_whitespace() {
        let v = args.next().ok_or_else(invalid)?;
        write_field(ty, v, &mut data, 0)?;
    }
    if args.next().is_some() || data.len() > 8192 {
        return Err(invalid());
    }
    Ok(data)
}
pub async fn decode(layout: &str, mut data: &[u8]) -> io::Result<Vec<Value>> {
    let mut args = vec![];
    for ty in layout.split_whitespace() {
        args.push(read_field(ty, &mut data, 0).await?);
    }
    if !data.is_empty() {
        return Err(invalid());
    }
    Ok(args)
}
pub fn layout(opts: &plugins::Options, p: u32, id: u8) -> Option<&str> {
    if opts.codecs.is_empty() {
        return None;
    }
    opts.codecs.get(&format!("{p}/{id}")).map(String::as_str)
}
#[tokio::test]
async fn round_trip() {
    let layout = "bool u8 i16 i32 i64 varint f32 f64 string";
    let data = json!([true, 200, -5, 6000, 1000000, -1, 0.25, 1.25, "Hola"]);
    let bytes = encode(layout, data.as_array().unwrap()).unwrap();
    assert_eq!(
        decode(layout, &bytes).await.unwrap(),
        *data.as_array().unwrap()
    );
    assert!(decode(layout, &bytes[..bytes.len() - 1]).await.is_err());
}

fn write_field(ty: &str, v: &Value, data: &mut Vec<u8>, depth: u8) -> io::Result<()> {
    if depth > 8 {
        return Err(invalid());
    }
    if let Some(inner) = ty.strip_prefix('?') {
        data.push((!v.is_null()) as u8);
        if !v.is_null() {
            write_field(inner, v, data, depth + 1)?
        }
        return Ok(());
    }
    if let Some(inner) = ty.strip_prefix("[]") {
        let list = v.as_array().ok_or_else(invalid)?;
        if list.len() > 256 {
            return Err(invalid());
        }
        data.extend(var(list.len() as u32));
        for elem in list {
            write_field(inner, elem, data, depth + 1)?
        }
        return Ok(());
    }
    match ty {
        "bool" => data.push(v.as_bool().ok_or_else(invalid)? as u8),
        "u8" => data.push(integer(v)?),
        "i16" => data.extend(integer::<i16>(v)?.to_be_bytes()),
        "i32" => data.extend(integer::<i32>(v)?.to_be_bytes()),
        "i64" => data.extend(integer::<i64>(v)?.to_be_bytes()),
        "varint" => data.extend(var(integer::<i32>(v)? as u32)),
        "f32" => {
            let n = v.as_f64().ok_or_else(invalid)? as f32;
            if !n.is_finite() {
                return Err(invalid());
            }
            data.extend(n.to_be_bytes())
        }
        "f64" => data.extend(v.as_f64().ok_or_else(invalid)?.to_be_bytes()),
        "string" => data.extend(string(v.as_str().ok_or_else(invalid)?)),
        _ => return Err(invalid()),
    }
    Ok(())
}
async fn read_field(ty: &str, data: &mut &[u8], depth: u8) -> io::Result<Value> {
    if depth > 8 {
        return Err(invalid());
    }
    if let Some(inner) = ty.strip_prefix('?') {
        return match data.read_u8().await? {
            0 => Ok(Value::Null),
            1 => Box::pin(read_field(inner, data, depth + 1)).await,
            _ => Err(invalid()),
        };
    }
    if let Some(inner) = ty.strip_prefix("[]") {
        let n = number(data).await? as usize;
        if n > 256 || n > data.len() {
            return Err(invalid());
        }
        let mut values = Vec::with_capacity(n);
        for _ in 0..n {
            values.push(Box::pin(read_field(inner, data, depth + 1)).await?)
        }
        return Ok(Value::Array(values));
    }
    let v = match ty {
        "bool" => match data.read_u8().await? {
            0 => json!(false),
            1 => json!(true),
            _ => return Err(invalid()),
        },
        "u8" => json!(data.read_u8().await?),
        "i16" => json!(data.read_i16().await?),
        "i32" => json!(data.read_i32().await?),
        "i64" => json!(data.read_i64().await?),
        "varint" => json!(number(data).await? as i32),
        "f32" => json!(data.read_f32().await?),
        "f64" => json!(data.read_f64().await?),
        "string" => json!(read_string(data, 2048).await?),
        _ => return Err(invalid()),
    };
    if v.is_null() {
        return Err(invalid());
    }
    Ok(v)
}
#[tokio::test]
async fn nested() {
    let schema = "?string []?i16 [][]varint";
    let values = json!([null, [1, null, -4], [[12], [1, 2]]]);
    let data = encode(schema, values.as_array().unwrap()).unwrap();
    assert_eq!(
        decode(schema, &data).await.unwrap(),
        *values.as_array().unwrap()
    );
    assert!(decode("[]u8", &[129, 2]).await.is_err());
}
