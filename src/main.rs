use std::time::UNIX_EPOCH;

use minifb::{Key, Window, WindowOptions};

const ZOOM: usize = 16;
const WIDTH: usize = 64;
const HEIGHT: usize = 32;
const BUF_WIDTH: usize = WIDTH * ZOOM;
const BUF_HEIGHT: usize = HEIGHT * ZOOM;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut buffer: Vec<u32> = vec![0; BUF_WIDTH * BUF_HEIGHT];

    let mut window = Window::new(
        "Chip8 Emulator",
        BUF_WIDTH,
        BUF_HEIGHT,
        WindowOptions::default(),
    )?;

    // window.set_target_fps(60);

    let mut emu = Chip8::new();

    let mut t = std::time::SystemTime::now();

    'main: loop {
        let nt = std::time::SystemTime::now();
        let dt = nt.duration_since(t);
        t = nt;

        emu.step();

        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let i = x + y * WIDTH;
                let byte = emu.memory[i / 8];
                let bit = 1 << (7 - i % 8);
                let state = byte & bit > 0;
                let v = ((x + y) % 2) as u64;
                let s = std::time::SystemTime::now()
                    .duration_since(UNIX_EPOCH)?
                    .as_millis()
                    % 500
                    / 250;
                let state = v == s as u64;
                set_pixel(&mut buffer, x, y, state)
            }
        }

        window.update_with_buffer(&buffer, BUF_WIDTH, BUF_HEIGHT)?;

        if !window.is_open() || window.is_key_down(Key::Escape) {
            break 'main;
        }
    }

    Ok(())
}

struct Chip8 {
    state: RunState,
    freq: u32,
    memory: [u8; 4096],
    vram: [u8; 128 * 64 / 8],
    v: [u8; 16],
    i: u16,
    pc: u16,
}

enum RunState {
    Running,
    Stopped,
}

impl Chip8 {
    fn new() -> Self {
        Self {
            state: RunState::Running,
            freq: 600,
            memory: [0; 4096],
            vram: [0; 128 * 64 / 8],
            v: [0; 16],
            i: 0,
            pc: 0x200, // Programs start at 0x200
        }
    }

    fn step(&mut self) {
        let addr = self.pc as usize;
        let op = squish(&self.memory[addr..addr + 1]);
        self.exec_op(op);
    }

    fn exec_op(&mut self, opcode: u16) {
        let nibbles: [u8; 4] = [
            ((opcode & 0xF000) >> 12) as u8,
            ((opcode & 0x0F00) >> 8) as u8,
            ((opcode & 0x00F0) >> 4) as u8,
            (opcode & 0x000F) as u8,
        ];

        match nibbles {
            [0x0, a @ ..] => {
                let a = smush(&a);
                // Call machine code routine
                self.i = a;
            }
            [0x1, a @ ..] => {
                let a = smush(&a);
                // Jump to @a
                self.pc = a;
            }
            [0x2, a @ ..] => {
                let a = smush(&a);
                // Call subroutine at @a
                self.i = a;
            }
            _ => {}
        }
    }
}

fn set_pixel(buffer: &mut Vec<u32>, x: usize, y: usize, state: bool) {
    let xx = x * ZOOM;
    let yy = y * ZOOM;
    for yi in yy..yy + ZOOM {
        for xi in xx..xx + ZOOM {
            buffer[xi + yi * BUF_WIDTH] = match state {
                true => u32::MAX,
                false => u32::MIN,
            }
        }
    }
}

fn smush(nibbles: &[u8]) -> u16 {
    nibbles
        .iter()
        .fold(0, |acc, &nibble| (acc << 4) | nibble as u16)
}

fn squish(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |acc, &byte| (acc << 8) | byte as u16)
}
