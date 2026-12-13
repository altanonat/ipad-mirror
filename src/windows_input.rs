use mirror::pencil::{Sample, DOWN, DRAG, UP};
use std::{io, mem::size_of};
use windows_sys::Win32::{
    Foundation::POINT,
    UI::{
        Controls::{
            CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, HSYNTHETICPOINTERDEVICE,
            POINTER_FEEDBACK_NONE, POINTER_TYPE_INFO, POINTER_TYPE_INFO_0,
        },
        Input::{KeyboardAndMouse::*, Pointer::*},
        WindowsAndMessaging::*,
    },
};

struct Stylus(HSYNTHETICPOINTERDEVICE);

impl Drop for Stylus {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DestroySyntheticPointerDevice(self.0) }
        }
    }
}

impl Stylus {
    fn post(&self, sample: Sample, position: POINT) -> io::Result<()> {
        let contact = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT | POINTER_FLAG_FIRSTBUTTON;
        let flags = match sample.phase {
            DOWN => POINTER_FLAG_DOWN | contact,
            DRAG => POINTER_FLAG_UPDATE | contact,
            _ => POINTER_FLAG_UP,
        };
        let pen = POINTER_PEN_INFO {
            pointerInfo: POINTER_INFO {
                pointerType: PT_PEN,
                pointerId: 1,
                pointerFlags: flags,
                ptPixelLocation: position,
                ..Default::default()
            },
            penMask: PEN_MASK_PRESSURE | PEN_MASK_TILT_X | PEN_MASK_TILT_Y,
            pressure: if sample.phase == UP {
                0
            } else {
                (sample.pressure * 1024.).round().max(1.) as u32
            },
            tiltX: sample.tilt_x.round() as i32,
            tiltY: sample.tilt_y.round() as i32,
            ..Default::default()
        };
        let packet = POINTER_TYPE_INFO {
            r#type: PT_PEN,
            Anonymous: POINTER_TYPE_INFO_0 { penInfo: pen },
        };
        if unsafe { InjectSyntheticPointerInput(self.0, &packet, 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

fn mouse(sample: Sample) {
    // SendInput maps absolute coordinates to the primary screen unless VIRTUALDESK is set.
    let button = match sample.phase {
        DOWN => MOUSEEVENTF_LEFTDOWN,
        UP => MOUSEEVENTF_LEFTUP,
        _ => 0,
    };
    let packet = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: (sample.x * 65535.).round() as i32,
                dy: (sample.y * 65535.).round() as i32,
                dwFlags: MOUSEEVENTF_ABSOLUTE
                    | MOUSEEVENTF_MOVE
                    | MOUSEEVENTF_MOVE_NOCOALESCE
                    | button,
                ..Default::default()
            },
        },
    };
    if unsafe { SendInput(1, &packet, size_of::<INPUT>() as i32) } == 0 {
        eprintln!("Mouse input rejected. Check the target application's permissions.");
    }
}

pub fn handler() -> impl FnMut(Sample) {
    let mut pen = Stylus(unsafe { CreateSyntheticPointerDevice(PT_PEN, 1, POINTER_FEEDBACK_NONE) });
    if pen.0.is_null() {
        eprintln!("Windows pen input unavailable. Using mouse input.");
    }
    let mut skip_until_down = false;
    move |sample| {
        if sample.phase == DOWN {
            skip_until_down = false;
        }
        if skip_until_down {
            return;
        }
        if sample.mouse != 0 || pen.0.is_null() {
            mouse(sample);
            return;
        }
        let position = POINT {
            x: (sample.x * (unsafe { GetSystemMetrics(SM_CXSCREEN) } - 1) as f32).round() as i32,
            y: (sample.y * (unsafe { GetSystemMetrics(SM_CYSCREEN) } - 1) as f32).round() as i32,
        };
        if let Err(error) = pen.post(sample, position) {
            eprintln!("Windows pen input failed ({error}). Switching to mouse input.");
            // Destroy the device to cancel any contact. Never start a mouse drag mid-stroke.
            pen = Stylus(std::ptr::null_mut());
            if sample.phase == DOWN {
                mouse(sample);
            } else {
                skip_until_down = true;
            }
        }
    }
}
