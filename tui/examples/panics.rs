//! Takes the terminal over as the program does and panics. The program itself has no known way to panic from outside, and a hidden switch in
//! it would be worse, so check/tui.py runs this to see that the terminal is put back and the message can be read.

#[allow(dead_code)]
#[path = "../src/screen.rs"]
mod screen;

fn main() {
    let mut screen = screen::Screen::open(|| ()).expect("a terminal");
    let _ = screen.show(screen::Grid::new(80, 24), (3, 3, 6));
    panic!("on purpose");
}
