use super::*;
use hmac::{Hmac, Mac};
use sha2::Sha256;

type Signature = Hmac<Sha256>;

pub async fn authenticate(s: &mut TcpStream, key: &[u8], expected: &str) -> io::Result<String> {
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

async fn verify(data: &[u8], key: &[u8], expected: &str) -> io::Result<String> {
    let (tag, body) = data.split_at_checked(32).ok_or_else(invalid)?;
    let mut mac = Signature::new_from_slice(key).map_err(|_| invalid())?;
    mac.update(body);
    mac.verify_slice(tag).map_err(|_| invalid())?;
    let mut r = body;
    if number(&mut r).await? != 1 {
        return Err(invalid());
    }
    read_string(&mut r, 64)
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
    for _ in 0..count {
        read_string(&mut r, 256).await?;
        read_string(&mut r, 32768).await?;
        match r.read_u8().await? {
            0 => (),
            1 => {
                read_string(&mut r, 32768).await?;
            }
            _ => return Err(invalid()),
        }
    }
    if !r.is_empty() {
        return Err(invalid());
    }
    Ok(format_uuid(id))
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
        verify(&message, b"test", "Alex").await.unwrap(),
        format_uuid(42)
    );
    assert!(verify(&message, b"test", "Steve").await.is_err());
    assert!(verify(&message, b"wrong", "Alex").await.is_err());
    message[36] ^= 1;
    assert!(verify(&message, b"test", "Alex").await.is_err());
}
