use super::*;
use hmac::{Hmac, Mac};
use sha2::Sha256;

type Signature = Hmac<Sha256>;

#[derive(Deserialize, Debug)]
pub struct Property {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}
#[derive(Debug)]
pub struct Profile {
    pub id: String,
    pub properties: Vec<Property>,
    pub ip: std::net::IpAddr,
}
impl Profile {
    pub fn textures(&self) -> Vec<u8> {
        let mut b = vec![0];
        for property in &self.properties {
            if property.name != "textures" {
                continue;
            }
            b[0] += 1;
            b.extend(string("textures"));
            b.extend(string(&property.value));
            if let Some(signature) = &property.signature {
                b.push(1);
                b.extend(string(signature))
            } else {
                b.push(0)
            }
        }
        b
    }
}

pub fn legacy(host: &str, guard: Option<&[u8]>) -> io::Result<Profile> {
    let mut fields = host.split('\0');
    fields.next();
    let ip = fields
        .next()
        .ok_or_else(invalid)?
        .parse()
        .map_err(|_| invalid())?;
    let hex = fields.next().ok_or_else(invalid)?.replace('-', "");
    if hex.len() != 32 {
        return Err(invalid());
    }
    let id = format_uuid(u128::from_str_radix(&hex, 16).map_err(|_| invalid())?);
    let properties: Vec<Property> =
        serde_json::from_str(fields.next().unwrap_or("[]")).map_err(|_| invalid())?;
    if fields.next().is_some() || properties.len() > 64 {
        return Err(invalid());
    }
    if let Some(secret) = guard {
        let mut tokens = properties.iter().filter(|p| p.name == "bungeeguard-token");
        let provided = tokens.next().ok_or_else(invalid)?;
        if tokens.next().is_some() || secret.is_empty() || provided.value.as_bytes() != secret {
            return Err(invalid());
        }
    }
    Ok(Profile { id, properties, ip })
}

pub async fn authenticate(s: &mut TcpStream, key: &[u8], expected: &str) -> io::Result<Profile> {
    // Login query ID is scoped to this connection.
    let mut query = var(1);
    query.extend(string("velocity:player_info"));
    query.push(1);
    send(s, 4, &query).await?;
    let response = frame(s).await?;
    let mut r = response.as_slice();
    if number(&mut r).await? != 2 || number(&mut r).await? != 1 || r.read_u8().await? != 1 {
        return Err(invalid());
    }
    verify(r, key, expected).await
}

async fn verify(data: &[u8], key: &[u8], expected: &str) -> io::Result<Profile> {
    let (tag, body) = data.split_at_checked(32).ok_or_else(invalid)?;
    let mut mac = Signature::new_from_slice(key).map_err(|_| invalid())?;
    mac.update(body);
    mac.verify_slice(tag).map_err(|_| invalid())?;
    let mut r = body;
    if number(&mut r).await? != 1 {
        return Err(invalid());
    }
    let ip = read_string(&mut r, 64)
        .await?
        .parse::<std::net::IpAddr>()
        .map_err(|_| invalid())?;
    let id = r.read_u128().await?;
    if read_string(&mut r, 16).await? != expected {
        return Err(invalid());
    }
    let count = number(&mut r).await?;
    if count > 64 {
        return Err(invalid());
    }
    let mut properties = Vec::new();
    for _ in 0..count {
        let name = read_string(&mut r, 256).await?;
        let value = read_string(&mut r, 32768).await?;
        let signature = match r.read_u8().await? {
            0 => None,
            1 => Some(read_string(&mut r, 32768).await?),
            _ => return Err(invalid()),
        };
        properties.push(Property {
            name,
            value,
            signature,
        })
    }
    if !r.is_empty() {
        return Err(invalid());
    }
    Ok(Profile {
        id: format_uuid(id),
        properties,
        ip,
    })
}

#[tokio::test]
async fn signed_profile() {
    let mut data = vec![1];
    data.extend(string("127.0.0.1"));
    data.extend(42u128.to_be_bytes());
    data.extend(string("Alex"));
    data.push(0);
    let mut mac = Signature::new_from_slice(b"test").unwrap();
    mac.update(&data);
    let mut message = mac.finalize().into_bytes().to_vec();
    message.extend(data);
    assert_eq!(
        verify(&message, b"test", "Alex").await.unwrap().id,
        format_uuid(42)
    );
    assert!(verify(&message, b"test", "Steve").await.is_err());
    assert!(verify(&message, b"wrong", "Alex").await.is_err());
    message[36] ^= 1;
    assert!(verify(&message, b"test", "Alex").await.is_err());
}
