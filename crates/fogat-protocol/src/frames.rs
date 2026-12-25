//! Game packets inside QUIC datagrams: [flow u32][packet u16][part u8][parts u8][data].
//! One that does not fit in a datagram travels in parts.
use bytes::{BufMut, Bytes, BytesMut};
use std::collections::HashMap;

const HEAD: usize = 8;

pub fn split(flow: u32, id: u16, data: &[u8], max: usize) -> Vec<Bytes> {
    let room = max.saturating_sub(HEAD).max(1);
    let parts = data.len().div_ceil(room).max(1);
    if parts > 4 {
        return Vec::new();
    }
    let size = data.len().div_ceil(parts).max(1);
    data.chunks(size)
        .enumerate()
        .map(|(i, c)| {
            let mut b = BytesMut::with_capacity(HEAD + c.len());
            b.put_u32(flow);
            b.put_u16(id);
            b.put_u8(i as u8);
            b.put_u8(parts as u8);
            b.put_slice(c);
            b.freeze()
        })
        .collect()
}

#[derive(Default)]
pub struct Joiner {
    waiting: HashMap<(u32, u16), Vec<Option<Bytes>>>,
}

impl Joiner {
    pub fn add(&mut self, b: Bytes) -> Option<(u32, Bytes)> {
        if b.len() < HEAD {
            return None;
        }
        let flow = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        let id = u16::from_be_bytes([b[4], b[5]]);
        let (part, parts) = (b[6] as usize, b[7] as usize);
        let data = b.slice(HEAD..);
        if parts == 1 {
            return Some((flow, data));
        }
        if parts == 0 || parts > 4 || part >= parts {
            return None;
        }
        if self.waiting.len() > 256 {
            self.waiting.clear(); // a lost part is a lost packet, as in plain UDP
        }
        let slot = self
            .waiting
            .entry((flow, id))
            .or_insert_with(|| vec![None; parts]);
        if slot.len() != parts {
            self.waiting.remove(&(flow, id));
            return None;
        }
        slot[part] = Some(data);
        if slot.iter().any(Option::is_none) {
            return None;
        }
        let whole: Vec<u8> = self
            .waiting
            .remove(&(flow, id))?
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        Some((flow, whole.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parts_come_back_whole() {
        let data: Vec<u8> = (0..2000).map(|i| i as u8).collect();
        let mut parts = split(7, 3, &data, 1100);
        assert_eq!(parts.len(), 2);
        parts.reverse();
        let mut j = Joiner::default();
        assert!(j.add(parts[0].clone()).is_none());
        assert_eq!(j.add(parts[1].clone()).unwrap(), (7, Bytes::from(data)));
    }
}
