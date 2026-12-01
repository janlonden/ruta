//! A virtual pointer for a wlroots compositor. Reads lines from stdin:
//! `move X Y` (absolute, on a 1280x800 output), `down`, `up`, `click`, `sleep MS`.

use std::io::BufRead;
use std::time::{Duration, Instant};

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_pointer::ButtonState, wl_registry};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

struct State;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwlrVirtualPointerManagerV1,
        _: <ZwlrVirtualPointerManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<ZwlrVirtualPointerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwlrVirtualPointerV1,
        _: <ZwlrVirtualPointerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

const BTN_LEFT: u32 = 0x110;

fn main() {
    let conn = Connection::connect_to_env().expect("no Wayland display");
    let (globals, mut queue) = registry_queue_init::<State>(&conn).unwrap();
    let qh = queue.handle();
    let manager: ZwlrVirtualPointerManagerV1 = globals
        .bind(&qh, 1..=2, ())
        .expect("no virtual pointer manager");
    let pointer = manager.create_virtual_pointer(None, &qh, ());
    let start = Instant::now();
    let mut state = State;
    queue.roundtrip(&mut state).unwrap();
    // Give clients time to see the new pointer capability.
    std::thread::sleep(Duration::from_millis(300));
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let words: Vec<&str> = line.split_whitespace().collect();
        let time = start.elapsed().as_millis() as u32;
        match words.as_slice() {
            ["move", x, y] => {
                pointer.motion_absolute(time, x.parse().unwrap(), y.parse().unwrap(), 1280, 800);
                pointer.frame();
            }
            ["down"] => {
                pointer.button(time, BTN_LEFT, ButtonState::Pressed);
                pointer.frame();
            }
            ["up"] => {
                pointer.button(time, BTN_LEFT, ButtonState::Released);
                pointer.frame();
            }
            ["click"] => {
                pointer.button(time, BTN_LEFT, ButtonState::Pressed);
                pointer.frame();
                conn.flush().unwrap();
                std::thread::sleep(Duration::from_millis(50));
                pointer.button(time + 50, BTN_LEFT, ButtonState::Released);
                pointer.frame();
            }
            ["sleep", ms] => std::thread::sleep(Duration::from_millis(ms.parse().unwrap())),
            _ => eprintln!("vptr: can't read {line:?}"),
        }
        queue.roundtrip(&mut state).unwrap();
    }
    std::thread::sleep(Duration::from_millis(200));
}
