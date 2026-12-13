use chacha20poly1305::{aead::AeadInPlace, ChaCha20Poly1305, KeyInit, Nonce};
use hkdf::Hkdf;
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};
use std::io::{self, Read, Write};

pub const PORT: u16 = 48321;
const MAX_FRAME: usize = 8 * 1024 * 1024;
const TAG: usize = 16;

pub struct Channel<S> {
    pub(crate) stream: S,
    cipher: ChaCha20Poly1305,
    direction: u8,
    sequence: u64,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Pairing or packet verification failed",
    )
}

impl<S: Read + Write> Channel<S> {
    pub fn pair(mut stream: S, code: u32, desktop: bool) -> io::Result<Self> {
        let password = Password::new(code.to_be_bytes());
        let a = Identity::new(b"Mirror/v2/desktop");
        let b = Identity::new(b"Mirror/v2/ipad");
        let (exchange, hello) = if desktop {
            Spake2::<Ed25519Group>::start_a(&password, &a, &b)
        } else {
            Spake2::<Ed25519Group>::start_b(&password, &a, &b)
        };
        stream.write_all(&hello)?;
        let mut other = [0; 33];
        stream.read_exact(&mut other)?;
        let secret = exchange.finish(&other).map_err(|_| invalid())?;
        let mut key = [0; 32];
        Hkdf::<Sha256>::new(None, &secret)
            .expand(b"Mirror/v2/session", &mut key)
            .map_err(|_| invalid())?;
        let mut channel = Self {
            stream,
            cipher: ChaCha20Poly1305::new(&key.into()),
            direction: 0,
            sequence: 0,
        };

        // Both directions confirm the key before the desktop begins capturing.
        // Nonces 0 and 1 are reserved for these proofs in the video direction.
        for (from_desktop, proof) in [(true, b"send"), (false, b"view")] {
            if desktop == from_desktop {
                channel.send(proof.to_vec())?;
            } else if channel.receive(proof.len())? != proof {
                return Err(invalid());
            }
        }
        Ok(channel)
    }

    // Take ownership so that a session cannot produce two input writers with the
    // same key and nonce. The first byte separates input from video and proofs.
    pub fn split(self, reverse: S) -> (Self, Self) {
        let input = Self {
            stream: reverse,
            cipher: self.cipher.clone(),
            direction: 1,
            sequence: 0,
        };
        (self, input)
    }

    fn nonce(&mut self) -> Nonce {
        let mut nonce = Nonce::default();
        nonce[0] = self.direction;
        nonce[4..].copy_from_slice(&self.sequence.to_be_bytes());
        self.sequence += 1;
        nonce
    }

    pub fn send(&mut self, mut frame: Vec<u8>) -> io::Result<()> {
        if frame.is_empty() || frame.len() > MAX_FRAME {
            return Err(invalid());
        }
        let nonce = self.nonce();
        self.cipher
            .encrypt_in_place(&nonce, b"", &mut frame)
            .map_err(|_| invalid())?;
        self.stream.write_all(&(frame.len() as u32).to_be_bytes())?;
        self.stream.write_all(&frame)
    }

    pub(crate) fn receive(&mut self, limit: usize) -> io::Result<Vec<u8>> {
        let mut header = [0; 4];
        self.stream.read_exact(&mut header)?;
        let length = u32::from_be_bytes(header) as usize;
        if length <= TAG || length > limit + TAG {
            return Err(invalid());
        }
        let mut bytes = vec![0; length];
        self.stream.read_exact(&mut bytes)?;
        let nonce = self.nonce();
        self.cipher
            .decrypt_in_place(&nonce, b"", &mut bytes)
            .map_err(|_| invalid())?;
        Ok(bytes)
    }

    pub fn frame(&mut self) -> io::Result<Vec<u8>> {
        self.receive(MAX_FRAME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::{TcpListener, TcpStream},
        thread,
    };

    fn connect(
        code: u32,
    ) -> (
        thread::JoinHandle<io::Result<()>>,
        io::Result<Channel<TcpStream>>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let sender = thread::spawn(move || {
            let mut sender = Channel::pair(TcpStream::connect(address)?, 123456, true)?;
            sender.send(vec![1; 100_000])?;
            sender.send(vec![2; 100])
        });
        (
            sender,
            Channel::pair(listener.accept().unwrap().0, code, false),
        )
    }

    #[test]
    fn stream_multiple_frames() {
        let (task, channel) = connect(123456);
        let mut receiver = channel.unwrap();
        assert_eq!(receiver.frame().unwrap(), vec![1; 100_000]);
        assert_eq!(receiver.frame().unwrap(), vec![2; 100]);
        task.join().unwrap().unwrap();
        assert!(receiver.frame().is_err());
    }

    #[test]
    fn reject_wrong_code_on_both_sides() {
        let (task, channel) = connect(654321);
        assert!(channel.is_err());
        drop(channel);
        assert!(task.join().unwrap().is_err());
    }

    #[test]
    fn reject_tampering_and_oversized_frames() {
        let mut channel = Channel {
            stream: io::Cursor::new(Vec::new()),
            cipher: ChaCha20Poly1305::new(&[1; 32].into()),
            direction: 0,
            sequence: 2,
        };
        channel.send(vec![5; 20]).unwrap();
        channel.stream.get_mut()[5] ^= 1;
        channel.stream.set_position(0);
        channel.sequence = 2;
        assert!(channel.frame().is_err());
        channel.stream = io::Cursor::new(u32::MAX.to_be_bytes().to_vec());
        assert_eq!(
            channel.frame().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
