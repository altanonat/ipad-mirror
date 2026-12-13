#[cfg(any(test, not(target_os = "ios")))]
use crate::protocol::Channel;
#[cfg(any(test, not(target_os = "ios")))]
use std::io::{self, Read, Write};

pub const DOWN: u8 = 1;
pub const DRAG: u8 = 2;
pub const UP: u8 = 3;
const SIZE: usize = 12;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub phase: u8,
    pub mouse: u8,
}

impl Sample {
    pub(crate) fn encode(self) -> Vec<u8> {
        let mut data = Vec::with_capacity(SIZE);
        data.extend([self.phase, self.mouse]);
        for value in [self.x, self.y, self.pressure] {
            data.extend(((value.clamp(0., 1.) * 65535.).round() as u16).to_be_bytes());
        }
        for value in [self.tilt_x, self.tilt_y] {
            data.extend(((value.clamp(-90., 90.) * 100.).round() as i16).to_be_bytes());
        }
        data
    }

    #[cfg(any(test, not(target_os = "ios")))]
    fn decode(data: &[u8]) -> io::Result<Self> {
        if data.len() != SIZE || !(DOWN..=UP).contains(&data[0]) || data[1] > 1 {
            return Err(io::Error::other("Invalid Pencil sample"));
        }
        let unit = |i: usize| u16::from_be_bytes([data[i], data[i + 1]]) as f32 / 65535.;
        let angle =
            |i: usize| (i16::from_be_bytes([data[i], data[i + 1]]) as f32 / 100.).clamp(-90., 90.);
        Ok(Self {
            phase: data[0],
            mouse: data[1],
            x: unit(2),
            y: unit(4),
            pressure: unit(6),
            tilt_x: angle(8),
            tilt_y: angle(10),
        })
    }
}

#[cfg(any(test, not(target_os = "ios")))]
pub(crate) fn read_input<S: Read + Write>(
    input: &mut Channel<S>,
    mut post: impl FnMut(Sample),
) -> io::Result<()> {
    let mut pressed: Option<Sample> = None;
    let result = loop {
        let sample = match input.receive(SIZE) {
            Ok(bytes) if bytes == [0] => continue, // idle heartbeat
            Ok(bytes) => match Sample::decode(&bytes) {
                Ok(sample) => sample,
                Err(error) => break Err(error),
            },
            Err(error) => break Err(error),
        };
        match (pressed, sample.phase) {
            (None, DOWN) => pressed = Some(sample),
            (Some(last), DRAG | UP) if last.mouse == sample.mouse => {
                pressed = (sample.phase == DRAG).then_some(sample);
            }
            _ => break Err(io::Error::other("Unexpected Pencil phase")),
        }
        post(sample);
    };
    // A lost connection or a malformed packet must end a pending mouse drag.
    if let Some(last) = pressed {
        post(Sample {
            phase: UP,
            pressure: 0.,
            ..last
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::{TcpListener, TcpStream},
        thread,
    };

    #[test]
    fn encrypted_stroke_while_receiving_video_and_release_on_disconnect() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let task = thread::spawn(move || {
            let socket = TcpStream::connect(addr).unwrap();
            let copy = socket.try_clone().unwrap();
            let (mut video, mut input) = Channel::pair(socket, 456789, true).unwrap().split(copy);
            video.send(vec![7; 12000]).unwrap();
            let mut events = Vec::new();
            read_input(&mut input, |event| events.push(event)).unwrap_err();
            events
        });
        let socket = listener.accept().unwrap().0;
        let copy = socket.try_clone().unwrap();
        let (mut video, mut input) = Channel::pair(socket, 456789, false).unwrap().split(copy);
        let sample = Sample {
            x: 0.1,
            y: 0.8,
            pressure: 0.25,
            tilt_x: -32.5,
            tilt_y: 45.,
            phase: DOWN,
            mouse: 0,
        };
        input.send(vec![0]).unwrap();
        input.send(sample.encode()).unwrap();
        assert_eq!(video.frame().unwrap(), vec![7; 12000]);
        input
            .send(
                Sample {
                    phase: DRAG,
                    pressure: 0.8,
                    ..sample
                }
                .encode(),
            )
            .unwrap();
        input
            .send(
                Sample {
                    phase: UP,
                    pressure: 0.,
                    ..sample
                }
                .encode(),
            )
            .unwrap();
        input.send(Sample { mouse: 1, ..sample }.encode()).unwrap();
        drop((input, video));
        let events = task.join().unwrap();
        assert_eq!(
            events.iter().map(|s| s.phase).collect::<Vec<_>>(),
            [DOWN, DRAG, UP, DOWN, UP]
        );
        assert_eq!(events[0].tilt_x, -32.5);
        assert_eq!(events[0].tilt_y, 45.);
        assert!((events[1].pressure - 0.8).abs() < 0.0001);
        assert_eq!(events[4].mouse, 1);
        assert_eq!(events[4].pressure, 0.);
    }
}
