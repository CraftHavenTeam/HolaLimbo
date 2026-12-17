use super::*;
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use std::cell::Cell;
tokio::task_local! {pub static LIMIT:Cell<Option<usize>>;}
fn threshold() -> Option<usize> {
    LIMIT.try_with(Cell::get).ok().flatten()
}

pub fn encode(data: Vec<u8>) -> io::Result<Vec<u8>> {
    use std::io::Write;
    let Some(limit) = threshold() else {
        return Ok(data);
    };
    if data.len() < limit {
        return Ok([vec![0], data].concat());
    }
    let mut z = ZlibEncoder::new(var(data.len() as u32), Compression::fast());
    z.write_all(&data)?;
    z.finish()
}
pub async fn decode(data: Vec<u8>) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let Some(limit) = threshold() else {
        return Ok(data);
    };
    let mut r = data.as_slice();
    let n = number(&mut r).await? as usize;
    if n == 0 && !r.is_empty() && r.len() < limit {
        return Ok(r.to_vec());
    }
    if n == 0 || n < limit || n > 32768 {
        return Err(invalid());
    }
    let mut out = Vec::with_capacity(n);
    let mut z = ZlibDecoder::new(r);
    Read::take(&mut z, n as u64 + 1).read_to_end(&mut out)?;
    if out.len() != n || z.total_in() != r.len() as u64 {
        return Err(invalid());
    }
    Ok(out)
}
#[tokio::test]
async fn boundaries() {
    LIMIT
        .scope(Cell::new(Some(16)), async {
            for n in [1, 15, 16, 17, 32768] {
                let data = vec![9; n];
                assert_eq!(decode(encode(data.clone()).unwrap()).await.unwrap(), data)
            }
            assert!(decode(var(32769)).await.is_err());
            assert!(decode(vec![0]).await.is_err());
        })
        .await;
}
