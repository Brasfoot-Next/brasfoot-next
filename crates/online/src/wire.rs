//! Messages as binary frames. The relay takes frames of up to 1 MiB, so a big message (the
//! whole career) goes in pieces: a frame starts with 0 for a whole message, or with 1, the
//! message's number, the piece's index and the count of pieces.

use std::collections::BTreeMap;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::sync::{decode, encode};

pub const PIECE: usize = 512 * 1024;

pub fn frames<T: Serialize>(message: &T, number: u32) -> Vec<Vec<u8>> {
    let bytes = encode(message);
    if bytes.len() <= PIECE {
        let mut frame = Vec::with_capacity(bytes.len() + 1);
        frame.push(0);
        frame.extend_from_slice(&bytes);
        return vec![frame];
    }
    let pieces: Vec<&[u8]> = bytes.chunks(PIECE).collect();
    let total = pieces.len() as u16;
    pieces
        .into_iter()
        .enumerate()
        .map(|(i, piece)| {
            let mut frame = Vec::with_capacity(piece.len() + 9);
            frame.push(1);
            frame.extend_from_slice(&number.to_be_bytes());
            frame.extend_from_slice(&(i as u16).to_be_bytes());
            frame.extend_from_slice(&total.to_be_bytes());
            frame.extend_from_slice(piece);
            frame
        })
        .collect()
}

/// Puts the pieces back together, per sender.
#[derive(Default)]
pub struct Assembler {
    partial: BTreeMap<(u32, u32), Vec<Option<Vec<u8>>>>,
}

impl Assembler {
    /// The message, once its last piece came; `from` tells the senders apart.
    pub fn push<T: DeserializeOwned>(&mut self, from: u32, frame: &[u8]) -> Option<Result<T, String>> {
        match frame.first()? {
            0 => Some(decode(&frame[1..])),
            1 if frame.len() >= 9 => {
                let number = u32::from_be_bytes(frame[1..5].try_into().ok()?);
                let index = u16::from_be_bytes(frame[5..7].try_into().ok()?) as usize;
                let total = u16::from_be_bytes(frame[7..9].try_into().ok()?) as usize;
                let slots = self.partial.entry((from, number)).or_insert_with(|| vec![None; total]);
                if index >= slots.len() {
                    return Some(Err("piece out of range".into()));
                }
                slots[index] = Some(frame[9..].to_vec());
                if slots.iter().all(Option::is_some) {
                    let slots = self.partial.remove(&(from, number))?;
                    let bytes: Vec<u8> = slots.into_iter().flatten().flatten().collect();
                    return Some(decode(&bytes));
                }
                None
            }
            _ => Some(Err("unknown frame".into())),
        }
    }

    /// The pieces in and the pieces in all of the biggest message on its way, if any: what a
    /// player waits for while the career comes.
    pub fn progress(&self) -> Option<(usize, usize)> {
        self.partial.values().map(|slots| (slots.iter().filter(|s| s.is_some()).count(), slots.len())).max_by_key(|&(_, total)| total)
    }

    /// Forgets what a peer who left had half sent.
    pub fn forget(&mut self, from: u32) {
        self.partial.retain(|(f, _), _| *f != from);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_in_pieces_shows_how_much_came() {
        let big: Vec<u64> = (0..400_000u64).map(|i| i.wrapping_mul(0x9E37_79B9_7F4A_7C15)).collect();
        let frames = frames(&big, 1);
        assert!(frames.len() > 2);
        let mut assembler = Assembler::default();
        assert_eq!(assembler.progress(), None);
        assert!(assembler.push::<Vec<u64>>(5, &frames[0]).is_none());
        assert_eq!(assembler.progress(), Some((1, frames.len())));
        for f in &frames[1..] {
            let _ = assembler.push::<Vec<u64>>(5, f);
        }
        assert_eq!(assembler.progress(), None);
    }

    #[test]
    fn a_big_message_comes_back_whole_from_its_pieces() {
        // incompressible: the pieces are many
        let mut x: u64 = 7;
        let big: Vec<u8> = (0..3 * PIECE).map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        }).collect();
        let frames = frames(&big, 9);
        assert!(frames.len() > 1);
        let mut a = Assembler::default();
        let mut out = None;
        for f in frames.iter().rev() {
            out = a.push::<Vec<u8>>(1, f);
        }
        assert_eq!(out.unwrap().unwrap(), big);
    }

    #[test]
    fn a_small_message_is_one_frame() {
        let frames = frames(&"oi".to_owned(), 1);
        assert_eq!(frames.len(), 1);
        assert_eq!(Assembler::default().push::<String>(1, &frames[0]).unwrap().unwrap(), "oi");
    }
}
